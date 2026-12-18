//! Command lines, split into the simple commands they run, and the word
//! patterns of `command` rules.
//!
//! The splitter reads a line the way a POSIX shell would and refuses
//! anything it cannot read with confidence: a refusal means no rule can
//! allow the line. It splits on `;`, newlines, `&&`, `||`, `|`, `|&` and
//! `&`; a `$(...)` or backtick substitution is split as well, its commands
//! becoming parts of the line, and the word holding it is no longer exact.
//! Redirections to and from files become reads and writes of those files.
//!
//! It refuses subshells, groups and brace expansions (`(`, a `{` other than
//! `{}`, and a keyword where a command would start), arithmetic (`$((`),
//! here-documents and here-strings, process substitution, `$'...'` and
//! `$"..."` quoting, unterminated quotes and an operator with no command on
//! one side.
//!
//! A line is read for the [`Shell`] that runs it. PowerShell and cmd quote
//! differently from a POSIX shell, so for them a backslash is an ordinary
//! character, and whatever their quoting would read differently is refused
//! rather than read: a backslash before a quote, a backtick, a curly quote,
//! a carriage return not before a line feed and whitespace outside ASCII;
//! for cmd also `%`, `^` and `!`, and for PowerShell `--%`. PowerShell reads
//! `''` inside single quotes and `""` inside double quotes as one quote;
//! cmd has no single quotes and no comments.

use super::path::glob_match;

/// The shell a command line is run by.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Shell {
    /// sh, bash, zsh and their kin.
    Posix,
    /// Windows PowerShell or PowerShell 7.
    PowerShell,
    /// Windows' cmd.exe.
    Cmd,
}

/// One word of a command, unquoted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Word {
    /// The word with quotes and escapes removed. What an expansion,
    /// substitution or wildcard stands for is not in it.
    pub text: String,
    /// The word as written.
    pub raw: String,
    /// Whether `text` is exactly what the shell passes: no variable,
    /// substitution or unquoted wildcard in it.
    pub exact: bool,
    /// Whether it is an assignment (`NAME=value`, `NAME+=value`,
    /// `NAME[i]=value`) before a command.
    assignment: bool,
}

/// Whether a POSIX word as written assigns a variable.
fn is_assignment(raw: &str) -> bool {
    let name_end = raw
        .char_indices()
        .find(|&(at, c)| !(c == '_' || c.is_ascii_alphabetic() || (at > 0 && c.is_ascii_digit())))
        .map_or(raw.len(), |(at, _)| at);
    if name_end == 0 {
        return false;
    }
    let mut rest = &raw[name_end..];
    if rest.starts_with('[') {
        let Some(close) = rest.find(']') else {
            return false;
        };
        rest = &rest[close + 1..];
    }
    rest.starts_with('=') || rest.starts_with("+=")
}

/// A file a command's redirection reads or writes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Redirect {
    Read(Word),
    Write(Word),
}

/// One simple command: its words and the files it redirects.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct SimpleCommand {
    pub words: Vec<Word>,
    pub redirects: Vec<Redirect>,
}

impl SimpleCommand {
    /// The words after any leading assignments: the command and its
    /// arguments.
    pub(super) fn command_words(&self) -> &[Word] {
        let skip = self.words.iter().take_while(|w| w.assignment).count();
        &self.words[skip..]
    }

    /// The command as written, its words without its redirections.
    pub(super) fn text(&self) -> String {
        self.words
            .iter()
            .map(|word| word.raw.as_str())
            .collect::<Vec<_>>()
            .join(" ")
    }

    /// The runs of words deny and ask rules are matched against: all the
    /// words, the command after any assignments, and after a wrapper
    /// (`env`, `sudo`, `xargs`, ...) every run that could be the command it
    /// runs. Matching more runs than the wrapper uses only refuses more.
    pub(super) fn lenient_views(&self) -> Vec<&[Word]> {
        let command = self.command_words();
        let mut views = vec![self.words.as_slice(), command];
        if command
            .first()
            .is_some_and(|w| w.exact && WRAPPERS.contains(&program_name(&w.text).as_str()))
        {
            views.extend((1..command.len()).map(|k| &command[k..]));
        }
        views
    }

    /// The scripts this command hands to a shell: `bash -c '<script>'`,
    /// `pwsh -Command <script>`, `cmd /c <script>`, wrapped or not. A script
    /// that is not a literal cannot be read.
    pub(super) fn scripts(&self) -> Result<Vec<(Shell, String)>, Unsplittable> {
        let mut out = Vec::new();
        for view in self.lenient_views() {
            let Some(first) = view.first().filter(|w| w.exact) else {
                continue;
            };
            let program = program_name(&first.text);
            let script = if POSIX_SHELLS.contains(&program.as_str()) {
                posix_script(&view[1..])?.map(|words| (Shell::Posix, words))
            } else if program == "pwsh" || program == "powershell" {
                powershell_script(&view[1..])?.map(|words| (Shell::PowerShell, words))
            } else if program == "cmd" {
                cmd_script(&view[1..]).map(|words| (Shell::Cmd, words))
            } else {
                None
            };
            if let Some((shell, words)) = script {
                if words.iter().any(|w| !w.exact) {
                    return Err(Unsplittable("a script given to a shell is not a literal"));
                }
                let text = words
                    .iter()
                    .map(|w| w.text.as_str())
                    .collect::<Vec<_>>()
                    .join(" ");
                if !out.contains(&(shell, text.clone())) {
                    out.push((shell, text));
                }
            }
        }
        Ok(out)
    }
}

/// Programs that run the command named in their arguments.
const WRAPPERS: &[&str] = &[
    "env", "command", "exec", "nohup", "timeout", "nice", "time", "sudo", "doas", "xargs", "call",
    "start",
];

const POSIX_SHELLS: &[&str] = &["sh", "bash", "zsh", "dash", "ksh", "ash"];

