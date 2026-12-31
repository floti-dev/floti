//! `floti desktop`: the floti-desktop family from a session's own shell.
//!
//! `floti desktop open <view> ...` opens one of Floti's views beside the
//! session, as its `desktop_open` tool does: `file <path> [--line <n>]`,
//! `folder <path>`, `project <path>`, `history [<search>...] [--past <handle>]`,
//! `plugin <link>...` and `settings [<section>]`. `floti desktop settings` lists Floti's settings, as
//! `desktop_settings` does, and `floti desktop set <name> <value> ...` changes
//! one or several, as `desktop_set` does: a value is read as JSON where it is
//! JSON (`false`, `3`, `["C:\\work"]`, `null`) and as text otherwise
//! (`local`), and `--host <id>` names the host a per-host setting or a
//! plugin's switch changes on. `floti desktop status` says how Floti stands,
//! as `desktop_status` does, and `floti desktop log [<word>] [--lines <n>]`
//! answers the latest lines of the host's and the desktop's logs, as
//! `desktop_log` does. `floti desktop panels [--session <n> | --group <id>]`
//! says which panels and groups there are, as `desktop_panels` does, and
//! `floti desktop arrange <steps>` changes them, as `desktop_arrange` does: the
//! steps are its JSON list, or `-` for one on standard input. `floti desktop
//! retry --plugin <id>|--host <id>` has one tried again, as `desktop_retry`
//! does, and `floti desktop plugin add <folder>` and `remove <plugin>` add and
//! remove a plugin, as `desktop_plugin` does. `floti desktop pi` says how Pi is
//! set up, and with what follows changes it, as `desktop_pi` does, and `floti desktop
//! local-models` the models of this computer, as `desktop_local_models` does. Each
//! subcommand is one tool of the family, called over the same endpoint the
//! session's agent tools use, so the host answers
//! one way whoever asks and the same folder rule applies. The session is
//! known by the bearer token in `FLOTI_AGENT_TOKEN` and the address in
//! `FLOTI_AGENT_DESKTOP_URL`, which the host puts in the environment of every
//! session it gave the family. Nothing here names a session: the token is the
//! whole of who is asking.
//!
//! A relative path is made absolute against the shell's own folder before it
//! is sent, so it means what it means where the command runs, which is the
//! session's folder until the shell moves.
//!
//! A refusal is printed to standard error and the exit status is 1, so a
//! script and a model both see it; with `--json` the answer is the tool's
//! JSON.

use std::path::Path;

use serde_json::{Map, Value, json};

use crate::agent_cli::{Family, Outcome, TOKEN_VAR, address_and_token, call, print_outcome};

/// The variable that carries the address of the session's floti-desktop
/// family. Its name starts as the agents family's do, so what the host strips
/// from an inherited environment strips it too.
pub const DESKTOP_URL_VAR: &str = "FLOTI_AGENT_DESKTOP_URL";

/// What `floti desktop` accepts.
pub const USAGE: &str = "usage: floti desktop open file <path> [--line <n>] [--changes] [--json]\n       floti desktop open folder <path> [--json]\n       floti desktop open project <path> [--json]\n       floti desktop open history [<search>...] [--past <handle>] [--json]\n       floti desktop open plugin <link>... [--json]\n       floti desktop open settings [<section>] [--json]\n       floti desktop settings [--json]\n       floti desktop set <name> <value> [<name> <value>...] [--host <id>] [--json]\n       floti desktop status [--json]\n       floti desktop log [<word>] [--lines <n>] [--plugin <id>] [--json]\n       floti desktop panels [--session <n> | --group <id>] [--json]\n       floti desktop arrange <steps as JSON, or - for standard input> [--json]\n       floti desktop retry --plugin <id>|--host <id> [--json]\n       floti desktop plugin add <folder>|remove <plugin> [--json]\n       floti desktop pi [install|remove <package>] [update packages|models] [removeServer <id>] [findModels|saveServer|set <JSON, or - for standard input>] [--json]\n       floti desktop local-models [unload <model>] [addFolder|removeFolder <folder>] [addServer|removeServer <address>] [llamaCpp download|stop|remove] [setOptions <JSON, or - for standard input>] [--json]";

const DESKTOP: Family = Family {
    url_var: DESKTOP_URL_VAR,
    off: "This session has no desktop tools: they are off for it (Sessions can use Floti's window), or no Floti window was attached when it started.",
};

