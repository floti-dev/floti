//! What a page says and what it loads, read from its HTML without drawing
//! it: its text with an outline, the files it names, and what it asks for
//! that a frame with no network and no storage does not give it.
//!
//! The page is read as a browser reads its tags, but in one pass over them
//! and with no tree, so a page that never closes a tag costs no more than
//! one that does.

use std::cell::RefCell;
use std::collections::BTreeSet;

use html5ever::tendril::StrTendril;
use html5ever::tokenizer::states::RawKind;
use html5ever::tokenizer::{
    BufferQueue, Tag, TagKind, Token, TokenSink, TokenSinkResult, Tokenizer, TokenizerOpts,
};
use serde::{Deserialize, Serialize};

/// The most bytes of text one answer to an agent holds: about 2,000 tokens.
/// A page's text is told whole up to it, and cut into sections no longer.
pub const READ_MAX: usize = 8_000;

/// The most text kept of one page.
const TEXT_MAX: usize = 1024 * 1024;

/// One stretch of a page's text: a heading and what is under it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Section {
    /// 1 to 6 as the heading's own; one more for a part of a long stretch.
    pub depth: u8,
    pub title: String,
    /// Where it starts in the text, in bytes.
    pub start: usize,
    /// Where the next section starts, whatever its depth.
    pub end: usize,
    /// Where it ends with the sections under it.
    pub whole: usize,
}

/// A page's text and its sections, which cover all of it, in order.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PageText {
    pub text: String,
    pub sections: Vec<Section>,
}

/// What one HTML file is, says and names.
#[derive(Debug, Default)]
pub struct Page {
    pub title: Option<String>,
    pub description: Option<String>,
    pub text: PageText,
    /// Every address it loads something from, as written.
    pub loads: Vec<String>,
    /// Every address it links to, as written.
    pub links: Vec<String>,
    /// What it does that no viewer lets it, each a sentence's subject and
    /// verb: `it has a frame`.
    pub blocked: BTreeSet<&'static str>,
}

/// Reads `html`.
pub fn read(html: &str) -> Page {
    let queue = BufferQueue::default();
    queue.push_back(StrTendril::from(html));
    let tokenizer = Tokenizer::new(Reader::default(), TokenizerOpts::default());
    let _ = tokenizer.feed(&queue);
    tokenizer.end();
    tokenizer.sink.0.into_inner().finish()
}

/// The elements whose content is not the page's prose.
const UNSAID: &[&str] = &["svg", "template", "noscript", "math"];

/// The elements that stand on lines of their own.
const BLOCKS: &[&str] = &[
    "address",
    "article",
    "aside",
    "blockquote",
    "body",
    "br",
    "dd",
    "details",
    "dialog",
    "div",
    "dl",
    "dt",
    "fieldset",
    "figcaption",
    "figure",
    "footer",
    "form",
    "header",
    "hr",
    "legend",
    "main",
    "nav",
    "section",
    "summary",
    "table",
    "tbody",
    "tfoot",
    "thead",
];

#[derive(Default)]
struct Reader(RefCell<Reading>);

#[derive(Default)]
struct Reading {
    page: Page,
    out: Writer,
    /// How many [`UNSAID`] elements it is inside.
    unsaid: usize,
    /// And how many lists, whose items stand line by line.
    lists: usize,
    /// The element whose raw text is being read, and that text.
    raw: Option<(&'static str, String)>,
    /// The heading being read: its depth and where its line may start.
    heading: Option<(u8, usize)>,
    /// Each heading read: depth, title and where its line starts.
    headings: Vec<(u8, String, usize)>,
}

impl TokenSink for Reader {
    type Handle = ();

    fn process_token(&self, token: Token, _line: u64) -> TokenSinkResult<()> {
        let mut reading = self.0.borrow_mut();
        match token {
            Token::TagToken(tag) => reading.tag(&tag),
            Token::CharacterTokens(text) => {
                reading.characters(&text);
                TokenSinkResult::Continue
            }
            _ => TokenSinkResult::Continue,
        }
    }
}

impl Reading {
    fn characters(&mut self, text: &str) {
        if let Some((_, raw)) = &mut self.raw {
            raw.push_str(text);
        } else if self.unsaid == 0 {
            self.out.words(text);
        }
    }