/// The script word of `sh [options] -c <script>`, if `-c` is given.
fn posix_script(args: &[Word]) -> Result<Option<&[Word]>, Unsplittable> {
    let mut has_c = false;
    let mut at = 0;
    while let Some(word) = args.get(at) {
        let text = word.text.as_str();
        if !word.exact && (text.is_empty() || text.starts_with(['-', '+'])) {
            return Err(Unsplittable("a shell's options are not literal"));
        }
        match text {
            "-o" | "+o" | "-O" | "+O" => at += 1,
            t if t.starts_with("--") => {}
            t if t.len() > 1 && t.starts_with(['-', '+']) => {
                has_c |= t.starts_with('-') && t.contains('c')
            }
            _ => return Ok(has_c.then(|| &args[at..=at])),
        }
        at += 1;
    }
    if has_c {
        return Err(Unsplittable("`-c` names no script"));
    }
    Ok(None)
}

/// The words of `pwsh [options] -Command <words>`, or of the positional
/// command Windows PowerShell runs. An encoded command cannot be read.
fn powershell_script(args: &[Word]) -> Result<Option<&[Word]>, Unsplittable> {
    const VALUED: &[&str] = &[
        "executionpolicy",
        "ep",
        "windowstyle",
        "w",
        "workingdirectory",
        "wd",
        "version",
        "v",
        "configurationname",
        "config",
        "outputformat",
        "o",
        "of",
        "inputformat",
        "if",
        "inp",
        "psconsolefile",
        "settingsfile",
        "settings",
        "custompipename",
    ];
    let mut at = 0;
    while let Some(word) = args.get(at) {
        if !word.exact {
            return Err(Unsplittable("PowerShell's arguments are not literal"));
        }
        let Some(name) = word.text.strip_prefix('-').map(str::to_lowercase) else {
            return Ok(Some(&args[at..]));
        };
        let name = name.trim_start_matches('-');
        if name == "c" || name == "co" || (name.starts_with("com") && "command".starts_with(name)) {
            return Ok(Some(&args[at + 1..]));
        }
        if name == "f" || (name.starts_with("fi") && "file".starts_with(name)) {
            return Ok(None);
        }
        if name.starts_with("ex") || VALUED.contains(&name) {
            at += 1;
        } else if name.starts_with('e') {
            return Err(Unsplittable("an encoded PowerShell command"));
        }
        at += 1;
    }
    Ok(None)
}

/// The words after `cmd ... /c` (or `/k`, `/r`).
fn cmd_script(args: &[Word]) -> Option<&[Word]> {
    let at = args
        .iter()
        .position(|w| matches!(w.text.to_lowercase().as_str(), "/c" | "/k" | "/r"))?;
    Some(&args[at + 1..])
}

/// Why a line could not be split.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Unsplittable(pub &'static str);

/// How deep substitutions may nest before a line is refused.
const MAX_DEPTH: usize = 16;

/// Words that start a compound command in a POSIX shell, PowerShell or
/// cmd, which the splitter does not read.
const KEYWORDS: &[&str] = &[
    "if", "then", "else", "elif", "fi", "for", "foreach", "while", "until", "do", "done", "case",
    "esac", "function", "filter", "select", "coproc", "switch", "try", "catch", "finally", "trap",
    "param", "goto", "rem", "[[", "]]", "{", "}", "!",
];

/// The simple commands `line` runs in `shell`, substitutions' commands
/// included.
pub(super) fn split(line: &str, shell: Shell) -> Result<Vec<SimpleCommand>, Unsplittable> {
    split_at_depth(line, shell, 0)
}

pub(super) fn split_at_depth(
    line: &str,
    shell: Shell,
    depth: usize,
) -> Result<Vec<SimpleCommand>, Unsplittable> {
    if depth > MAX_DEPTH {
        return Err(Unsplittable("substitutions nest too deep"));
    }
    if shell != Shell::Posix {
        windows_shell_check(line, shell)?;
    }
    let mut parser = Parser {
        chars: line.chars().collect(),
        pos: 0,
        depth,
        shell,
    };
    let commands = parser.list(None)?;
    if commands.is_empty() {
        return Err(Unsplittable("there is no command"));
    }
    Ok(commands)
}

/// What PowerShell or cmd would read differently from the reading below.
fn windows_shell_check(line: &str, shell: Shell) -> Result<(), Unsplittable> {
    let chars: Vec<char> = line.chars().collect();
    for (at, &c) in chars.iter().enumerate() {
        let next = chars.get(at + 1).copied();
        match c {
            '\\' if matches!(next, Some('"' | '\'')) => {
                return Err(Unsplittable("a backslash before a quote"));
            }
            '`' => return Err(Unsplittable("a backtick")),
            '\u{2018}' | '\u{2019}' | '\u{201A}' | '\u{201B}' | '\u{201C}' | '\u{201D}'
            | '\u{201E}' | '\u{201F}' => return Err(Unsplittable("a curly quote")),
            '\r' if next != Some('\n') => {
                return Err(Unsplittable("a carriage return not before a line feed"));
            }
            c if c.is_whitespace() && !c.is_ascii() => {
                return Err(Unsplittable("whitespace outside ASCII"));
            }
            '%' | '^' | '!' if shell == Shell::Cmd => {
                return Err(Unsplittable("a cmd expansion or escape"));
            }
            _ => {}
        }
    }
    if shell == Shell::PowerShell && line.contains("--%") {
        return Err(Unsplittable("PowerShell's stop-parsing token"));
    }
    Ok(())
}

struct Parser {
    chars: Vec<char>,
    pos: usize,
    depth: usize,
    shell: Shell,
}

/// What separates one command from the next.
#[derive(PartialEq, Eq)]
enum Separator {
    /// A newline: an empty command before it is fine.
    Newline,
    /// `;` or `&`: needs a command before it.
    End,
    /// `&&`, `||`, `|`, `|&`: needs a command on both sides.
    Join,
}

impl Parser {
    fn peek(&self) -> Option<char> {
        self.chars.get(self.pos).copied()
    }

