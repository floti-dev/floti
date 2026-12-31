use std::io::Write;

use serde_json::json;

use super::*;
use crate::platform::graphics::Maker;
use crate::sha256::hex_digest;
use crate::testkit::TestDirs;
use crate::update::network::{FetchError, Resume};
use crate::workspace::settings::defaults;

fn card(maker: Maker, cuda: Cuda, vulkan: Option<bool>) -> Hardware {
    Hardware {
        cards: Some(vec![Card {
            name: "A Card".into(),
            maker,
            memory: Some(12 << 30),
            shares_memory: Some(false),
            free: None,
            cuda,
            vulkan,
            metal: Some(false),
        }]),
        ..Hardware::default()
    }
}

fn names(os: &str, arch: &str, hardware: &Hardware) -> Vec<String> {
    let pieces = published(os, arch, runs_on(hardware, &defaults()));
    let pieces = pieces.expect("there is a build");
    pieces.into_iter().map(|piece| piece.name).collect()
}

#[test]
fn each_card_gets_the_build_it_runs() {
    let cuda = |major, minor| card(Maker::Nvidia, Cuda::Runs { major, minor }, Some(true));
    assert_eq!(
        names("windows", "x86_64", &cuda(13, 0)),
        [
            "llama-b13368-bin-win-cuda-13.5-x64.zip",
            "cudart-llama-bin-win-cuda-13.5-x64.zip"
        ]
    );
    assert_eq!(
        names("linux", "x86_64", &cuda(12, 4)),
        ["llama-b13368-bin-ubuntu-vulkan-x64.tar.gz"]
    );
    let vulkan = ["llama-b13368-bin-win-vulkan-x64.zip"];
    assert_eq!(names("windows", "x86_64", &cuda(11, 8)), vulkan);
    let amd = card(Maker::Amd, Cuda::No, Some(true));
    assert_eq!(names("windows", "x86_64", &amd), vulkan);
    let processor = ["llama-b13368-bin-win-cpu-x64.zip"];
    let old = card(Maker::Other, Cuda::No, Some(false));
    assert_eq!(names("windows", "x86_64", &old), processor);
    assert_eq!(names("windows", "x86_64", &Hardware::default()), processor);
    let mac = ["llama-b13368-bin-macos-arm64.tar.gz"];
    assert_eq!(names("macos", "aarch64", &amd), mac);
    assert_eq!(published("macos", "x86_64", RunsOn::Processor), None);
}

#[test]
fn the_build_is_read_from_what_it_says() {
    assert_eq!(
        build_of("1.2.0-dev (build 13838, commit 1a8720b6a)"),
        Some(13838)
    );
    assert_eq!(build_of("9001 (1a8720b6a)"), Some(9001));
    assert_eq!(build_of("1.2.0"), None);
    assert_eq!(build_of("unknown"), None);
}

#[test]
fn the_server_is_looked_for_in_the_places_a_build_has_it_and_no_deeper() {
    let dirs = TestDirs::new();
    for (at, within) in ["", "bin", "build/bin", "build/bin/Release"]
        .into_iter()
        .enumerate()
    {
        let folder = dirs.folder(&format!("llama {at}"));
        let place = folder.join(within);
        fs::create_dir_all(&place).unwrap();
        let server = server_in(&place);
        fs::write(&server, "").unwrap();
        let found = server_at(&folder).expect(within);
        assert!(found.is_file() && found.ends_with(server.strip_prefix(&folder).unwrap()));
        assert_eq!(server_at(&server), Some(server.clone()), "the file itself");
    }
    let deeper = dirs.folder("deeper");
    let place = deeper.join("build").join("bin").join("Debug");
    fs::create_dir_all(&place).unwrap();
    fs::write(server_in(&place), "").unwrap();
    assert_eq!(server_at(&deeper), None);
}