    fn tag(&mut self, tag: &Tag) -> TokenSinkResult<()> {
        let name: &str = &tag.name;
        match tag.kind {
            TagKind::StartTag => {
                self.names(name, tag);
                let raw = match name {
                    "script" => Some(("script", RawKind::ScriptData)),
                    "style" => Some(("style", RawKind::Rawtext)),
                    "title" if self.unsaid == 0 => Some(("title", RawKind::Rcdata)),
                    _ => None,
                };
                if let Some((name, kind)) = raw {
                    self.raw = Some((name, String::new()));
                    return TokenSinkResult::RawData(kind);
                }
                if UNSAID.contains(&name) {
                    self.unsaid += usize::from(!tag.self_closing);
                } else if self.unsaid == 0 {
                    self.open(name, tag);
                }
            }
            TagKind::EndTag => {
                if let Some((raw, text)) = self.raw.take() {
                    self.raw_read(raw, &text);
                } else if UNSAID.contains(&name) {
                    self.unsaid = self.unsaid.saturating_sub(1);
                } else if self.unsaid == 0 {
                    self.close(name);
                }
            }
        }
        TokenSinkResult::Continue
    }

    /// What the tag loads, links to and asks for.
    fn names(&mut self, name: &str, tag: &Tag) {
        let attr = |wanted: &str| {
            tag.attrs
                .iter()
                .find(|attr| &*attr.name.local == wanted)
                .map(|attr| attr.value.to_string())
        };
        let page = &mut self.page;
        if let Some(style) = attr("style") {
            page.loads.extend(css_loads(&style));
        }
        match name {
            "img" | "source" | "video" | "audio" | "track" | "embed" | "input" => {
                page.loads.extend(attr("src"));
                page.loads.extend(attr("poster"));
                page.loads
                    .extend(attr("srcset").iter().flat_map(|set| srcset(set)));
            }
            "script" => page.loads.extend(attr("src")),
            "link" => {
                let rel = attr("rel").unwrap_or_default().to_ascii_lowercase();
                if rel
                    .split_ascii_whitespace()
                    .any(|rel| matches!(rel, "stylesheet" | "icon" | "preload"))
                {
                    page.loads.extend(attr("href"));
                }
            }
            "image" | "use" | "feimage" => {
                page.loads
                    .extend(attr("href").or_else(|| attr("xlink:href")));
            }
            "a" | "area" => page.links.extend(attr("href")),
            "iframe" | "frame" | "object" => {
                page.blocked.insert("it has a frame or an object");
            }
            "form" if attr("action").is_some() => {
                page.blocked.insert("it sends a form");
            }
            "base" => {
                page.blocked.insert("it sets a base address");
            }
            "meta" => {
                let named = attr("name").unwrap_or_default();
                if named.eq_ignore_ascii_case("description") && page.description.is_none() {
                    page.description = attr("content").and_then(|text| line(&text));
                }
            }
            _ => {}
        }
    }

    fn raw_read(&mut self, name: &str, text: &str) {
        match name {
            "script" => self.page.blocked.extend(script_asks(text)),
            "style" => self.page.loads.extend(css_loads(text)),
            _ if self.page.title.is_none() => self.page.title = line(text),
            _ => {}
        }
    }

    fn open(&mut self, name: &str, tag: &Tag) {
        if let Some(depth) = heading_depth(name) {
            self.end_heading();
            if self.out.cell.is_none() {
                self.out.stand(2);
                self.heading = Some((depth, self.out.text.len()));
                self.out.prefix = Some(format!("{} ", "#".repeat(usize::from(depth))));
            }
            return;
        }
        match name {
            "p" => self.out.stand(self.apart()),
            "ul" | "ol" => {
                self.out.stand(1);
                self.lists += 1;
            }
            "li" => {
                self.out.stand(1);
                self.out.prefix = Some("- ".to_owned());
            }
            "pre" => self.out.fence(true),
            // Its numbers, as they are written in it.
            "floti-chart" => {
                self.out.stand(2);
                let title = tag.attrs.iter().find(|attr| &*attr.name.local == "title");
                if let Some(title) = title.and_then(|title| line(&title.value)) {
                    self.out.words(&title);
                }
                self.out.fence(true);
            }
            "tr" => self.out.row(),
            "td" | "th" => self.out.cell(),
            "img" => {
                let alt = tag.attrs.iter().find(|attr| &*attr.name.local == "alt");
                if let Some(alt) = alt.and_then(|alt| line(&alt.value)) {
                    self.out.words(&format!(" [image: {alt}] "));
                }
            }
            _ if BLOCKS.contains(&name) => self.out.stand(1),
            _ => {}
        }
    }