/// The tool `floti desktop open` calls.
const OPEN_TOOL: &str = "desktop_open";
/// The tool `floti desktop settings` calls.
const SETTINGS_TOOL: &str = "desktop_settings";
/// The tool `floti desktop set` calls.
const SET_TOOL: &str = "desktop_set";
/// The tool `floti desktop status` calls.
const STATUS_TOOL: &str = "desktop_status";
/// The tool `floti desktop log` calls.
const LOG_TOOL: &str = "desktop_log";
/// The tool `floti desktop panels` calls.
const PANELS_TOOL: &str = "desktop_panels";
/// The tool `floti desktop arrange` calls.
const ARRANGE_TOOL: &str = "desktop_arrange";
/// The tool `floti desktop retry` calls.
const RETRY_TOOL: &str = "desktop_retry";
/// The tool `floti desktop plugin` calls.
const PLUGIN_TOOL: &str = "desktop_plugin";
/// The tool `floti desktop pi` calls.
const PI_TOOL: &str = "desktop_pi";
/// The tool `floti desktop local-models` calls.
const LOCAL_MODELS_TOOL: &str = "desktop_local_models";

/// A subcommand, as parsed: the tool it calls and the arguments it passes.
#[derive(Debug, Clone, PartialEq)]
pub struct Command {
    pub tool: &'static str,
    pub arguments: Value,
    pub json: bool,
}

/// The subcommand in `args` (what follows `floti desktop`), with every
/// relative path made absolute against `here`, or why there is none.
///
/// # Errors
///
/// A sentence naming what is missing or not understood.
pub fn parse(args: &[String], here: &Path) -> Result<Command, String> {
    let Some((subcommand, rest)) = args.split_first() else {
        return Err(
            "Say what to do: open, settings, set, status, log, panels, arrange, retry, plugin, pi or local-models."
                .to_owned(),
        );
    };
    match subcommand.as_str() {
        "open" => parse_open(rest, here),
        "settings" => parse_settings(rest),
        "set" => parse_set(rest),
        "status" => parse_status(rest),
        "log" => parse_log(rest),
        "panels" => parse_panels(rest),
        "arrange" => parse_arrange(rest, here, || piped("steps")),
        "retry" => parse_retry(rest),
        "plugin" => parse_plugin(rest, here),
        "pi" => parse_pi(rest, here, || piped("choices")),
        "local-models" => parse_local_models(rest, here, || piped("options")),
        other => Err(format!("`{other}` is not a floti desktop command.")),
    }
}

/// `settings`: nothing but `--json`.
fn parse_settings(args: &[String]) -> Result<Command, String> {
    let mut json = false;
    for arg in args {
        match arg.as_str() {
            "--json" => json = true,
            other => {
                return Err(format!(
                    "`{other}` is not something floti desktop settings takes: it lists every setting."
                ));
            }
        }
    }
    Ok(Command {
        tool: SETTINGS_TOOL,
        arguments: json!({}),
        json,
    })
}

/// `status`: nothing but `--json`.
fn parse_status(args: &[String]) -> Result<Command, String> {
    let mut json = false;
    for arg in args {
        match arg.as_str() {
            "--json" => json = true,
            other => {
                return Err(format!(
                    "`{other}` is not something floti desktop status takes: it says how Floti stands."
                ));
            }
        }
    }
    Ok(Command {
        tool: STATUS_TOOL,
        arguments: json!({}),
        json,
    })
}

/// `panels [--session <n> | --group <id>]`.
fn parse_panels(args: &[String]) -> Result<Command, String> {
    let mut json = false;
    let mut arguments = Map::new();
    let mut rest = args.iter();
    while let Some(arg) = rest.next() {
        match arg.as_str() {
            "--json" => json = true,
            "--session" => {
                let number = rest
                    .next()
                    .and_then(|number| number.parse::<u64>().ok())
                    .ok_or_else(|| "`--session` takes a session's number.".to_owned())?;
                arguments.insert("session".to_owned(), json!(number));
            }
            "--group" => {
                let group = rest
                    .next()
                    .ok_or_else(|| "`--group` takes a group's id.".to_owned())?;
                arguments.insert("group".to_owned(), json!(group));
            }
            other => {
                return Err(format!(
                    "`{other}` is not something floti desktop panels takes: --session <n> or --group <id>."
                ));
            }
        }
    }
    Ok(Command {
        tool: PANELS_TOOL,
        arguments: Value::Object(arguments),
        json,
    })
}

/// `arrange <steps>`, with every file and folder they open made absolute against `here`.
/// `piped` reads standard input.
fn parse_arrange(
    args: &[String],
    here: &Path,
    piped: impl FnOnce() -> Result<String, String>,
) -> Result<Command, String> {
    let json = args.iter().any(|arg| arg == "--json");
    let words: Vec<&String> = args.iter().filter(|arg| *arg != "--json").collect();
    let [given] = words.as_slice() else {
        return Err("Give the steps as one JSON list, or - to read it from standard input: floti desktop arrange '[{\"do\":\"unzoom\"}]'.".to_owned());
    };
    let text = if given.as_str() == "-" {
        piped()?
    } else {
        (*given).clone()
    };
    let mut steps: Vec<Value> = serde_json::from_str(&text)
        .map_err(|err| format!("The steps are not a JSON list of steps: {err}."))?;
    for step in &mut steps {
        for opens in ["file", "terminal"] {
            if let Some(Value::String(path)) = step.get_mut(opens)
                && !path.trim().is_empty()
            {
                *path = absolute(path, here);
            }
        }
    }
    Ok(Command {
        tool: ARRANGE_TOOL,
        arguments: json!({ "steps": steps }),
        json,
    })
}