    fn peek_at(&self, offset: usize) -> Option<char> {
        self.chars.get(self.pos + offset).copied()
    }

    /// The commands up to the end, or up to `close` (`)` of a `$(`).
    fn list(&mut self, close: Option<char>) -> Result<Vec<SimpleCommand>, Unsplittable> {
        let mut out = Vec::new();
        let mut current = SimpleCommand::default();
        let mut joined = false;
        loop {
            self.skip_blanks();
            let Some(c) = self.peek() else {
                if close.is_some() {
                    return Err(Unsplittable("a substitution is not closed"));
                }
                break;
            };
            if Some(c) == close {
                self.pos += 1;
                break;
            }
            let separator = match c {
                '\n' => {
                    self.pos += 1;
                    Some(Separator::Newline)
                }
                ';' => {
                    self.pos += 1;
                    if self.peek() == Some(';') {
                        return Err(Unsplittable("`;;` belongs to a case statement"));
                    }
                    Some(Separator::End)
                }
                '&' if self.peek_at(1) == Some('&') => {
                    self.pos += 2;
                    Some(Separator::Join)
                }
                '&' if self.peek_at(1) == Some('>') => None,
                '&' => {
                    self.pos += 1;
                    Some(Separator::End)
                }
                '|' => {
                    self.pos += 1;
                    if matches!(self.peek(), Some('|' | '&')) {
                        self.pos += 1;
                    }
                    Some(Separator::Join)
                }
                _ => None,
            };
            if let Some(separator) = separator {
                if current.words.is_empty() && current.redirects.is_empty() {
                    // Blank lines, and a line break after `&&` or `|`.
                    if separator == Separator::Newline {
                        continue;
                    }
                    return Err(Unsplittable("an operator has no command before it"));
                }
                out.push(std::mem::take(&mut current));
                joined = separator == Separator::Join;
                continue;
            }
            if c == '#' && self.shell != Shell::Cmd {
                self.skip_comment();
                continue;
            }
            if c == '<' || c == '>' || c == '&' {
                if let Some(redirect) = self.redirect(close, &mut out)? {
                    current.redirects.push(redirect);
                }
                continue;
            }
            let word = self.word(close, &mut out)?;
            // A number written right against `<` or `>` names a stream.
            if word.raw.chars().all(|c| c.is_ascii_digit())
                && matches!(self.peek(), Some('<' | '>'))
            {
                if let Some(redirect) = self.redirect(close, &mut out)? {
                    current.redirects.push(redirect);
                }
                continue;
            }
            let starts_command = current.command_words().is_empty() && !word.assignment;
            if starts_command && KEYWORDS.contains(&word.raw.to_lowercase().as_str()) {
                return Err(Unsplittable("a compound command"));
            }
            // cmd ends a command's name at characters other shells keep in
            // it (`del,x` runs `del`).
            if starts_command && self.shell == Shell::Cmd && word.raw.contains([',', '=', '/', '+'])
            {
                return Err(Unsplittable("a cmd command name with a delimiter in it"));
            }
            current.words.push(word);
            joined = false;
        }
        if joined {
            return Err(Unsplittable("an operator has no command after it"));
        }
        if !current.words.is_empty() || !current.redirects.is_empty() {
            out.push(current);
        }
        Ok(out)
    }

    fn skip_blanks(&mut self) {
        while let Some(c) = self.peek() {
            if c == ' ' || c == '\t' || c == '\r' {
                self.pos += 1;
            } else if c == '\\' && self.peek_at(1) == Some('\n') && self.shell == Shell::Posix {
                self.pos += 2;
            } else {
                break;
            }
        }
    }

    fn skip_comment(&mut self) {
        while let Some(c) = self.peek() {
            if c == '\n' {
                break;
            }
            self.pos += 1;
        }
    }

    /// A redirection at `<`, `>` or `&>`. Duplicating or closing a stream
    /// (`2>&1`, `>&-`) touches no file and gives nothing.
    fn redirect(
        &mut self,
        close: Option<char>,
        subs: &mut Vec<SimpleCommand>,
    ) -> Result<Option<Redirect>, Unsplittable> {
        let c = self.peek().expect("at a redirection");
        self.pos += 1;
        let write = match c {
            '&' => {
                // `&>` and `&>>`.
                self.pos += 1;
                if self.peek() == Some('>') {
                    self.pos += 1;
                }
                true
            }
            '>' => {
                match self.peek() {
                    Some('>' | '|') => self.pos += 1,
                    Some('(') => return Err(Unsplittable("process substitution")),
                    Some('&') => {
                        self.pos += 1;
                        if self.duplicate() {
                            return Ok(None);
                        }
                    }
                    _ => {}
                }
                true
            }
            _ => {
                match self.peek() {
                    Some('<') => return Err(Unsplittable("a here-document or here-string")),
                    Some('>') => return Err(Unsplittable("`<>` opens a file both ways")),
                    Some('(') => return Err(Unsplittable("process substitution")),
                    Some('&') => {
                        self.pos += 1;
                        if self.duplicate() {
                            return Ok(None);
                        }
                        return Err(Unsplittable("`<&` names no stream"));
                    }
                    _ => {}
                }
                false
            }
        };
        self.skip_blanks();
        match self.peek() {
            None | Some('\n' | ';' | '|' | '&' | '<' | '>' | '#') => {
                return Err(Unsplittable("a redirection names no file"));
            }
            Some(c) if Some(c) == close => {
                return Err(Unsplittable("a redirection names no file"));
            }
            _ => {}
        }
        let target = self.word(close, subs)?;
        Ok(Some(if write {
            Redirect::Write(target)
        } else {
            Redirect::Read(target)
        }))
    }

    /// After `>&` or `<&`: a stream number or `-`, consumed.
    fn duplicate(&mut self) -> bool {
        let start = self.pos;
        while self.peek().is_some_and(|c| c.is_ascii_digit()) {
            self.pos += 1;
        }
        if self.pos == start && self.peek() == Some('-') {
            self.pos += 1;
        }
        if self.pos > start && !self.peek().is_some_and(is_word_char_start) {
            return true;
        }
        self.pos = start;
        false
    }