    fn close(&mut self, name: &str) {
        if heading_depth(name).is_some() {
            self.end_heading();
            return;
        }
        match name {
            "p" => self.out.stand(self.apart()),
            "ul" | "ol" => {
                self.out.prefix = None;
                self.lists = self.lists.saturating_sub(1);
                self.out.stand(self.apart());
            }
            "table" => {
                self.out.end_row();
                self.out.stand(2);
            }
            "li" => {
                // One that says nothing leaves no mark.
                self.out.prefix = None;
                self.out.stand(1);
            }
            "pre" | "floti-chart" => self.out.fence(false),
            "tr" => self.out.end_row(),
            _ if BLOCKS.contains(&name) => self.out.stand(1),
            _ => {}
        }
    }

    /// The line ends between two paragraphs here.
    fn apart(&self) -> usize {
        if self.lists == 0 { 2 } else { 1 }
    }

    fn end_heading(&mut self) {
        let Some((depth, from)) = self.heading.take() else {
            return;
        };
        self.out.prefix = None;
        let said = &self.out.text[from..];
        let start = from + (said.len() - said.trim_start().len());
        if let Some(title) = line(said.trim_start().trim_start_matches('#')) {
            self.headings.push((depth, title, start));
        }
        self.out.stand(2);
    }

    fn finish(mut self) -> Page {
        self.end_heading();
        self.out.end_row();
        self.out.fence(false);
        let mut text = self.out.text;
        text.truncate(text.trim_end().len());
        self.page.text = outlined(text, self.headings);
        self.page
    }
}

fn heading_depth(name: &str) -> Option<u8> {
    match name.as_bytes() {
        [b'h', depth @ b'1'..=b'6'] => Some(depth - b'0'),
        _ => None,
    }
}

/// Text put on lines as its elements stand on the page.
#[derive(Default)]
struct Writer {
    text: String,
    /// The line ends due before the next word.
    lines: usize,
    /// Whether a space is.
    space: bool,
    /// What the next word's line starts with.
    prefix: Option<String>,
    /// How many `pre` it is inside.
    fences: usize,
    /// In a table's row, how many cells it has had.
    cell: Option<usize>,
}

impl Writer {
    fn full(&self) -> bool {
        self.text.len() >= TEXT_MAX
    }

    /// The next word starts a line, `lines` ends after the last one.
    fn stand(&mut self, lines: usize) {
        if self.cell.is_some() {
            self.space = true;
        } else {
            self.lines = self.lines.max(lines);
        }
    }

    /// What is due before the next word.
    fn due(&mut self) {
        let lines = std::mem::take(&mut self.lines);
        let space = std::mem::take(&mut self.space);
        if !self.text.is_empty() {
            if lines > 0 {
                self.text.extend(std::iter::repeat_n('\n', lines));
            } else if space && !self.text.ends_with([' ', '\n']) {
                self.text.push(' ');
            }
        }
        if let Some(prefix) = self.prefix.take() {
            self.text.push_str(&prefix);
        }
    }

    fn words(&mut self, text: &str) {
        if self.full() {
            return;
        }
        if self.fences > 0 && self.cell.is_none() {
            // The line end after the tag that opened it is not the text's.
            let text = if self.lines > 0 {
                text.strip_prefix('\n').unwrap_or(text)
            } else {
                text
            };
            self.due();
            self.text.push_str(text);
            return;
        }
        for (at, word) in text.split_whitespace().enumerate() {
            if at > 0 || text.starts_with(char::is_whitespace) {
                self.space = true;
            }
            self.due();
            self.text.push_str(word);
        }
        if text.ends_with(char::is_whitespace) {
            self.space = true;
        }
    }

    fn fence(&mut self, opens: bool) {
        if self.cell.is_some() || (!opens && self.fences == 0) {
            return;
        }
        if opens {
            self.fences += 1;
        } else {
            self.fences -= 1;
        }
        if self.fences == usize::from(opens) {
            self.lines = self.lines.max(if opens { 2 } else { 1 });
            self.due();
            self.text.push_str("```");
            self.lines = if opens { 1 } else { 2 };
        }
    }