/// `retry --plugin <id>` or `retry --host <id>`.
fn parse_retry(args: &[String]) -> Result<Command, String> {
    let json = args.iter().any(|arg| arg == "--json");
    let words: Vec<&str> = args
        .iter()
        .map(String::as_str)
        .filter(|arg| *arg != "--json")
        .collect();
    let arguments = match words.as_slice() {
        ["--plugin", plugin] => json!({ "plugin": plugin }),
        ["--host", host] => json!({ "host": host }),
        _ => return Err("Say what to try again: --plugin <id> or --host <id>.".to_owned()),
    };
    Ok(Command {
        tool: RETRY_TOOL,
        arguments,
        json,
    })
}

/// `plugin add <folder>`, made absolute against `here`, or `plugin remove
/// <plugin>`.
fn parse_plugin(args: &[String], here: &Path) -> Result<Command, String> {
    let json = args.iter().any(|arg| arg == "--json");
    let words: Vec<&str> = args
        .iter()
        .map(String::as_str)
        .filter(|arg| *arg != "--json")
        .collect();
    let arguments = match words.as_slice() {
        ["add", folder] => json!({ "add": absolute(folder, here) }),
        ["remove", plugin] => json!({ "remove": plugin }),
        _ => return Err("Say add and the plugin's folder, or remove and the plugin.".to_owned()),
    };
    Ok(Command {
        tool: PLUGIN_TOOL,
        arguments,
        json,
    })
}

/// Everything on standard input, which holds the command's `what`.
fn piped(what: &str) -> Result<String, String> {
    std::io::read_to_string(std::io::stdin())
        .map_err(|err| format!("The {what} could not be read from standard input: {err}."))
}

/// `pi`, or `pi <what> <value>`: a text, or the JSON object `findModels`,
/// `saveServer` and `set` take. A package's folder is made absolute against
/// `here`.
fn parse_pi(
    args: &[String],
    here: &Path,
    piped: impl FnOnce() -> Result<String, String>,
) -> Result<Command, String> {
    let json = args.iter().any(|arg| arg == "--json");
    let words: Vec<&str> = args
        .iter()
        .map(String::as_str)
        .filter(|arg| *arg != "--json")
        .collect();
    let arguments = match words.as_slice() {
        [] => json!({}),
        ["install", source] => {
            let is_folder = [".", "./", "../", ".\\", "..\\"]
                .iter()
                .any(|start| source.starts_with(start));
            let source = if is_folder {
                absolute(source, here)
            } else {
                (*source).to_owned()
            };
            json!({ "install": source })
        }
        [what @ ("remove" | "removeServer" | "update"), value] => json!({ *what: value }),
        [what @ ("findModels" | "saveServer" | "set"), given] => {
            let text = if *given == "-" {
                piped()?
            } else {
                (*given).to_owned()
            };
            let value: Map<String, Value> = serde_json::from_str(&text)
                .map_err(|err| format!("`{what}` takes a JSON object: {err}."))?;
            json!({ *what: value })
        }
        _ => {
            return Err(
                "Say nothing, or one of install, remove, removeServer, update, findModels, saveServer and set with what it takes."
                    .to_owned(),
            );
        }
    };
    Ok(Command {
        tool: PI_TOOL,
        arguments,
        json,
    })
}

/// `local-models`, or `local-models <what> <value>`: a text, or the JSON object
/// `setOptions` takes. A folder is made absolute against `here`.
fn parse_local_models(
    args: &[String],
    here: &Path,
    piped: impl FnOnce() -> Result<String, String>,
) -> Result<Command, String> {
    let json = args.iter().any(|arg| arg == "--json");
    let words: Vec<&str> = args
        .iter()
        .map(String::as_str)
        .filter(|arg| *arg != "--json")
        .collect();
    let arguments = match words.as_slice() {
        [] => json!({}),
        [what @ ("addFolder" | "removeFolder"), folder] => json!({ *what: absolute(folder, here) }),
        [
            what @ ("unload" | "addServer" | "removeServer" | "llamaCpp"),
            value,
        ] => json!({ *what: value }),
        ["setOptions", given] => {
            let text = if *given == "-" {
                piped()?
            } else {
                (*given).to_owned()
            };
            let value: Map<String, Value> = serde_json::from_str(&text)
                .map_err(|err| format!("`setOptions` takes a JSON object: {err}."))?;
            json!({ "setOptions": value })
        }
        _ => {
            return Err(
                "Say nothing, or one of unload, addFolder, removeFolder, addServer, removeServer, llamaCpp and setOptions with what it takes."
                    .to_owned(),
            );
        }
    };
    Ok(Command {
        tool: LOCAL_MODELS_TOOL,
        arguments,
        json,
    })
}

