use std::ffi::OsString;
use std::path::Path;

use super::*;

fn args(list: &[&str]) -> Vec<OsString> {
    list.iter().map(OsString::from).collect()
}

#[test]
fn an_argument_cmd_would_read_as_structure_is_quoted_and_a_quote_is_dropped() {
    assert_eq!(batch::quote("plain"), "plain");
    assert_eq!(batch::quote("--model"), "--model");
    assert_eq!(batch::quote("two words"), "\"two words\"");
    for special in ["a&b", "a<b", "a>b", "(p)", "@x", "x^y", "a|b"] {
        assert_eq!(batch::quote(special), format!("\"{special}\""));
    }
    assert_eq!(batch::quote(""), "\"\"");
    assert_eq!(batch::quote("say \"hi\""), "\"say hi\"");
}

#[test]
fn the_line_names_the_batch_file_then_each_argument() {
    let line = batch::line(
        Path::new("C:/Program Files/npm/claude.cmd"),
        &args(&["-n", "my session", "--", "fix a&b"]),
    );
    assert_eq!(
        line,
        "\"C:/Program Files/npm/claude.cmd\" -n \"my session\" -- \"fix a&b\""
    );
    assert_eq!(batch::cmd_args(), args(&["/d", "/c", "%FLOTI_BATCH_LINE%"]));
}

#[test]
fn only_cmd_and_bat_files_are_batch_files() {
    assert!(batch::is_batch_file(Path::new("claude.cmd")));
    assert!(batch::is_batch_file(Path::new("C:/x/CLAUDE.BAT")));
    assert!(!batch::is_batch_file(Path::new("claude.exe")));
    assert!(!batch::is_batch_file(Path::new("claude")));
}

#[test]
fn a_program_that_is_not_a_batch_file_runs_as_given() {
    let program = Native.resolve("floti-no-such-program-anywhere".as_ref(), &args(&["a b"]));
    assert_eq!(
        program,
        as_given("floti-no-such-program-anywhere".as_ref(), &args(&["a b"]))
    );
}

/// A batch file in a folder with a space in its name gets every argument
/// whole, specials and all, through `cmd.exe`.
#[cfg(windows)]
#[test]
fn a_batch_file_gets_each_argument_unchanged() {
    let dirs = crate::testkit::TestDirs::new();
    let folder = dirs.folder("npm bin");
    let script = folder.join("show args.cmd");
    let out = folder.join("args.txt");
    std::fs::write(
        &script,
        format!(
            "@\"{}\" -e \"require('fs').writeFileSync(process.argv[1], JSON.stringify(process.argv.slice(2)))\" \"{}\" %*\r\n",
            crate::testkit::node().display(),
            out.display()
        ),
    )
    .unwrap();

    let given = args(&[
        "two words",
        "a&b",
        "plain",
        "100%",
        "x^y",
        "(p)",
        "--",
        "end",
    ]);
    let program = Native.resolve(script.as_os_str(), &given);
    assert_ne!(program.program, script.as_os_str());
    let status = std::process::Command::new(&program.program)
        .args(&program.args)
        .envs(program.env.iter().map(|(k, v)| (k, v)))
        .status()
        .unwrap();
    assert!(status.success());
    let seen: Vec<String> = serde_json::from_slice(&std::fs::read(out).unwrap()).unwrap();
    assert_eq!(
        seen,
        [
            "two words",
            "a&b",
            "plain",
            "100%",
            "x^y",
            "(p)",
            "--",
            "end"
        ]
    );
}

/// An npm shim runs as Node on its script, never through `cmd.exe`, so every
/// argument arrives whole, a `"` included: with the shim's own `node.exe`
/// beside it.
#[cfg(windows)]
#[test]
fn an_npm_shim_runs_its_script_under_node_with_every_argument_intact() {
    let dirs = crate::testkit::TestDirs::new();
    let prefix = dirs.folder("npm prefix & 'co'");
    let bin = prefix
        .join("node_modules")
        .join("@openai")
        .join("codex")
        .join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    let out = prefix.join("args.txt");
    std::fs::write(
        bin.join("codex.js"),
        format!(
            "require('fs').writeFileSync({}, JSON.stringify(process.argv.slice(2)))\n",
            serde_json::to_string(&out.display().to_string()).unwrap()
        ),
    )
    .unwrap();
    let shim = Native.write_npm_bin(
        &prefix,
        "codex",
        &bin.join("codex.js"),
        crate::testkit::node(),
    );
    let node = prefix.join("node.exe");

    let given = args(&[
        "-c",
        "hooks.PreToolUse=[{hooks=[{type=\"command\",command='& ''C:\\a b\\floti.exe'' hook codex'}]}]",
        "say \"hi\" & 100%",
    ]);
    let program = Native.resolve(shim.as_os_str(), &given);
    assert_eq!(Path::new(&program.program), node);
    assert!(program.env.is_empty(), "no cmd.exe line");
    let status = std::process::Command::new(&program.program)
        .args(&program.args)
        .status()
        .unwrap();
    assert!(status.success());
    let seen: Vec<String> = serde_json::from_slice(&std::fs::read(out).unwrap()).unwrap();
    let expected: Vec<String> = given
        .iter()
        .map(|arg| arg.to_string_lossy().into_owned())
        .collect();
    assert_eq!(seen, expected);
}