    /// One word, with any substitution's commands added to `subs`.
    fn word(
        &mut self,
        close: Option<char>,
        subs: &mut Vec<SimpleCommand>,
    ) -> Result<Word, Unsplittable> {
        let start = self.pos;
        let mut text = String::new();
        let mut exact = true;
        let posix = self.shell == Shell::Posix;
        while let Some(c) = self.peek() {
            if Some(c) == close
                || matches!(c, ' ' | '\t' | '\r' | '\n' | ';' | '&' | '|' | '<' | '>')
            {
                break;
            }
            match c {
                '\'' if self.shell != Shell::Cmd => {
                    self.pos += 1;
                    loop {
                        match self.peek() {
                            None => return Err(Unsplittable("a quote is not closed")),
                            // PowerShell: `''` is one quote inside the string.
                            Some('\'') if !posix && self.peek_at(1) == Some('\'') => {
                                text.push('\'');
                                self.pos += 1;
                            }
                            Some('\'') => break,
                            Some(c) => text.push(c),
                        }
                        self.pos += 1;
                    }
                    self.pos += 1;
                }
                '"' => {
                    self.pos += 1;
                    self.double_quoted(&mut text, &mut exact, subs)?;
                }
                '$' if self.shell == Shell::Cmd => {
                    text.push(c);
                    self.pos += 1;
                }
                '\\' if !posix => {
                    text.push(c);
                    self.pos += 1;
                }
                '\\' => {
                    self.pos += 1;
                    match self.peek() {
                        None => return Err(Unsplittable("a line ends in an escape")),
                        Some('\n') => {}
                        Some(c) => text.push(c),
                    }
                    self.pos += 1;
                }
                '$' => self.dollar(&mut text, &mut exact, subs)?,
                '`' => self.backticks(&mut exact, subs)?,
                '(' | ')' => return Err(Unsplittable("a subshell, group or array")),
                // `{}` is literal; any other brace may be a brace expansion
                // or a PowerShell script block, which run as more than
                // they show.
                '{' if self.peek_at(1) == Some('}') => {
                    text.push_str("{}");
                    self.pos += 2;
                }
                '{' | '}' => return Err(Unsplittable("a brace expansion or script block")),
                '*' | '?' | '[' | ']' => {
                    exact = false;
                    text.push(c);
                    self.pos += 1;
                }
                c => {
                    text.push(c);
                    self.pos += 1;
                }
            }
        }
        let raw: String = self.chars[start..self.pos].iter().collect();
        let assignment = posix && is_assignment(&raw);
        Ok(Word {
            text,
            raw,
            exact,
            assignment,
        })
    }

    fn double_quoted(
        &mut self,
        text: &mut String,
        exact: &mut bool,
        subs: &mut Vec<SimpleCommand>,
    ) -> Result<(), Unsplittable> {
        let posix = self.shell == Shell::Posix;
        loop {
            match self.peek() {
                None => return Err(Unsplittable("a quote is not closed")),
                // PowerShell: `""` is one quote inside the string.
                Some('"') if self.shell == Shell::PowerShell && self.peek_at(1) == Some('"') => {
                    text.push('"');
                    self.pos += 2;
                }
                Some('"') => {
                    self.pos += 1;
                    return Ok(());
                }
                Some(c @ ('\\' | '$')) if self.shell == Shell::Cmd || (c == '\\' && !posix) => {
                    text.push(c);
                    self.pos += 1;
                }
                Some('\\') => {
                    self.pos += 1;
                    match self.peek() {
                        None => return Err(Unsplittable("a quote is not closed")),
                        Some('\n') => {}
                        Some(c @ ('$' | '`' | '"' | '\\')) => text.push(c),
                        Some(c) => {
                            text.push('\\');
                            text.push(c);
                        }
                    }
                    self.pos += 1;
                }
                Some('$') => self.dollar(text, exact, subs)?,
                Some('`') => self.backticks(exact, subs)?,
                Some(c) => {
                    text.push(c);
                    self.pos += 1;
                }
            }
        }
    }

    /// At `$`: a substitution, a variable, or a plain `$`.
    fn dollar(
        &mut self,
        text: &mut String,
        exact: &mut bool,
        subs: &mut Vec<SimpleCommand>,
    ) -> Result<(), Unsplittable> {
        self.pos += 1;
        match self.peek() {
            Some('(') => {
                if self.peek_at(1) == Some('(') {
                    return Err(Unsplittable("arithmetic"));
                }
                self.pos += 1;
                if self.depth >= MAX_DEPTH {
                    return Err(Unsplittable("substitutions nest too deep"));
                }
                self.depth += 1;
                let inner = self.list(Some(')'))?;
                self.depth -= 1;
                subs.extend(inner);
                *exact = false;
            }
            Some('{') => {
                self.pos += 1;
                loop {
                    match self.peek() {
                        None => return Err(Unsplittable("a `${` is not closed")),
                        Some('}') => break,
                        Some('$' | '`' | '(' | '\'' | '"' | '\\') => {
                            return Err(Unsplittable("an expansion inside `${...}`"));
                        }
                        Some(_) => self.pos += 1,
                    }
                }
                self.pos += 1;
                *exact = false;
            }
            Some(c) if c == '_' || c.is_ascii_alphabetic() => {
                while self
                    .peek()
                    .is_some_and(|c| c == '_' || c.is_ascii_alphanumeric())
                {
                    self.pos += 1;
                }
                *exact = false;
            }
            Some(c) if c.is_ascii_digit() || "?@*#$!-".contains(c) => {
                self.pos += 1;
                *exact = false;
            }
            Some('\'' | '"') => return Err(Unsplittable("`$'...'` or `$\"...\"` quoting")),
            _ => text.push('$'),
        }
        Ok(())
    }