/// `log [<word>] [--lines <n>] [--plugin <id>]`.
fn parse_log(args: &[String]) -> Result<Command, String> {
    let mut json = false;
    let mut lines: Option<String> = None;
    let mut plugin: Option<String> = None;
    let mut words: Vec<&str> = Vec::new();
    let mut flags_done = false;
    let mut rest = args.iter();
    while let Some(arg) = rest.next() {
        match arg.as_str() {
            word if flags_done => words.push(word),
            "--" => flags_done = true,
            "--json" => json = true,
            "--plugin" => {
                let id = rest
                    .next()
                    .ok_or_else(|| "`--plugin` takes a plugin's id.".to_owned())?;
                plugin = Some(id.clone());
            }
            "--lines" => {
                let value = rest
                    .next()
                    .ok_or_else(|| "`--lines` takes how many lines.".to_owned())?;
                lines = Some(value.clone());
            }
            flag if flag.starts_with("--lines=") => {
                lines = Some(flag["--lines=".len()..].to_owned());
            }
            flag if flag.starts_with("--") => {
                return Err(format!("`{flag}` is not a floti desktop log option."));
            }
            word => words.push(word),
        }
    }
    let mut arguments = Map::new();
    match words.as_slice() {
        [] => {}
        [word] if !word.trim().is_empty() => {
            arguments.insert("word".to_owned(), json!(word));
        }
        _ => return Err("Name one word to look for, or none.".to_owned()),
    }
    if let Some(lines) = lines {
        let count: u32 = lines
            .parse()
            .ok()
            .filter(|count| (1..=500).contains(count))
            .ok_or_else(|| format!("`--lines {lines}` is not a number of lines from 1 to 500."))?;
        arguments.insert("lines".to_owned(), json!(count));
    }
    if let Some(plugin) = plugin {
        arguments.insert("plugin".to_owned(), json!(plugin));
    }
    Ok(Command {
        tool: LOG_TOOL,
        arguments: Value::Object(arguments),
        json,
    })
}

/// `set <name> <value> [<name> <value>...] [--host <id>]`.
fn parse_set(args: &[String]) -> Result<Command, String> {
    let mut json = false;
    let mut host: Option<String> = None;
    let mut words: Vec<&str> = Vec::new();
    let mut flags_done = false;
    let mut rest = args.iter();
    while let Some(arg) = rest.next() {
        match arg.as_str() {
            word if flags_done => words.push(word),
            "--" => flags_done = true,
            "--json" => json = true,
            "--host" => {
                let value = rest
                    .next()
                    .ok_or_else(|| "`--host` takes the host's id.".to_owned())?;
                host = Some(value.clone());
            }
            flag if flag.starts_with("--host=") => host = Some(flag["--host=".len()..].to_owned()),
            flag if flag.starts_with("--") => {
                return Err(format!("`{flag}` is not a floti desktop set option."));
            }
            word => words.push(word),
        }
    }
    let (pairs, odd) = words.as_chunks::<2>();
    if pairs.is_empty() || !odd.is_empty() {
        return Err("Give each setting its new value: floti desktop set <name> <value> [<name> <value>...].".to_owned());
    }
    let mut changes = Map::new();
    for [name, value] in pairs {
        if changes.contains_key(*name) {
            return Err(format!(
                "`{name}` is named twice: give each setting one value."
            ));
        }
        changes.insert((*name).to_owned(), setting_value(value));
    }
    let mut arguments = Map::new();
    arguments.insert("changes".to_owned(), Value::Object(changes));
    if let Some(host) = host {
        if host.trim().is_empty() {
            return Err("`--host` takes the host's id.".to_owned());
        }
        arguments.insert("host".to_owned(), json!(host));
    }
    Ok(Command {
        tool: SET_TOOL,
        arguments: Value::Object(arguments),
        json,
    })
}

/// A value as typed: JSON where it reads as JSON, else the text itself, so
/// `false` and `3` are what they say and `local` or a path is a string.
fn setting_value(typed: &str) -> Value {
    serde_json::from_str(typed).unwrap_or_else(|_| Value::String(typed.to_owned()))
}

