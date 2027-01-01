use std::fs;

use super::*;
use crate::platform::folders::UserEnv;
use crate::testkit::{TestDirs, gguf_model};

fn put(path: &Path, name: &str, file_type: u32) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, gguf_model(name, file_type)).unwrap();
}

/// What is in `folder`, as one the user added.
fn look_in(folder: &Path) -> Found {
    Finder::default()
        .look(
            &UserEnv::default(),
            &[folder.to_owned()],
            &AtomicBool::new(false),
        )
        .unwrap()
}

/// `found` with what a file with this `text` in `folder` says.
fn among(text: &str, folder: &Path, found: &Found) -> (Found, HashMap<String, FromFile>) {
    let file = parse(text, folder).unwrap_or_else(|why| panic!("{why}"));
    file.among(&Finder::default(), found, &AtomicBool::new(false))
}

/// The context the file gives the model called `name`.
fn context(of: &(Found, HashMap<String, FromFile>), name: &str) -> Option<u32> {
    let model = of.0.models.iter().find(|model| model.name == name);
    let model = model.unwrap_or_else(|| panic!("{name} is not there"));
    of.1.get(&model.id)?.context_size
}

#[test]
fn a_file_is_read_as_llama_cpp_reads_it() {
    let folder = std::env::temp_dir();
    let text = "\u{feff}version = 1\r\n\
        ; a comment\r\n\
        [*]\r\n\
        temp = 0.5 # for all\r\n\
        \r\n\
        [one]\r\n\
        c = 1\r\n\
        [ two ]\r\n\
        LLAMA_ARG_CTX_SIZE=4096\r\n\
        c = 2048\r\n\
        ctx-size = 8192\r\n\
        [one]\r\n\
        top-k = 20\r\n";
    let file = parse(text, &folder).unwrap();
    let sets = |sets: &Sets| -> Vec<String> { sets.values().cloned().collect() };
    assert_eq!(sets(&file.all), ["0.5"]);
    let sections: Vec<_> = file
        .sections
        .iter()
        .map(|section| (section.name.as_str(), sets(&section.sets)))
        .collect();
    assert_eq!(
        sections,
        [
            ("two", vec!["8192".to_owned()]),
            ("one", vec!["20".to_owned()])
        ]
    );
}

#[test]
fn a_broken_file_says_which_line() {
    let folder = std::env::temp_dir();
    for (text, wanted) in [
        (
            "[one]\n\n[two\n",
            "Line 3: the section has no ] at its end.",
        ),
        ("[]\n", "Line 1: the section has no name."),
        (
            "[one]\nctx-size 4096\n",
            "Line 2: this is neither a section nor an option.",
        ),
        (
            "[one]\nctx size = 4096\n",
            "Line 2: this is not the name of an option.",
        ),
        (
            "[one]\nctx-size = much\n",
            "Line 2: ctx-size takes a whole number.",
        ),
    ] {
        assert_eq!(parse(text, &folder).unwrap_err(), wanted);
    }
    let dirs = TestDirs::new();
    let file = dirs.root().join("models.ini");
    let ours = dirs.root().join("ours.ini");
    let why = |file: &Path| read(file, &ours).unwrap_err();
    assert_eq!(why(&file), "The file is not there.");
    fs::write(&file, [0xff, 0xfe, 0x5b]).unwrap();
    assert_eq!(why(&file), "The file is not UTF-8 text.");
    fs::write(&file, vec![b'#'; FILE_MAX as usize + 1]).unwrap();
    assert_eq!(why(&file), "The file is larger than 256 KB.");
    // As a pipe or a device is, it is never opened.
    assert_eq!(why(dirs.root()), "This is not a file.");
}

#[test]
fn flotis_own_file_is_refused_under_any_name() {
    let dirs = TestDirs::new();
    let ours = dirs.root().join("ours.ini");
    fs::write(&ours, "[*]\ntemp = 1\n").unwrap();
    let other = dirs.root().join("other.ini");
    fs::hard_link(&ours, &other).unwrap();
    let around = dirs.folder("a").join("..").join("ours.ini");
    for path in [&ours, &other, &around] {
        let why = read(path, &ours).unwrap_err();
        assert_eq!(why, "Floti writes this file itself. Choose another.");
    }
    let theirs = dirs.root().join("theirs.ini");
    fs::copy(&ours, &theirs).unwrap();
    assert!(read(&theirs, &ours).is_ok());
}