    /// At a backtick: the commands up to the next one.
    fn backticks(
        &mut self,
        exact: &mut bool,
        subs: &mut Vec<SimpleCommand>,
    ) -> Result<(), Unsplittable> {
        self.pos += 1;
        let start = self.pos;
        loop {
            match self.peek() {
                None => return Err(Unsplittable("a backtick is not closed")),
                Some('`') => break,
                // Escapes inside backticks follow rules of their own.
                Some('\\') => return Err(Unsplittable("an escape inside backticks")),
                Some(_) => self.pos += 1,
            }
        }
        let inner: String = self.chars[start..self.pos].iter().collect();
        self.pos += 1;
        subs.extend(split_at_depth(&inner, self.shell, self.depth + 1)?);
        *exact = false;
        Ok(())
    }
}

fn is_word_char_start(c: char) -> bool {
    !matches!(
        c,
        ' ' | '\t' | '\r' | '\n' | ';' | '&' | '|' | '<' | '>' | ')'
    )
}

/// The words of a `command` rule: `git status` is exactly that command,
/// `git status *` that command with any arguments or none.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct CommandPattern(Vec<PatternWord>);

#[derive(Debug, Clone, PartialEq, Eq)]
enum PatternWord {
    /// `*` alone: any number of words, none included.
    Any,
    Literal(String),
    /// A word with `*` in it: any run of characters there.
    Glob(String),
}

impl CommandPattern {
    /// The rule's words, read with the splitter. A rule names one simple
    /// command, with no redirection and nothing the shell would expand.
    pub(super) fn parse(subject: &str) -> Result<Self, String> {
        let commands = split(subject, Shell::Posix)
            .map_err(|Unsplittable(why)| format!("it cannot be read: {why}"))?;
        let [command] = commands.as_slice() else {
            return Err("a command rule names one simple command".into());
        };
        if !command.redirects.is_empty() {
            return Err("a command rule cannot redirect".into());
        }
        let words = command
            .words
            .iter()
            .map(|word| {
                if word.raw == "*" {
                    Ok(PatternWord::Any)
                } else if word.exact {
                    Ok(PatternWord::Literal(word.text.clone()))
                } else if word.text.contains('*')
                    && !word.raw.contains(['$', '`', '?', '[', ']', '{', '}'])
                {
                    Ok(PatternWord::Glob(word.text.clone()))
                } else {
                    Err(format!("`{}` is not a word a rule can name", word.raw))
                }
            })
            .collect::<Result<_, _>>()?;
        Ok(Self(words))
    }

    /// Whether this rule might name something in `line`, a line that could
    /// not be split: it does when it starts with a wildcard, or when its
    /// program appears anywhere in the line as a word, quotes and escapes
    /// set aside.
    pub(super) fn might_name(&self, line: &str) -> bool {
        let program = match self.0.first() {
            Some(PatternWord::Literal(literal)) => program_name(literal),
            _ => return true,
        };
        let unquoted: String = line
            .chars()
            .filter(|c| !matches!(c, '\'' | '"' | '`' | '^'))
            .collect();
        unquoted
            .split(|c: char| c.is_whitespace() || ";&|()<>{}$,=".contains(c))
            .any(|token| {
                program_name(token) == program || program_name(&token.replace('\\', "")) == program
            })
    }

    /// Whether this is `*`: every command.
    pub(super) fn names_every_command(&self) -> bool {
        self.0.iter().all(|word| *word == PatternWord::Any)
    }

    /// Whether `words` match. An inexact word matches only `*`.
    ///
    /// `lenient` is for deny and ask rules, which must not miss a command
    /// written another way: an inexact word matches any rule word, and the
    /// command is compared by its program name, so `rm` names `/bin/rm`,
    /// `RM` and `rm.exe` too.
    pub(super) fn matches(&self, words: &[Word], lenient: bool) -> bool {
        let pattern = &self.0;
        let mut reachable = vec![false; words.len() + 1];
        reachable[0] = true;
        for part in pattern {
            let mut next = vec![false; words.len() + 1];
            for j in 0..=words.len() {
                if !reachable[j] {
                    continue;
                }
                match part {
                    PatternWord::Any => next[j..].iter_mut().for_each(|r| *r = true),
                    PatternWord::Literal(literal) => {
                        let same = |text: &str| {
                            text == literal
                                || (lenient
                                    && j == 0
                                    && program_name(text) == program_name(literal))
                        };
                        if words.get(j).is_some_and(|w| word_is(w, lenient, same)) {
                            next[j + 1] = true;
                        }
                    }
                    PatternWord::Glob(glob) => {
                        if words
                            .get(j)
                            .is_some_and(|w| word_is(w, lenient, |t| glob_match(glob, t, false)))
                        {
                            next[j + 1] = true;
                        }
                    }
                }
            }
            reachable = next;
        }
        reachable[words.len()]
    }
}

fn word_is(word: &Word, lenient: bool, test: impl Fn(&str) -> bool) -> bool {
    if word.exact {
        test(&word.text)
    } else {
        lenient
    }
}