#[test]
fn a_program_of_the_users_that_will_not_do_is_refused_with_why() {
    let dirs = TestDirs::new();
    let folder = dirs.folder("llama");
    assert_eq!(
        locate(&folder),
        Err("There is no llama-server in that folder.".to_owned())
    );
    fs::write(server_in(&folder), "this is no program").unwrap();
    assert_eq!(
        locate(&folder),
        Err("llama-server did not start.".to_owned())
    );
    assert_eq!(
        too_old("1.1.0 (build 12000, commit a)").as_deref(),
        Some(
            "That llama-server is too old: it is build 12000, and the oldest that works is build 13368."
        )
    );
    assert_eq!(too_old("13368 (a)"), None);
    assert!(too_old("unknown").is_some_and(|why| why.contains("version unknown")));
}

/// A server with one body.
struct Serves(Vec<Vec<u8>>);

impl Resume for Serves {
    fn get_from(
        &self,
        url: &Url,
        from: u64,
        _limit: u64,
        _stop: &Stop,
        sink: &mut dyn FnMut(u64, &[u8]) -> io::Result<()>,
    ) -> Result<(), FetchError> {
        let at: usize = url.query().expect("which").parse().expect("a number");
        let from_at = usize::try_from(from).expect("a small body");
        sink(from, &self.0[at][from_at..]).map_err(FetchError::Sink)
    }
}

fn pieces(archives: &[(&str, Vec<u8>)]) -> (Vec<Piece>, Serves) {
    let pieces = archives.iter().enumerate().map(|(at, (name, body))| Piece {
        name: (*name).to_owned(),
        url: Url::parse(&format!("https://example.com/?{at}")).unwrap(),
        bytes: body.len() as u64,
        sha256: hex_digest(body),
        program: false,
    });
    let bodies = archives.iter().map(|(_, body)| body.clone()).collect();
    (pieces.collect(), Serves(bodies))
}

fn zipped(files: &[(&str, &str)]) -> Vec<u8> {
    let mut zip = zip::ZipWriter::new(io::Cursor::new(Vec::new()));
    for (name, text) in files {
        let options = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated);
        zip.start_file(*name, options).unwrap();
        zip.write_all(text.as_bytes()).unwrap();
    }
    zip.finish().unwrap().into_inner()
}

/// A text of `-> name` is a link there, and a name that ends in `/` a folder.
fn tarred(files: &[(&str, &str)]) -> Vec<u8> {
    let gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
    let mut tar = tar::Builder::new(gz);
    for (name, text) in files {
        let mut header = tar::Header::new_gnu();
        // Written as it is: the builder refuses a name that leads out.
        header.as_old_mut().name[..name.len()].copy_from_slice(name.as_bytes());
        let mut text = *text;
        if name.ends_with('/') {
            header.set_entry_type(tar::EntryType::Directory);
        } else if let Some(to) = text.strip_prefix("-> ") {
            header.set_entry_type(tar::EntryType::Symlink);
            header.as_old_mut().linkname[..to.len()].copy_from_slice(to.as_bytes());
            text = "";
        }
        header.set_size(text.len() as u64);
        header.set_mode(0o755);
        header.set_cksum();
        tar.append(&header, text.as_bytes()).unwrap();
    }
    tar.into_inner().unwrap().finish().unwrap()
}

fn complete(program: &Downloaded, pieces: &[Piece], network: &dyn Resume) -> Result<(), Ended> {
    program.complete(
        pieces,
        &mut Means {
            network,
            disk: &crate::platform::downloads::Native,
            stop: &Stop::default(),
            again: &mut |_| false,
            came: &mut |_| {},
        },
    )
}

/// The server's file name on this OS, in an archive.
fn server_name() -> String {
    server_in(Path::new("")).to_string_lossy().into_owned()
}