#[test]
fn a_program_named_by_its_path_is_found_there_and_a_missing_one_is_not_found() {
    let this = std::env::current_exe().unwrap();
    assert_eq!(Native.find(this.as_os_str()), Some(this.clone()));
    let gone = this.with_file_name("floti-no-such-program-anywhere");
    assert_eq!(Native.find(gone.as_os_str()), None);
    assert_eq!(
        Native.find(std::ffi::OsStr::new("floti-no-such-program-anywhere")),
        None
    );
    let home = Path::new("/home dir");
    assert_eq!(
        Native.user_bin_folders(home).first(),
        Some(&home.join(".local").join("bin"))
    );
}

/// A program's identity is the file it runs, read without running it: an
/// npm shim's script, else the program itself. Rewriting that file changes
/// it; the shim's own text does not stand in for it.
#[test]
fn a_programs_identity_is_the_file_it_runs_and_changes_when_that_file_is_rewritten() {
    let dirs = crate::testkit::TestDirs::new();
    let prefix = dirs.folder("npm prefix");
    let script = prefix.join("node_modules").join("tool").join("cli.js");
    std::fs::create_dir_all(script.parent().unwrap()).unwrap();
    std::fs::write(&script, "// 0.177.2\n").unwrap();
    let shim = prefix.join("tool.cmd");
    std::fs::write(&shim, npm_shim::written(r"node_modules\tool\cli.js")).unwrap();

    let before = FileIdentity::of(&shim).expect("the shim's identity");
    assert_eq!(FileIdentity::of(&shim), Some(before.clone()), "unchanged");
    assert_eq!(
        FileIdentity::of(&script),
        Some(before.clone()),
        "the script's"
    );

    std::fs::write(&script, "// 0.177.3, a longer script\n").unwrap();
    assert_ne!(FileIdentity::of(&shim), Some(before));

    let binary = prefix.join("tool");
    std::fs::write(&binary, "a program").unwrap();
    let own = FileIdentity::of(&binary).expect("the program's identity");
    std::fs::write(&binary, "a program, updated").unwrap();
    assert_ne!(FileIdentity::of(&binary), Some(own));
    assert_eq!(FileIdentity::of(&prefix.join("missing")), None);
}

/// npm extracts a package's files with a fixed modified time, and its script
/// is often the same bytes from one version to the next, so on a file system
/// that keeps no creation time an `npm i -g` in place leaves the script as it
/// was. The package's own version tells the two apart: with only that
/// changed, the identity changes, and rewriting the manifest at the same
/// version leaves it as it was.
#[test]
fn an_npm_scripts_identity_changes_with_its_packages_version_alone() {
    let dirs = crate::testkit::TestDirs::new();
    let prefix = dirs.folder("npm prefix");
    let package = prefix.join("node_modules").join("@openai").join("codex");
    let script = package.join("bin").join("codex.js");
    std::fs::create_dir_all(script.parent().unwrap()).unwrap();
    std::fs::write(&script, "import './the same script.js'\n").unwrap();
    let manifest = package.join("package.json");
    std::fs::write(
        &manifest,
        r#"{ "name": "@openai/codex", "version": "0.177.2" }"#,
    )
    .unwrap();
    let shim = prefix.join("codex.cmd");
    std::fs::write(
        &shim,
        npm_shim::written(r"node_modules\@openai\codex\bin\codex.js"),
    )
    .unwrap();

    let before = FileIdentity::of(&script).expect("the script's identity");
    assert_eq!(before.package_version.as_deref(), Some("0.177.2"));

    std::fs::write(
        &manifest,
        r#"{ "name": "@openai/codex", "version": "0.177.3" }"#,
    )
    .unwrap();
    let after = FileIdentity::of(&script).expect("the script's identity");
    assert_eq!(
        (&after.file, after.len, after.modified, after.created),
        (&before.file, before.len, before.modified, before.created),
        "the script itself is untouched"
    );
    assert_ne!(after, before, "the package's version alone changed it");
    assert_eq!(
        FileIdentity::of(&shim),
        Some(after.clone()),
        "through the shim"
    );

    std::fs::write(
        &manifest,
        "{\n  \"version\": \"0.177.3\",\n  \"name\": \"@openai/codex\"\n}\n",
    )
    .unwrap();
    assert_eq!(FileIdentity::of(&script), Some(after), "the same version");

    let binary = prefix.join("tool.exe");
    std::fs::write(&binary, "a program").unwrap();
    assert_eq!(
        FileIdentity::of(&binary).and_then(|identity| identity.package_version),
        None,
        "a program that is no script has no package version"
    );
}