#[test]
fn a_model_with_too_many_options_has_the_file_not_used() {
    let folder = std::env::temp_dir();
    let half = "x".repeat(OPTIONS_MAX / 2);
    let fits = format!("[*]\nchat-template = {half}\n[one]\nsamplers = {half}\n");
    assert!(parse(&fits, &folder).is_ok());
    // What a section sets itself is not counted for [*] too.
    let instead = format!("{fits}chat-template = y\ntemp = 1\n");
    assert!(parse(&instead, &folder).is_ok());
    let over = format!("{fits}temp = 1\n");
    assert_eq!(
        parse(&over, &folder).unwrap_err(),
        "Line 3: this section has more than 16 KB of options."
    );
    let all = format!("[*]\nchat-template = {half}{half}x\n");
    assert_eq!(
        parse(&all, &folder).unwrap_err(),
        "[*] sets more than 16 KB of options."
    );
}

#[test]
fn a_section_names_a_model_by_its_path_its_file_or_its_repository() {
    let dirs = TestDirs::new();
    let folder = dirs.folder("models");
    put(&folder.join("one.gguf"), "One", 15);
    put(&folder.join("org/repo/two-q4.gguf"), "Two", 15);
    put(&folder.join("org/repo/three-q8.gguf"), "Three", 7);
    put(
        &folder.join("models--a--b/snapshots/r/four.gguf"),
        "Four",
        15,
    );
    let found = look_in(&folder);
    let says = among(
        "[mine]\nmodel = models/one.gguf\nc = 1001\n\
         [org/repo:Q8_0]\nc = 1003\n\
         [theirs]\nhf-repo = org/repo\nc = 1002\n\
         [A/B]\nc = 1004\n\
         [nothing]\nc = 1005\n",
        dirs.root(),
        &found,
    );
    assert_eq!(says.0, found, "nothing is added");
    assert_eq!(says.1.len(), 4);
    for (name, wanted) in [
        ("One", 1001),
        ("Two", 1002),
        ("Three", 1003),
        ("Four", 1004),
    ] {
        assert_eq!(context(&says, name), Some(wanted), "{name}");
    }
    let by_file = among(
        "[ONE.gguf]\nc = 1\n[x]\nhf = org/repo\nhff = three-q8.gguf\nc = 3\n",
        dirs.root(),
        &found,
    );
    assert_eq!(context(&by_file, "One"), Some(1));
    assert_eq!(context(&by_file, "Two"), None);
    assert_eq!(context(&by_file, "Three"), Some(3));
}

#[test]
fn a_model_only_the_file_names_is_added_with_its_section() {
    let dirs = TestDirs::new();
    let folder = dirs.folder("models");
    put(&folder.join("one.gguf"), "One", 15);
    let elsewhere = dirs.folder("elsewhere");
    let five = elsewhere.join("five.gguf");
    put(&five, "Five", 15);
    put(&elsewhere.join("six.gguf"), "Six", 15);
    fs::write(dirs.root().join("eyes.gguf"), "eyes").unwrap();
    let found = look_in(&folder);
    let text = format!(
        "[*]\nc = 2000\ntemp = 1\n\
         [five]\nmodel = {}\nmmproj = eyes.gguf\nc = 3000\n\
         [gone]\nmodel = elsewhere/gone.gguf\n\
         [away]\nmodel = //server/share/away.gguf\n",
        five.display()
    );
    let says = among(&text, dirs.root(), &found);
    let names: Vec<&str> = says.0.models.iter().map(|one| one.name.as_str()).collect();
    assert_eq!(names, ["Five", "One"]);
    assert_eq!(says.0.models[0].path, five);
    let eyes = dirs.root().join("eyes.gguf");
    assert_eq!(says.0.models[0].projector, Some(eyes));
    assert_eq!(context(&says, "Five"), Some(3000));
    assert_eq!(context(&says, "One"), Some(2000));
    // The same file has the same id at every read.
    let again = among(&text, dirs.root(), &found);
    assert_eq!(says.0.models[0].id, again.0.models[0].id);
}