/// `open <view> ...`.
fn parse_open(args: &[String], here: &Path) -> Result<Command, String> {
    let Some((view, rest)) = args.split_first() else {
        return Err(
            "Say which view to open: file, folder, project, history, plugin or settings."
                .to_owned(),
        );
    };
    let mut json = false;
    let mut line: Option<String> = None;
    let mut past: Option<String> = None;
    let mut changes = false;
    let mut words: Vec<&str> = Vec::new();
    let mut flags_done = false;
    let mut rest = rest.iter();
    while let Some(arg) = rest.next() {
        match arg.as_str() {
            word if flags_done => words.push(word),
            "--" => flags_done = true,
            "--json" => json = true,
            "--changes" => changes = true,
            "--past" if view == "history" => {
                let handle = rest
                    .next()
                    .ok_or_else(|| "`--past` takes a past session's handle.".to_owned())?;
                past = Some(handle.clone());
            }
            "--line" => {
                let value = rest
                    .next()
                    .ok_or_else(|| "`--line` takes the line to scroll to.".to_owned())?;
                line = Some(value.clone());
            }
            flag if flag.starts_with("--line=") => line = Some(flag["--line=".len()..].to_owned()),
            flag if flag.starts_with("--") => {
                return Err(format!("`{flag}` is not a floti desktop open option."));
            }
            word => words.push(word),
        }
    }
    let mut arguments = Map::new();
    arguments.insert("view".to_owned(), json!(view));
    if line.is_some() && view != "file" {
        return Err("`--line` goes only with a file.".to_owned());
    }
    if changes && view != "file" {
        return Err("`--changes` goes only with a file.".to_owned());
    }
    match view.as_str() {
        "file" | "folder" | "project" => {
            let [path] = words.as_slice() else {
                return Err(format!("Name the one {view} to open."));
            };
            if path.trim().is_empty() {
                return Err(format!("Name the one {view} to open."));
            }
            arguments.insert("path".to_owned(), json!(absolute(path, here)));
            if let Some(line) = line {
                let line: u32 = line.parse().ok().filter(|line| *line >= 1).ok_or_else(|| {
                    format!("`--line {line}` is not a line number: lines count from 1.")
                })?;
                arguments.insert("line".to_owned(), json!(line));
            }
            if changes {
                arguments.insert("changes".to_owned(), json!(true));
            }
        }
        "history" => {
            if let Some(past) = past {
                arguments.insert("past".to_owned(), json!(past));
            }
            arguments.insert("search".to_owned(), json!(words.join(" ")));
        }
        "plugin" => {
            if words.is_empty() {
                return Err("Name the plugin page by its words or its title.".to_owned());
            }
            arguments.insert("link".to_owned(), json!(words.join(" ")));
        }
        "settings" => match words.as_slice() {
            [] => {}
            [section] => {
                arguments.insert("section".to_owned(), json!(section));
            }
            _ => return Err("Name one Settings section, or none.".to_owned()),
        },
        other => {
            return Err(format!(
                "`{other}` is not a view floti desktop opens: file, folder, project, history, plugin or settings."
            ));
        }
    }
    Ok(Command {
        tool: OPEN_TOOL,
        arguments: Value::Object(arguments),
        json,
    })
}

/// `path` as the host should read it: as given when absolute, else under
/// `here`.
fn absolute(path: &str, here: &Path) -> String {
    let given = Path::new(path);
    if given.is_absolute() {
        path.to_owned()
    } else {
        here.join(given).display().to_string()
    }
}

/// Runs `command` against the family at `FLOTI_AGENT_DESKTOP_URL` with the
/// token in `FLOTI_AGENT_TOKEN`, printing its outcome. Returns the exit
/// status.
pub fn run(command: &Command) -> u8 {
    let outcome = match address_and_token(DESKTOP_URL_VAR) {
        Some((url, token)) => execute(command, &url, &token),
        None => Outcome::refused(format!(
            "floti desktop runs inside a Floti session that was given its desktop tools: {DESKTOP_URL_VAR} and {TOKEN_VAR} are not set here."
        )),
    };
    print_outcome(&outcome)
}