/// A program as named on any OS: no folder, no Windows program extension,
/// no case.
fn program_name(text: &str) -> String {
    let name = text
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or(text)
        .to_lowercase();
    [".exe", ".cmd", ".bat", ".com"]
        .iter()
        .find_map(|ext| name.strip_suffix(ext).filter(|stem| !stem.is_empty()))
        .map_or_else(|| name.clone(), str::to_owned)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parts(line: &str) -> Vec<String> {
        parts_in(Shell::Posix, line)
    }

    fn refused(line: &str) {
        refused_in(Shell::Posix, line);
    }

    /// Each command as its words' text, ` `-joined, with redirects after.
    fn parts_in(shell: Shell, line: &str) -> Vec<String> {
        split(line, shell)
            .unwrap_or_else(|e| panic!("{line:?} did not split: {}", e.0))
            .iter()
            .map(|command| {
                let mut out: Vec<String> = command
                    .words
                    .iter()
                    .map(|w| {
                        if w.exact {
                            w.text.clone()
                        } else {
                            format!("~{}", w.text)
                        }
                    })
                    .collect();
                for redirect in &command.redirects {
                    out.push(match redirect {
                        Redirect::Read(w) => format!("<{}", w.text),
                        Redirect::Write(w) => format!(">{}", w.text),
                    });
                }
                out.join(" ")
            })
            .collect()
    }

    fn refused_in(shell: Shell, line: &str) {
        assert!(
            split(line, shell).is_err(),
            "{line:?} should not split in {shell:?}: {:?}",
            split(line, shell)
        );
    }

    #[test]
    fn splits_on_every_operator() {
        assert_eq!(parts("git status"), ["git status"]);
        assert_eq!(parts("a; b"), ["a", "b"]);
        assert_eq!(parts("a && b || c"), ["a", "b", "c"]);
        assert_eq!(parts("a | b |& c"), ["a", "b", "c"]);
        assert_eq!(parts("a & b &"), ["a", "b"]);
        assert_eq!(parts("a\nb\r\n\nc"), ["a", "b", "c"]);
        assert_eq!(parts("a;b&&c||d|e"), ["a", "b", "c", "d", "e"]);
        assert_eq!(parts("a ;"), ["a"]);
        assert_eq!(parts("a &&\n  b |\n c"), ["a", "b", "c"]);
    }

    #[test]
    fn quotes_keep_operators_inside_one_word() {
        assert_eq!(parts("echo 'a; rm -rf /'"), ["echo a; rm -rf /"]);
        assert_eq!(parts(r#"echo "a && b" c"#), ["echo a && b c"]);
        assert_eq!(
            parts(r#"git commit -m "it's \"done\"""#),
            [r#"git commit -m it's "done""#]
        );
        assert_eq!(parts(r"echo a\;b"), ["echo a;b"]);
        assert_eq!(parts("git log \\\n  --oneline"), ["git log --oneline"]);
        assert_eq!(
            parts(r#"cd "C:\Program Files\x""#),
            [r"cd C:\Program Files\x"]
        );
        assert_eq!(parts("echo hi # rm -rf /"), ["echo hi"]);
        assert_eq!(parts("echo a#b"), ["echo a#b"]);
    }

    #[test]
    fn substitutions_are_parts_of_the_line() {
        assert_eq!(parts("echo $(rm -rf /)"), ["rm -rf /", "echo ~"]);
        assert_eq!(parts("echo `rm -rf /`"), ["rm -rf /", "echo ~"]);
        assert_eq!(
            parts(r#"git commit -m "$(cat msg)""#),
            ["cat msg", "git commit -m ~"]
        );
        assert_eq!(parts("a $(b $(c))"), ["c", "b ~", "a ~"]);
        assert_eq!(parts("x=$(id) git status"), ["id", "~x= git status"]);
        assert_eq!(parts("echo $HOME ${USER} $1"), ["echo ~ ~ ~"]);
        assert_eq!(parts("echo 'it costs $5'"), ["echo it costs $5"]);
        assert_eq!(parts("echo $"), ["echo $"]);
    }

    #[test]
    fn redirections_become_files() {
        assert_eq!(parts("echo hi > out.txt"), ["echo hi >out.txt"]);
        assert_eq!(parts("echo hi>>log"), ["echo hi >log"]);
        assert_eq!(parts("sort < in > out"), ["sort <in >out"]);
        assert_eq!(parts("cmd 2>&1 | tail"), ["cmd", "tail"]);
        assert_eq!(parts("cmd 2>err.txt"), ["cmd >err.txt"]);
        assert_eq!(parts("cmd &> all.txt"), ["cmd >all.txt"]);
        assert_eq!(parts("cmd >&2"), ["cmd"]);
        assert_eq!(parts("cmd >&out.txt"), ["cmd >out.txt"]);
        assert_eq!(parts("cmd >&2x"), ["cmd >2x"]);
        assert_eq!(parts("cmd > \"my file.txt\""), ["cmd >my file.txt"]);
        assert_eq!(parts("> f"), [">f"]);
    }

    #[test]
    fn refuses_what_it_cannot_read() {
        refused("");
        refused("   ");
        refused("echo 'open");
        refused("echo \"open");
        refused("echo $(open");
        refused("echo `open");
        refused("echo \\");
        refused("(cd x; rm y)");
        refused("{ rm x; }");
        refused("echo $((1 + 2))");
        refused("cat <<EOF\nrm -rf /\nEOF");
        refused("cat <<< text");
        refused("diff <(ls a) <(ls b)");
        refused("tee >(rm x)");
        refused("echo $'a\\nb'");
        refused("if true; then rm x; fi");
        refused("for f in *; do rm $f; done");
        refused("case x in a) ;; esac");
        refused("; ls");
        refused("ls && ");
        refused("ls | | wc");
        refused("&& ls");
        refused("ls >");
        refused("ls > | x");
        refused("echo ${a:-$(rm x)}");
        refused("echo `a \\` b`");
        refused("f() { rm x; }");
        refused(&format!("{}x{}", "$(".repeat(20), ")".repeat(20)));
    }

    #[test]
    fn powershell_lines() {
        let ps = |line: &str| parts_in(Shell::PowerShell, line);
        let refused = |line: &str| refused_in(Shell::PowerShell, line);
        assert_eq!(
            ps("Get-ChildItem; Remove-Item x"),
            ["Get-ChildItem", "Remove-Item x"]
        );
        assert_eq!(
            ps("git status | Select-String main"),
            ["git status", "Select-String main"]
        );
        assert_eq!(ps("npm test && npm run lint"), ["npm test", "npm run lint"]);
        assert_eq!(ps("echo $env:PATH"), ["echo ~:PATH"]);
        assert_eq!(
            ps("Write-Output $(Remove-Item x)"),
            ["Remove-Item x", "Write-Output ~"]
        );
        // A backslash is an ordinary character, and quotes double.
        assert_eq!(ps(r"C:\tools\rm.exe -r C:\x"), [r"C:\tools\rm.exe -r C:\x"]);
        assert_eq!(ps(r#"echo "C:\x" ; rm y"#), [r"echo C:\x", "rm y"]);
        assert_eq!(
            ps("echo 'it''s' \"say \"\"hi\"\"\""),
            [r#"echo it's say "hi""#]
        );
        assert_eq!(
            ps("Get-ChildItem\r\nRemove-Item x"),
            ["Get-ChildItem", "Remove-Item x"]
        );
        refused("Get-ChildItem | ForEach-Object { Remove-Item $_ }");
        refused("@(1, 2) | % { $_ }");
        refused("& 'C:\\tool.exe' arg");
        refused("foreach ($f in $files) { rm $f }");
        refused("<# comment #> rm x");
        // What PowerShell would read differently from this reading.
        refused(r#"echo "a\" ; Remove-Item -Recurse x ; echo \"""#);
        refused(r"echo 'a\' ; Remove-Item x");
        refused("Write-Host \"a`nb\"");
        refused("echo '\u{2018} ; Remove-Item x ; \u{2018}'");
        refused("echo \"\u{201C} ; Remove-Item x ; \u{201C}\"");
        refused("git status\rRemove-Item x");
        refused("rm\u{00A0}-rf x");
        refused("rm\u{2003}x");
        refused("cmd --% /c del x");
        // The same lines in POSIX are read as POSIX reads them.
        assert_eq!(parts(r#"echo "a\" ; rm x""#), [r#"echo a" ; rm x"#]);
    }

    #[test]
    fn cmd_lines() {
        let cmd = |line: &str| parts_in(Shell::Cmd, line);
        let refused = |line: &str| refused_in(Shell::Cmd, line);
        assert_eq!(cmd("dir & del x"), ["dir", "del x"]);
        assert_eq!(cmd("dir && del x || echo no"), ["dir", "del x", "echo no"]);
        assert_eq!(cmd("type a | findstr b"), ["type a", "findstr b"]);
        assert_eq!(cmd(r#"del "C:\my dir\x" > nul"#), [r"del C:\my dir\x >nul"]);
        // No single quotes and no comments in cmd.
        assert_eq!(cmd("echo 'a & del x'"), ["echo 'a", "del x'"]);
        assert_eq!(cmd("echo a #& del x"), ["echo a #", "del x"]);
        assert_eq!(cmd("echo $HOME"), ["echo $HOME"]);
        refused("echo %PATH%");
        refused("echo a ^& del x");
        refused("echo hi!");
        refused(r#"echo "a\" & del x"#);
        refused("(dir) & del x");
        refused("del,x");
        refused("dir/s");
        refused("if exist x del x");
        refused("rem & del x");
    }

    #[test]
    fn assignments_include_append_and_subscripts() {
        for line in ["A+=1 rm -rf x", "A[0]=1 rm x", "A[$i]=1 rm x", "_a1=x rm x"] {
            let commands = split(line, Shell::Posix).unwrap();
            let command = commands.last().unwrap().command_words();
            assert_eq!(command[0].text, "rm", "{line}");
        }
        for word in ["A+=1", "A=", "A[x]+=1", "a_b2=c"] {
            assert!(is_assignment(word), "{word}");
        }
        for word in ["=1", "1A=1", "A", "A+1", "A[x", "-A=1", "'A'=1", "A-B=1"] {
            assert!(!is_assignment(word), "{word}");
        }
        let commands = split("A=1 rm x", Shell::PowerShell).unwrap();
        assert_eq!(
            commands[0].command_words()[0].text,
            "A=1",
            "PowerShell has no such form"
        );
    }

    #[test]
    fn wrappers_show_the_command_they_run() {
        let views = |line: &str| -> Vec<String> {
            let commands = split(line, Shell::Posix).unwrap();
            commands[0]
                .lenient_views()
                .iter()
                .map(|view| {
                    view.iter()
                        .map(|w| w.text.as_str())
                        .collect::<Vec<_>>()
                        .join(" ")
                })
                .collect()
        };
        assert!(views("sudo -u root rm -rf x").contains(&"rm -rf x".to_owned()));
        assert!(views("env -i A=1 rm x").contains(&"rm x".to_owned()));
        assert!(views("timeout 5 nice -n 3 rm x").contains(&"rm x".to_owned()));
        assert!(views("xargs -0 rm").contains(&"rm".to_owned()));
        assert!(views("A=1 nohup rm x").contains(&"rm x".to_owned()));
        assert_eq!(views("git rm x"), ["git rm x", "git rm x"], "not a wrapper");
    }

    fn scripts(shell: Shell, line: &str) -> Result<Vec<(Shell, String)>, Unsplittable> {
        let commands = split(line, shell).unwrap();
        commands[0].scripts()
    }

    #[test]
    fn scripts_given_to_shells_are_read() {
        let posix = |s: &str| Ok(vec![(Shell::Posix, s.to_owned())]);
        let pwsh = |s: &str| Ok(vec![(Shell::PowerShell, s.to_owned())]);
        let cmd = |s: &str| Ok(vec![(Shell::Cmd, s.to_owned())]);
        assert_eq!(
            scripts(Shell::Posix, "bash -c 'rm -rf x'"),
            posix("rm -rf x")
        );
        assert_eq!(
            scripts(Shell::Posix, "sh -lc \"rm x; ls\" arg0"),
            posix("rm x; ls")
        );
        assert_eq!(
            scripts(Shell::Posix, "/bin/bash -o pipefail -c 'rm x'"),
            posix("rm x")
        );
        assert_eq!(scripts(Shell::Posix, "sudo bash -c 'rm x'"), posix("rm x"));
        assert_eq!(scripts(Shell::Posix, "bash script.sh"), Ok(vec![]));
        assert_eq!(scripts(Shell::Posix, "git commit -c x"), Ok(vec![]));
        assert!(scripts(Shell::Posix, "bash -c \"$CMD\"").is_err());
        assert!(scripts(Shell::Posix, "bash -c").is_err());
        assert_eq!(
            scripts(
                Shell::PowerShell,
                "pwsh -NoProfile -Command Remove-Item -Recurse x"
            ),
            pwsh("Remove-Item -Recurse x")
        );
        assert_eq!(
            scripts(Shell::Posix, "powershell.exe -c 'Remove-Item x'"),
            pwsh("Remove-Item x")
        );
        assert_eq!(
            scripts(Shell::Posix, "powershell -ep Bypass Remove-Item x"),
            pwsh("Remove-Item x")
        );
        assert_eq!(scripts(Shell::Posix, "pwsh -File x.ps1"), Ok(vec![]));
        assert!(scripts(Shell::Posix, "pwsh -EncodedCommand AAAA").is_err());
        assert!(scripts(Shell::Posix, "pwsh -enc AAAA").is_err());
        assert!(scripts(Shell::PowerShell, "pwsh -Command $script").is_err());
        assert_eq!(scripts(Shell::Posix, "cmd /c del x"), cmd("del x"));
        assert_eq!(
            scripts(Shell::Cmd, "cmd.exe /d /C \"del x & dir\""),
            cmd("del x & dir")
        );
        assert_eq!(scripts(Shell::Cmd, "cmd"), Ok(vec![]));
    }

    #[test]
    fn might_name_looks_for_the_program_anywhere() {
        let might = |rule: &str, line: &str| CommandPattern::parse(rule).unwrap().might_name(line);
        assert!(might("rm *", "(cd x; rm y)"));
        assert!(might("rm *", "echo $(r''m y"));
        assert!(might("rm *", "{ /bin/rm x; }"));
        assert!(might("rm *", r"( C:\tools\RM.EXE x )"));
        assert!(!might("rm *", "(cd x; ls y)"));
        assert!(!might("rm *", "(rmdir x)"));
        assert!(might("* --force", "(anything)"));
        assert!(might("*", "(anything)"));
    }

    #[test]
    fn wildcards_and_braces_are_not_exact() {
        assert_eq!(parts("rm *.rs"), ["rm ~*.rs"]);
        assert_eq!(parts("/bin/r? -rf x"), ["~/bin/r? -rf x"]);
        assert_eq!(parts("find . -exec rm {} ;"), ["find . -exec rm {}"]);
        refused("{rm,-rf,x}");
        refused("echo a{b,c}");
        assert_eq!(parts("rm '*.rs'"), ["rm *.rs"]);
    }

    #[test]
    fn assignments_come_before_the_command() {
        let commands = split("A=1 B=\"x y\" git status", Shell::Posix).unwrap();
        let words: Vec<_> = commands[0]
            .command_words()
            .iter()
            .map(|w| w.text.as_str())
            .collect();
        assert_eq!(words, ["git", "status"]);
        let commands = split("git A=1", Shell::Posix).unwrap();
        assert_eq!(commands[0].command_words().len(), 2);
        let commands = split("'A'=1 x", Shell::Posix).unwrap();
        assert_eq!(
            commands[0].command_words().len(),
            2,
            "a quoted name is no assignment"
        );
    }

    fn rule_matches(rule: &str, line: &str) -> bool {
        let pattern = CommandPattern::parse(rule).unwrap();
        let commands = split(line, Shell::Posix).unwrap();
        pattern.matches(&commands.last().unwrap().words, false)
    }

    #[test]
    fn rules_match_leading_words() {
        assert!(rule_matches("git status", "git status"));
        assert!(!rule_matches("git status", "git status --short"));
        assert!(rule_matches("git status *", "git status"));
        assert!(rule_matches("git status *", "git status --short -b"));
        assert!(!rule_matches("git status *", "git statusx"));
        assert!(!rule_matches("git status *", "git push"));
        assert!(rule_matches("*", "anything at all"));
        assert!(rule_matches("git * --dry-run", "git push origin --dry-run"));
        assert!(rule_matches("npm run test:*", "npm run test:unit"));
        assert!(rule_matches(
            "git log --format=a,b *",
            "git log --format=a,b -3"
        ));
        assert!(rule_matches("cat 'my file.txt'", "cat \"my file.txt\""));
        assert!(
            !rule_matches("git status *", "git $(x)"),
            "an inexact word is no literal"
        );
        assert!(rule_matches("git *", "git $(x)"));
    }

    #[test]
    fn deny_rules_match_leniently() {
        let pattern = CommandPattern::parse("rm *").unwrap();
        let lenient =
            |line: &str| pattern.matches(&split(line, Shell::Posix).unwrap()[0].words, true);
        let strict =
            |line: &str| pattern.matches(&split(line, Shell::Posix).unwrap()[0].words, false);
        assert!(!strict("$RM -rf /"));
        assert!(lenient("$RM -rf /"));
        for line in [
            "/bin/rm -rf x",
            "RM x",
            r#""C:\tools\rm.exe" x"#,
            "rm.EXE x",
        ] {
            assert!(!strict(line), "{line}");
            assert!(lenient(line), "{line}");
        }
        assert!(!lenient("rmdir x"));
        assert!(!lenient("echo rm"));
    }

    #[test]
    fn rule_words_are_one_plain_command() {
        let refused = |rule: &str| CommandPattern::parse(rule).unwrap_err();
        assert_eq!(refused("a; b"), "a command rule names one simple command");
        assert_eq!(refused("a > f"), "a command rule cannot redirect");
        assert_eq!(
            refused("echo $HOME"),
            "`$HOME` is not a word a rule can name"
        );
        assert_eq!(refused("ls ?"), "`?` is not a word a rule can name");
        assert_eq!(refused(""), "it cannot be read: there is no command");
        assert!(refused("echo 'x").starts_with("it cannot be read"));
    }
}