#[test]
fn a_build_is_unpacked_from_its_archives_and_deleted_again() {
    let dirs = TestDirs::new();
    let folder = dirs.folder("programs");
    fs::write(folder.join("the user's"), "stays").unwrap();
    let server = server_name();
    let (archives, network) = pieces(&[
        (
            "llama-b1-bin.zip",
            zipped(&[(&server, "server"), ("lib.dll", "lib")]),
        ),
        (
            "cudart-b1.tar.gz",
            tarred(&[
                ("cudart/", ""),
                // A name of a name that comes later.
                ("cudart/cuda", "-> cuda.1"),
                ("cudart/cuda.1", "-> cuda.dll"),
                ("cudart/cuda.dll", "cuda"),
            ]),
        ),
    ]);
    let chosen = folder;
    let program = Downloaded::within(&chosen);
    let folder = program.folder().to_owned();
    assert_eq!(folder, chosen.join("Floti llama.cpp"));
    assert_eq!(program.server(&archives), None);
    complete(&program, &archives, &network).unwrap();

    let place = folder.join("llama-b1-bin");
    assert_eq!(program.server(&archives), Some(place.join(&server)));
    for (name, text) in [
        (server.as_str(), "server"),
        ("lib.dll", "lib"),
        ("cuda.dll", "cuda"),
        ("cuda.1", "cuda"),
        ("cuda", "cuda"),
    ] {
        assert_eq!(fs::read_to_string(place.join(name)).unwrap(), text);
        assert!(is_file(&place.join(name)), "{name} is no link");
    }
    let left = |folder: &Path| {
        let entries = fs::read_dir(folder).unwrap().flatten();
        let mut names: Vec<_> = entries.map(|entry| entry.file_name()).collect();
        names.sort();
        names
    };
    assert_eq!(left(&folder), [OURS, "llama-b1-bin"], "no archive stays");

    // What somebody put beside it is not on its list.
    fs::write(place.join("a model.gguf"), "stays").unwrap();
    program.remove(&archives).unwrap();
    assert_eq!(program.server(&archives), None);
    assert_eq!(left(&place), ["a model.gguf"]);
    fs::remove_file(place.join("a model.gguf")).unwrap();
    fs::remove_dir(&place).unwrap();
    program.remove(&archives).unwrap();
    assert_eq!(left(&chosen), ["the user's"]);
}

#[test]
fn an_archive_that_is_none_leaves_nothing_that_counts_as_the_program() {
    let dirs = TestDirs::new();
    let folder = dirs.root().join("programs");
    let (archives, network) = pieces(&[("llama-b1-bin.zip", b"no archive".to_vec())]);
    let program = Downloaded::new(folder);
    let Err(Ended::Failed(why)) = complete(&program, &archives, &network) else {
        panic!("it was unpacked");
    };
    assert!(why.starts_with("llama.cpp could not be unpacked"), "{why}");
    assert_eq!(program.server(&archives), None);
}

#[test]
fn a_folder_of_the_users_is_never_written_over_or_deleted() {
    let dirs = TestDirs::new();
    let folder = dirs.folder("programs");
    let program = Downloaded::within(&folder);
    let theirs = program.folder().to_owned();
    let build = theirs.join("llama-b1-bin");
    fs::create_dir_all(&build).unwrap();
    let server = server_name();
    let (archives, network) = pieces(&[("llama-b1-bin.zip", zipped(&[(&server, "server")]))]);
    // As good as Floti's would be, but in a folder without its mark.
    let named = json!({ "a model.gguf": "", "llama-b1-bin.zip": archives[0].sha256 });
    let list = format!(
        "{MARK_SAYS}\nfile {server}\narchive {}\nwhole\n",
        named_one(&archives)
    );
    let files = [
        (theirs.join("a model.gguf"), "mine".to_owned()),
        (theirs.join(downloads::RECORD), named.to_string()),
        (build.join(&server), "mine".to_owned()),
        (build.join(MARK), list),
    ];
    for (path, text) in &files {
        fs::write(path, text).unwrap();
    }
    assert_eq!(program.server(&archives), None, "it is never run");
    let Err(Ended::Failed(why)) = complete(&program, &archives, &network) else {
        panic!("it was unpacked there");
    };
    assert!(
        why.starts_with("There is already something else at"),
        "{why}"
    );
    program.remove(&archives).unwrap();
    assert_eq!(program.others(&[]), Vec::<PathBuf>::new());
    for (path, text) in &files {
        assert_eq!(fs::read_to_string(path).unwrap(), *text);
    }
}