/// Calls the tool `command` stands for at `url`, as the session `token`
/// names: its sentence, or with `--json` the JSON it answered beside it.
pub fn execute(command: &Command, url: &str, token: &str) -> Outcome {
    match call(DESKTOP, url, token, command.tool, command.arguments.clone()) {
        Ok(answer) => {
            let first = answer.blocks.first().cloned().unwrap_or_default();
            if answer.failed {
                Outcome::refused(first)
            } else if command.json {
                Outcome::done(answer.blocks.get(1).cloned().unwrap_or(first))
            } else {
                Outcome::done(first)
            }
        }
        Err(problem) => Outcome::refused(problem),
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;
    use crate::agent_cli::tests::{host, rpc_result, tool_answer};

    fn args(words: &[&str]) -> Vec<String> {
        words.iter().map(|word| (*word).to_owned()).collect()
    }

    fn here() -> PathBuf {
        std::env::temp_dir().join("a session folder")
    }

    fn open(arguments: Value, json: bool) -> Command {
        Command {
            tool: "desktop_open",
            arguments,
            json,
        }
    }

    #[test]
    fn open_takes_each_view_with_what_it_needs_and_makes_a_relative_path_absolute_here() {
        let src = here().join("src").join("main.rs").display().to_string();
        assert_eq!(
            parse(
                &args(&["open", "file", "src/main.rs", "--line", "42"]),
                &here()
            ),
            Ok(open(
                json!({ "view": "file", "path": here().join("src/main.rs").display().to_string(), "line": 42 }),
                false
            ))
        );
        let Ok(command) = parse(
            &args(&["open", "file", "--line=7", "--json", &src]),
            &here(),
        ) else {
            panic!("a file");
        };
        assert_eq!(
            command,
            open(json!({ "view": "file", "path": src, "line": 7 }), true)
        );
        assert_eq!(
            parse(&args(&["open", "file", "--changes", &src]), &here()),
            Ok(open(
                json!({ "view": "file", "path": src, "changes": true }),
                false
            ))
        );
        let absolute = here().join("docs").display().to_string();
        assert_eq!(
            parse(&args(&["open", "folder", &absolute]), &here()),
            Ok(open(json!({ "view": "folder", "path": absolute }), false))
        );
        assert_eq!(
            parse(&args(&["open", "project", "."]), &here()),
            Ok(open(
                json!({ "view": "project", "path": here().join(".").display().to_string() }),
                false
            ))
        );
        assert_eq!(
            parse(&args(&["open", "history", "login", "bug"]), &here()),
            Ok(open(
                json!({ "view": "history", "search": "login bug" }),
                false
            ))
        );
        assert_eq!(
            parse(&args(&["open", "history"]), &here()),
            Ok(open(json!({ "view": "history", "search": "" }), false))
        );
        assert_eq!(
            parse(&args(&["open", "settings", "agents"]), &here()),
            Ok(open(
                json!({ "view": "settings", "section": "agents" }),
                false
            ))
        );
        assert_eq!(
            parse(&args(&["open", "settings"]), &here()),
            Ok(open(json!({ "view": "settings" }), false))
        );
        // What follows `--` is a word even where it starts with dashes.
        assert_eq!(
            parse(&args(&["open", "file", "--", "--odd name.txt"]), &here()),
            Ok(open(
                json!({ "view": "file", "path": here().join("--odd name.txt").display().to_string() }),
                false
            ))
        );
    }

    #[test]
    fn settings_takes_only_json_and_set_takes_names_and_values_read_as_json_where_they_are() {
        assert_eq!(
            parse(&args(&["settings"]), &here()),
            Ok(Command {
                tool: "desktop_settings",
                arguments: json!({}),
                json: false
            })
        );
        assert_eq!(
            parse(&args(&["settings", "--json"]), &here()).map(|command| command.json),
            Ok(true)
        );
        let folder = here().display().to_string();
        let roots = json!([folder]).to_string();
        assert_eq!(
            parse(
                &args(&[
                    "set",
                    "sessionAgents",
                    "false",
                    "agentDepth",
                    "1",
                    "browserReach",
                    "local",
                    "accentColor",
                    "null",
                    "scanRoots",
                    &roots,
                    "--host",
                    "build-box",
                    "--json"
                ]),
                &here()
            ),
            Ok(Command {
                tool: "desktop_set",
                arguments: json!({
                    "changes": {
                        "sessionAgents": false,
                        "agentDepth": 1,
                        "browserReach": "local",
                        "accentColor": null,
                        "scanRoots": [folder],
                    },
                    "host": "build-box",
                }),
                json: true
            })
        );
        // A path that is not JSON is the text as typed; `--` keeps a value
        // that starts with dashes.
        assert_eq!(
            parse(
                &args(&["set", "--host=laptop", "--", "terminalFontFamily", "--odd"]),
                &here()
            ),
            Ok(Command {
                tool: "desktop_set",
                arguments: json!({
                    "changes": { "terminalFontFamily": "--odd" },
                    "host": "laptop",
                }),
                json: false
            })
        );
        assert_eq!(
            parse(
                &args(&["set", "terminalShell", "C:\\shells\\pwsh.exe"]),
                &here()
            )
            .map(|command| command.arguments),
            Ok(json!({ "changes": { "terminalShell": "C:\\shells\\pwsh.exe" } }))
        );
        for (words, says) in [
            (&["settings", "agents"][..], "lists every setting"),
            (&["set"][..], "Give each setting its new value"),
            (
                &["set", "sessionAgents"][..],
                "Give each setting its new value",
            ),
            (
                &["set", "agentDepth", "1", "agentDepth", "2"][..],
                "named twice",
            ),
            (&["set", "agentDepth", "1", "--host"][..], "takes the host"),
            (&["set", "agentDepth", "1", "--host="][..], "takes the host"),
            (
                &["set", "agentDepth", "1", "--wait"][..],
                "not a floti desktop set option",
            ),
        ] {
            let refused = parse(&args(words), &here()).unwrap_err();
            assert!(refused.contains(says), "{words:?}: {refused}");
        }
    }

    #[test]
    fn status_takes_only_json_and_log_takes_a_word_and_how_many_lines() {
        assert_eq!(
            parse(&args(&["status", "--json"]), &here()),
            Ok(Command {
                tool: "desktop_status",
                arguments: json!({}),
                json: true
            })
        );
        assert_eq!(
            parse(&args(&["log"]), &here()),
            Ok(Command {
                tool: "desktop_log",
                arguments: json!({}),
                json: false
            })
        );
        assert_eq!(
            parse(
                &args(&["log", "plugin", "--lines", "500", "--json"]),
                &here()
            ),
            Ok(Command {
                tool: "desktop_log",
                arguments: json!({ "word": "plugin", "lines": 500 }),
                json: true
            })
        );
        assert_eq!(
            parse(&args(&["log", "--lines=3", "--", "--odd"]), &here())
                .map(|command| command.arguments),
            Ok(json!({ "word": "--odd", "lines": 3 }))
        );
        for (words, says) in [
            (&["status", "now"][..], "says how Floti stands"),
            (&["log", "a", "b"][..], "one word"),
            (&["log", "--lines"][..], "takes how many"),
            (&["log", "--lines", "0"][..], "from 1 to 500"),
            (&["log", "--lines", "501"][..], "from 1 to 500"),
            (&["log", "--since"][..], "not a floti desktop log option"),
        ] {
            let refused = parse(&args(words), &here()).unwrap_err();
            assert!(refused.contains(says), "{words:?}: {refused}");
        }
    }

    #[test]
    fn retry_and_plugin_take_one_thing_log_a_plugin_and_history_a_past_session() {
        for (words, tool, arguments) in [
            (
                &["retry", "--plugin", "p"][..],
                RETRY_TOOL,
                json!({ "plugin": "p" }),
            ),
            (
                &["retry", "--host", "h"],
                RETRY_TOOL,
                json!({ "host": "h" }),
            ),
            (
                &["plugin", "add", "my plugin"],
                PLUGIN_TOOL,
                json!({ "add": absolute("my plugin", &here()) }),
            ),
            (
                &["plugin", "remove", "p"],
                PLUGIN_TOOL,
                json!({ "remove": "p" }),
            ),
            (
                &["log", "--plugin", "p", "error"],
                LOG_TOOL,
                json!({ "plugin": "p", "word": "error" }),
            ),
            (
                &["open", "plugin", "The", "rent"],
                OPEN_TOOL,
                json!({ "view": "plugin", "link": "The rent" }),
            ),
            (
                &["open", "history", "--past", "0123456789"],
                OPEN_TOOL,
                json!({ "view": "history", "past": "0123456789", "search": "" }),
            ),
        ] {
            let parsed = parse(&args(words), &here()).unwrap();
            assert_eq!((parsed.tool, parsed.arguments), (tool, arguments));
        }
        for bad in [
            &["retry"][..],
            &["retry", "p"],
            &["log", "--plugin"],
            &["plugin", "p"],
        ] {
            assert!(parse(&args(bad), &here()).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn local_models_takes_nothing_or_one_thing() {
        let options = || Ok("{\"id\":\"one\",\"contextSize\":null}".to_owned());
        for (words, arguments) in [
            (&[][..], json!({})),
            (&["unload", "one"], json!({ "unload": "one" })),
            (
                &["addServer", "localhost:8000"],
                json!({ "addServer": "localhost:8000" }),
            ),
            (
                &["addFolder", "models"],
                json!({ "addFolder": absolute("models", &here()) }),
            ),
            (
                &["setOptions", "-"],
                json!({ "setOptions": { "id": "one", "contextSize": null } }),
            ),
        ] {
            let parsed = parse_local_models(&args(words), &here(), options).unwrap();
            assert_eq!(
                (parsed.tool, parsed.arguments),
                (LOCAL_MODELS_TOOL, arguments)
            );
        }
        for bad in [&["unload"][..], &["setOptions", "one"], &["load", "one"]] {
            assert!(parse_local_models(&args(bad), &here(), options).is_err());
        }
    }

    #[test]
    fn pi_takes_nothing_or_one_thing_and_reads_a_long_one_from_standard_input() {
        let set = || Ok("{\"tools\":{\"grep\":true}}".to_owned());
        for (words, arguments) in [
            (&[][..], json!({})),
            (&["install", "npm:a"], json!({ "install": "npm:a" })),
            (
                &["install", "./mine"],
                json!({ "install": absolute("./mine", &here()) }),
            ),
            (&["update", "models"], json!({ "update": "models" })),
            (
                &["set", "-"],
                json!({ "set": { "tools": { "grep": true } } }),
            ),
            (
                &["findModels", "{\"id\":\"lab\"}"],
                json!({ "findModels": { "id": "lab" } }),
            ),
        ] {
            let parsed = parse_pi(&args(words), &here(), set).unwrap();
            assert_eq!((parsed.tool, parsed.arguments), (PI_TOOL, arguments));
        }
        for bad in [&["install"][..], &["set", "grep"], &["signIn", "openai"]] {
            assert!(parse_pi(&args(bad), &here(), set).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn panels_takes_a_session_or_a_group_and_arrange_takes_steps_with_their_files_made_absolute() {
        for (words, arguments) in [
            (&["panels"][..], json!({})),
            (&["panels", "--session", "12"][..], json!({ "session": 12 })),
            (&["panels", "--group", "ab"][..], json!({ "group": "ab" })),
        ] {
            assert_eq!(
                parse(&args(words), &here()),
                Ok(Command {
                    tool: "desktop_panels",
                    arguments,
                    json: false
                })
            );
        }
        let steps =
            r#"[{"do":"open","file":"src/main.rs","side":"right"},{"do":"close","panel":"x"}]"#;
        let arranged = Ok(Command {
            tool: "desktop_arrange",
            arguments: json!({ "steps": [
                { "do": "open", "file": here().join("src/main.rs").display().to_string(), "side": "right" },
                { "do": "close", "panel": "x" },
            ] }),
            json: true,
        });
        assert_eq!(
            parse(&args(&["arrange", steps, "--json"]), &here()),
            arranged
        );
        assert_eq!(
            parse_arrange(&args(&["-", "--json"]), &here(), || Ok(steps.to_owned())),
            arranged
        );
        for (words, says) in [
            (&["panels", "--session", "x"][..], "a session's number"),
            (&["panels", "all"][..], "--session <n> or --group <id>"),
            (&["arrange"][..], "one JSON list"),
            (&["arrange", "unzoom"][..], "not a JSON list"),
        ] {
            let refused = parse(&args(words), &here()).unwrap_err();
            assert!(refused.contains(says), "{words:?}: {refused}");
        }
    }

    #[test]
    fn open_refuses_what_it_cannot_read_saying_why() {
        for (words, says) in [
            (&[][..], "Say what to do"),
            (&["close"][..], "not a floti desktop command"),
            (&["open"][..], "Say which view"),
            (&["open", "plugin"], "Name the plugin page"),
            (&["open", "window"][..], "not a view"),
            (&["open", "file"][..], "Name the one file"),
            (&["open", "file", "a", "b"][..], "Name the one file"),
            (&["open", "file", "a", "--line"][..], "takes the line"),
            (
                &["open", "file", "a", "--line", "0"][..],
                "lines count from 1",
            ),
            (
                &["open", "file", "a", "--line", "ten"][..],
                "lines count from 1",
            ),
            (
                &["open", "folder", "a", "--line", "3"][..],
                "only with a file",
            ),
            (
                &["open", "folder", "a", "--changes"][..],
                "only with a file",
            ),
            (
                &["open", "file", "a", "--wait"][..],
                "not a floti desktop open option",
            ),
            (
                &["open", "settings", "agents", "browser"][..],
                "one Settings section",
            ),
        ] {
            let refused = parse(&args(words), &here()).unwrap_err();
            assert!(refused.contains(says), "{words:?}: {refused}");
        }
    }

    #[test]
    fn open_prints_the_tools_sentence_or_its_json_and_a_refusal_exits_1() {
        let opened = host(vec![
            rpc_result(json!({})),
            tool_answer(
                false,
                &[
                    "Opened main.rs beside your session.",
                    r#"{"opened":"file"}"#,
                ],
            ),
            rpc_result(json!({})),
            tool_answer(
                false,
                &[
                    "Opened main.rs beside your session.",
                    r#"{"opened":"file"}"#,
                ],
            ),
        ]);
        let command = open(json!({ "view": "file", "path": "/x/main.rs" }), false);
        assert_eq!(
            execute(&command, &opened.url, "secret-token"),
            Outcome::done("Opened main.rs beside your session.".to_owned())
        );
        let as_json = open(json!({ "view": "file", "path": "/x/main.rs" }), true);
        assert_eq!(
            execute(&as_json, &opened.url, "secret-token"),
            Outcome::done(r#"{"opened":"file"}"#.to_owned())
        );
        let seen = opened.seen.lock().unwrap().clone();
        let call = seen.last().expect("the call");
        assert!(call.contains(r#""name":"desktop_open""#), "{call}");
        assert!(
            call.contains("Authorization: Bearer secret-token"),
            "{call}"
        );

        let refused = host(vec![
            rpc_result(json!({})),
            tool_answer(true, &["There is no file at /x/main.rs."]),
        ]);
        let outcome = execute(&command, &refused.url, "secret-token");
        assert_eq!(outcome.code, 1);
        assert!(outcome.err.unwrap().contains("There is no file at"));

        // A launch without the desktop tools has no route for them.
        let off = host(vec![(404, String::new())]);
        let outcome = execute(&command, &off.url, "secret-token");
        assert_eq!(outcome.code, 1);
        let message = outcome.err.expect("a message");
        assert!(message.contains("no desktop tools"), "{message}");
        assert!(!message.contains("secret-token"), "{message}");
    }
}