    fn row(&mut self) {
        self.end_row();
        self.stand(1);
        self.cell = Some(0);
    }

    fn cell(&mut self) {
        let Some(cells) = self.cell else {
            return;
        };
        self.cell = Some(cells + 1);
        if self.full() {
            return;
        }
        if cells == 0 {
            self.due();
            self.text.push_str("| ");
        } else {
            self.space = false;
            self.text.push_str(" | ");
        }
    }

    fn end_row(&mut self) {
        if self.cell.take().is_some_and(|cells| cells > 0) {
            self.space = false;
            self.text.push_str(" |");
        }
        self.stand(1);
    }
}

/// `text` on one line, or `None` when it says nothing.
pub fn line(text: &str) -> Option<String> {
    let line = text.split_whitespace().collect::<Vec<_>>().join(" ");
    (!line.is_empty()).then_some(line)
}

/// `text` with the sections its headings make: each heading's, one before
/// the first where the page says something there, and as many parts as keep
/// each within [`READ_MAX`].
fn outlined(text: String, headings: Vec<(u8, String, usize)>) -> PageText {
    let mut starts = headings;
    let lead = starts.first().is_none_or(|(_, _, start)| *start > 0) && !text.is_empty();
    if lead {
        starts.insert(0, (1, "Start".to_owned(), 0));
    }
    let mut sections = Vec::new();
    for (at, (depth, title, start)) in starts.iter().enumerate() {
        let end = starts.get(at + 1).map_or(text.len(), |next| next.2);
        let whole = if lead && at == 0 {
            // What comes before every heading has none of them under it.
            end
        } else {
            starts[at + 1..]
                .iter()
                .find(|next| next.0 <= *depth)
                .map_or(text.len(), |next| next.2)
        };
        let mut from = *start;
        let mut part = 1;
        loop {
            let to = cut(&text, from, end);
            sections.push(Section {
                depth: if part == 1 { *depth } else { depth + 1 },
                title: if part == 1 {
                    title.clone()
                } else {
                    format!("{title}, part {part}")
                },
                start: from,
                end: to,
                whole: if part == 1 { whole } else { to },
            });
            if to == end {
                break;
            }
            from = to;
            part += 1;
        }
    }
    PageText { text, sections }
}

/// Where a stretch of `text` from `from` is cut to be told: `end`, or within
/// [`READ_MAX`] after a paragraph, else a line, else a character.
pub fn cut(text: &str, from: usize, end: usize) -> usize {
    if end - from <= READ_MAX {
        return end;
    }
    let mut to = from + READ_MAX;
    while !text.is_char_boundary(to) {
        to -= 1;
    }
    let piece = &text[from..to];
    ["\n\n", "\n"]
        .iter()
        .find_map(|gap| {
            piece
                .rfind(gap)
                .filter(|at| *at > 0)
                .map(|at| at + gap.len())
        })
        .map_or(to, |at| from + at)
}

/// The addresses in an image's `srcset`.
fn srcset(set: &str) -> Vec<String> {
    // A `data:` address holds a comma of its own.
    if set.trim_start().starts_with("data:") {
        return Vec::new();
    }
    set.split(',')
        .filter_map(|one| one.split_whitespace().next())
        .map(str::to_owned)
        .collect()
}

/// Every address a style sheet loads: each `url()` and `@import`.
pub fn css_loads(css: &str) -> Vec<String> {
    let css = uncommented(css);
    let lower = css.to_ascii_lowercase();
    let mut found = Vec::new();
    let mut at = 0;
    while let Some(next) = lower[at..].find("url(") {
        let from = at + next + "url(".len();
        let rest = css[from..].trim_start();
        let start = css.len() - rest.len();
        let (address, end) = match rest.chars().next() {
            Some(quote @ ('"' | '\'')) => match rest[1..].find(quote) {
                Some(len) => (&rest[1..=len], start + len + 2),
                None => break,
            },
            _ => match rest.find(')') {
                Some(len) => (rest[..len].trim_end(), start + len + 1),
                None => break,
            },
        };
        found.push(address.to_owned());
        at = end;
    }
    let mut at = 0;
    while let Some(next) = lower[at..].find("@import") {
        at += next + "@import".len();
        let rest = css[at..].trim_start();
        // The other way to write one is a `url()`, found above.
        if let Some(quote @ ('"' | '\'')) = rest.chars().next()
            && let Some(len) = rest[1..].find(quote)
        {
            found.push(rest[1..=len].to_owned());
        }
    }
    found
}

fn uncommented(css: &str) -> String {
    let mut out = String::with_capacity(css.len());
    let mut rest = css;
    while let Some(start) = rest.find("/*") {
        out.push_str(&rest[..start]);
        rest = rest[start + 2..]
            .find("*/")
            .map_or("", |end| &rest[start + 2 + end + 2..]);
    }
    out.push_str(rest);
    out
}

/// What a script asks for that the page is not given.
pub fn script_asks(script: &str) -> Vec<&'static str> {
    let says = |words: &[&str]| words.iter().any(|word| script.contains(word));
    let mut asks = Vec::new();
    if says(&["fetch(", "XMLHttpRequest", "WebSocket(", "EventSource("]) {
        asks.push("a script makes a request");
    }
    if says(&[
        "localStorage",
        "sessionStorage",
        "indexedDB",
        "document.cookie",
    ]) {
        asks.push("a script keeps something in the browser");
    }
    asks
}

