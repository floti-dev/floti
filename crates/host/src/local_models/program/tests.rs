use std::io::Write;

use super::*;
use crate::platform::downloads;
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

fn tarred(files: &[(&str, &str)]) -> Vec<u8> {
    let gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
    let mut tar = tar::Builder::new(gz);
    for (name, text) in files {
        let mut header = tar::Header::new_gnu();
        // Written as it is: the builder refuses a name that leads out.
        header.as_old_mut().name[..name.len()].copy_from_slice(name.as_bytes());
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
            disk: &downloads::Native,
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
            zipped(&[(&server, "server"), ("../lib.dll", "lib")]),
        ),
        (
            "cudart-b1.tar.gz",
            tarred(&[("cudart/cuda.dll", "cuda"), ("../../out.dll", "out")]),
        ),
    ]);
    let program = Downloaded::new(folder.clone());
    assert_eq!(program.server(&archives), None);
    complete(&program, &archives, &network).unwrap();

    let place = folder.join("llama-b1-bin");
    assert_eq!(program.server(&archives), Some(place.join(&server)));
    for (name, text) in [
        (server.as_str(), "server"),
        // Whatever folder an archive names, nothing leads out of this one.
        ("lib.dll", "lib"),
        ("cuda.dll", "cuda"),
        ("out.dll", "out"),
    ] {
        assert_eq!(fs::read_to_string(place.join(name)).unwrap(), text);
    }
    let left = || {
        let entries = fs::read_dir(&folder).unwrap().flatten();
        let mut names: Vec<_> = entries.map(|entry| entry.file_name()).collect();
        names.sort();
        names
    };
    assert_eq!(left(), ["llama-b1-bin", "the user's"], "no archive stays");

    program.remove(&archives).unwrap();
    assert_eq!(program.server(&archives), None);
    assert_eq!(left(), ["the user's"]);
}

#[test]
fn an_archive_that_is_none_leaves_nothing_that_counts_as_the_program() {
    let dirs = TestDirs::new();
    let folder = dirs.folder("programs");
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
    let theirs = folder.join("llama-b1-bin");
    fs::create_dir(&theirs).unwrap();
    fs::write(theirs.join("model.gguf"), "mine").unwrap();
    let server = server_name();
    let (archives, network) = pieces(&[("llama-b1-bin.zip", zipped(&[(&server, "server")]))]);
    let program = Downloaded::new(folder);
    assert!(complete(&program, &archives, &network).is_err());
    program.remove(&archives).unwrap();
    assert_eq!(
        fs::read_to_string(theirs.join("model.gguf")).unwrap(),
        "mine"
    );
}