fn named_one(archives: &[Piece]) -> String {
    named(archives).remove(0)
}

#[test]
fn a_list_that_names_what_is_elsewhere_deletes_nothing_there() {
    let dirs = TestDirs::new();
    let program = Downloaded::new(dirs.root().join("llama.cpp"));
    program.make_ours().unwrap();
    let build = program.folder().join("llama-b1-bin");
    fs::create_dir_all(build.join("a folder")).unwrap();
    let outside = program.folder().join("outside");
    fs::write(&outside, "stays").unwrap();
    let list = format!("{MARK_SAYS}\nfile ../outside\nfile a folder\nfile ..\\outside\n");
    fs::write(build.join(MARK), list).unwrap();
    program.remove(&[]).unwrap();
    assert!(outside.is_file() && build.join("a folder").is_dir());
}

#[test]
fn an_archive_that_holds_a_link_or_a_path_is_refused() {
    let server = server_name();
    let own = (server.as_str(), "server");
    let bad: [(&str, Vec<u8>); 8] = [
        ("zip", zipped(&[own, ("../out.dll", "out")])),
        ("zip", zipped(&[own, ("a/out.dll", "out")])),
        ("tar.gz", tarred(&[own, ("../out.dll", "out")])),
        ("tar.gz", tarred(&[own, ("a/b/out.dll", "out")])),
        (
            "tar.gz",
            tarred(&[own, ("a/x.dll", "x"), ("b/out.dll", "out")]),
        ),
        ("tar.gz", tarred(&[own, ("lib", "-> ../out.dll")])),
        ("tar.gz", tarred(&[own, ("lib", "-> gone")])),
        ("tar.gz", tarred(&[own, (MARK, "whole")])),
    ];
    for (at, (kind, body)) in bad.into_iter().enumerate() {
        let dirs = TestDirs::new();
        let name = format!("llama-b1-bin.{kind}");
        let (archives, network) = pieces(&[(name.as_str(), body)]);
        let program = Downloaded::new(dirs.root().join("llama.cpp"));
        let Err(Ended::Failed(why)) = complete(&program, &archives, &network) else {
            panic!("{at} was unpacked");
        };
        assert!(why.contains("is no plain file"), "{at}: {why}");
        assert_eq!(program.server(&archives), None);
        program.remove(&archives).unwrap();
        assert!(!program.folder().exists(), "{at}: nothing of it stays");
    }
}

#[test]
fn an_archive_that_was_changed_on_the_disk_is_not_unpacked() {
    let dirs = TestDirs::new();
    let server = server_name();
    let (archives, network) = pieces(&[("llama-b1-bin.zip", zipped(&[(&server, "server")]))]);
    let program = Downloaded::new(dirs.root().join("llama.cpp"));
    program.make_ours().unwrap();
    // Whole and in the record, and of the length it had.
    let mut body = network.0[0].clone();
    body[0] ^= 1;
    fs::write(program.folder().join(&archives[0].name), body).unwrap();
    let record = json!({ "llama-b1-bin.zip": archives[0].sha256 });
    fs::write(program.folder().join(downloads::RECORD), record.to_string()).unwrap();
    let Err(Ended::Failed(why)) = complete(&program, &archives, &network) else {
        panic!("it was unpacked");
    };
    assert!(why.contains("was changed"), "{why}");
    assert_eq!(program.server(&archives), None);
    complete(&program, &archives, &network).expect("it comes again");
    assert!(program.server(&archives).is_some());
}