/// Where an address in a page leads.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Leads {
    /// To a file of the page's own, by its path from the page's folder.
    To(String),
    /// Past the page's folder, or to a name no file has.
    Out,
    /// Off this computer.
    Outside,
    /// Nowhere: a place in the page itself, or content the address holds.
    Nowhere,
}

/// Where `address`, as `from` (a path from the page's folder) writes it,
/// leads.
pub fn leads(from: &str, address: &str) -> Leads {
    let address = address.trim();
    let bare = address.split(['#', '?']).next().unwrap_or_default();
    if bare.is_empty() {
        return Leads::Nowhere;
    }
    if address.starts_with("//") {
        return Leads::Outside;
    }
    if let Some((scheme, _)) = bare.split_once(':')
        && scheme.starts_with(|ch: char| ch.is_ascii_alphabetic())
        && scheme
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '+' | '-' | '.'))
    {
        return match scheme.to_ascii_lowercase().as_str() {
            "data" | "blob" | "about" | "javascript" | "mailto" | "tel" => Leads::Nowhere,
            _ => Leads::Outside,
        };
    }
    let Some(path) = percent_decoded(bare) else {
        return Leads::Out;
    };
    // From the top of an origin: another folder in a shared link.
    if path.starts_with('/') || path.contains(['\\', ':', '\0']) {
        return Leads::Out;
    }
    let mut parts: Vec<&str> = from.split('/').collect();
    parts.pop();
    for part in path.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                if parts.pop().is_none() {
                    return Leads::Out;
                }
            }
            part => parts.push(part),
        }
    }
    if parts.is_empty() {
        return Leads::Nowhere;
    }
    Leads::To(parts.join("/"))
}

pub(super) fn percent_decoded(text: &str) -> Option<String> {
    let mut out = Vec::with_capacity(text.len());
    let mut bytes = text.bytes();
    while let Some(byte) = bytes.next() {
        if byte == b'%' {
            let hex = [bytes.next()?, bytes.next()?];
            let hex = std::str::from_utf8(&hex).ok()?;
            out.push(u8::from_str_radix(hex, 16).ok()?);
        } else {
            out.push(byte);
        }
    }
    String::from_utf8(out).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_page_reads_as_text_with_its_headings_lists_tables_and_code() {
        let page = read(
            "<!doctype html><html><head><title> Sync\n plan </title>\
             <meta name=description content='Which way to go'><style>p{color:red}</style></head>\
             <body><p>Before   all.</p><h1>One <em>way</em></h1><p>First<br>line</p>\
             <ul><li><p>a</p><li>b<li></ul>\
             <table><tr><th>Name<th>Size</tr><tr><td><p>x</p><td></tr></table>\
             <pre>let a;\n  b</pre><h2>Under</h2><svg><text>no</text></svg>\
             <script>if (a<b) '<h1>not one</h1>'</script><img alt='a chart' src=c.png> end</body>",
        );
        assert_eq!(page.title.as_deref(), Some("Sync plan"));
        assert_eq!(page.description.as_deref(), Some("Which way to go"));
        assert_eq!(
            page.text.text,
            "Before all.\n\n# One way\n\nFirst\nline\n\n- a\n- b\n\n\
             | Name | Size |\n| x |  |\n\n```\nlet a;\n  b\n```\n\n## Under\n\n[image: a chart] end"
        );
        let sections: Vec<(u8, &str, &str)> = page
            .text
            .sections
            .iter()
            .map(|section| {
                let whole = &page.text.text[section.start..section.whole];
                (section.depth, section.title.as_str(), whole)
            })
            .collect();
        assert_eq!(sections[0], (1, "Start", "Before all.\n\n"));
        assert_eq!((sections[1].0, sections[1].1), (1, "One way"));
        assert!(sections[1].2.starts_with("# One way") && sections[1].2.ends_with("end"));
        assert_eq!(
            sections[2],
            (2, "Under", "## Under\n\n[image: a chart] end")
        );
        assert_eq!(sections.len(), 3);
    }

    #[test]
    fn sections_cover_a_long_page_and_none_is_longer_than_an_answer() {
        let paragraph = format!("<p>{}</p>", "wörd ".repeat(300));
        for html in [
            paragraph.repeat(20),
            format!("<h1>Long</h1>{}<h2>Next</h2><p>x</p>", paragraph.repeat(20)),
            // Neither a paragraph nor a line to cut at.
            format!("<p>{}</p>", "ö".repeat(READ_MAX)),
        ] {
            let PageText { text, sections } = read(&html).text;
            assert!(text.len() > READ_MAX);
            let mut at = 0;
            for section in &sections {
                assert_eq!(section.start, at);
                assert!(section.end - section.start <= READ_MAX);
                assert!(text.get(section.start..section.end).is_some());
                at = section.end;
            }
            assert_eq!(at, text.len());
        }
    }

    #[test]
    fn a_page_that_never_closes_a_tag_is_read_to_its_end() {
        let page = read(&"<div><li><h1>x<p>".repeat(50_000));
        assert!(!page.text.sections.is_empty());
        let page = read("<title>a</title><script>x = '");
        assert_eq!(page.title.as_deref(), Some("a"));
    }

    #[test]
    fn a_page_names_what_it_loads_links_to_and_is_not_given() {
        let page = read(
            "<link rel='stylesheet' href='a.css'><link rel=canonical href='https://x.example'>\
             <base href='/x'><img src=i.png srcset='j.png 1x, k.png 2x'><script src='s.js'></script>\
             <style>/* url(no.png) */ @import 'b.css'; p { background: URL( \"c d.png\" ) }</style>\
             <i style='background:url(e.png)'></i><svg><image href=f.svg /></svg>\
             <a href='other.html'>o</a><iframe src='https://x.example'></iframe>\
             <form action=/go></form><script type=module>fetch('x'); localStorage.a = 1</script>",
        );
        assert_eq!(
            page.loads,
            [
                "a.css", "i.png", "j.png", "k.png", "s.js", "c d.png", "b.css", "e.png", "f.svg"
            ]
        );
        assert_eq!(page.links, ["other.html"]);
        assert_eq!(page.blocked.len(), 5, "{:?}", page.blocked);
    }

    #[test]
    fn an_address_leads_inside_the_pages_folder_or_is_told_from_one_that_does() {
        let to = |path: &str| Leads::To(path.to_owned());
        for (from, address, wanted) in [
            ("index.html", "a%20b.css?v=1#x", to("a b.css")),
            ("css/a.css", "../img/./x.png", to("img/x.png")),
            ("index.html", "../x.png", Leads::Out),
            ("index.html", "/x.png", Leads::Out),
            ("index.html", "a.html%3Astream", Leads::Out),
            ("index.html", "%zz", Leads::Out),
            ("index.html", "https://x.example/a.js", Leads::Outside),
            ("index.html", "//x.example/a.js", Leads::Outside),
            ("index.html", "file:///c:/x", Leads::Outside),
            ("index.html", "data:image/png;base64,AA", Leads::Nowhere),
            ("index.html", "#top", Leads::Nowhere),
        ] {
            assert_eq!(leads(from, address), wanted, "{address}");
        }
    }
}
