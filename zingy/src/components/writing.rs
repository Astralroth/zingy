use super::{
    LinkedText, LocalTime,
    text::{address, outside_link},
};
use crate::language::{decimal, say};
use maud::{Html, html};
use std::collections::HashMap;

/// Text that someone wrote, with a small part of Markdown: `**bold**`, `*italics*`, `` `code` ``,
/// blocks of code between lines of three backticks, `- ` and `1. ` lists, `> ` quotes and
/// `[links](https://...)`. Line breaks are kept, and web addresses alone become links too.
///
/// Anything else is shown as it was written, HTML included. Lists and quotes have only one
/// level, and links only go to `http`, `https` and `mailto`. A `\` before a mark shows it.
#[derive(Clone, Debug)]
pub struct FormattedText(String);

impl FormattedText {
    pub fn new(text: impl Into<String>) -> Self {
        Self(text.into())
    }

    pub(super) fn html(&self) -> Html {
        let lines: Vec<_> = self.0.lines().collect();
        html! { div.formatted { (draw(&blocks(&lines, false))) } }
    }
}

#[derive(Debug, PartialEq)]
enum Block {
    Paragraph(String),
    Code(String),
    Quote(Vec<Block>),
    /// With its first number, if they have one.
    List(Option<u32>, Vec<String>),
}

fn draw(blocks: &[Block]) -> Html {
    html! {
        @for block in blocks {
            @match block {
                Block::Paragraph(text) => { p { (inline(text)) } }
                Block::Code(text) => { pre { code { (text) } } }
                Block::Quote(blocks) => { blockquote { (draw(blocks)) } }
                Block::List(None, items) => { ul { @for item in items { li { (inline(item)) } } } }
                Block::List(Some(first), items) => {
                    ol start=[(*first != 1).then_some(first)] {
                        @for item in items { li { (inline(item)) } }
                    }
                }
            }
        }
    }
}

/// Inside a quote there are no more quotes, so this never goes deeper than that.
fn blocks(lines: &[&str], quoted: bool) -> Vec<Block> {
    let mut blocks = Vec::new();
    let mut i = 0;
    while i < lines.len() {
        let line = lines[i];
        if line.trim().is_empty() {
            i += 1;
        } else if let Some(length) = fence(line) {
            let code = &lines[i + 1..];
            // Without the one that closes it, it goes on to the end.
            let closes = |line: &&str| {
                let line = line.trim();
                line.len() >= length && line.bytes().all(|b| b == b'`')
            };
            let end = code.iter().position(closes).unwrap_or(code.len());
            blocks.push(Block::Code(code[..end].join("\n")));
            i += end + 2;
        } else if !quoted && quote(line).is_some() {
            let inside: Vec<_> = lines[i..].iter().map_while(|line| quote(line)).collect();
            i += inside.len();
            blocks.push(Block::Quote(self::blocks(&inside, true)));
        } else if let Some((first, _)) = item(line) {
            let (items, read) = list(&lines[i..], first.is_some());
            blocks.push(Block::List(first, items));
            i += read;
        } else {
            let start = i;
            i += 1;
            while i < lines.len() && !ends_paragraph(lines[i], quoted) {
                i += 1;
            }
            let text: Vec<_> = lines[start..i].iter().map(|line| line.trim()).collect();
            blocks.push(Block::Paragraph(text.join("\n")));
        }
    }
    blocks
}

fn ends_paragraph(line: &str, quoted: bool) -> bool {
    line.trim().is_empty()
        || fence(line).is_some()
        || (!quoted && quote(line).is_some())
        // Any other number may be part of the sentence.
        || item(line).is_some_and(|(number, _)| number.is_none_or(|n| n == 1))
}

/// How many backticks open a block of code in this line.
fn fence(line: &str) -> Option<usize> {
    let line = line.trim();
    let rest = line.trim_start_matches('`');
    let length = line.len() - rest.len();
    (length >= 3 && !rest.contains('`')).then_some(length)
}

fn quote(line: &str) -> Option<&str> {
    let rest = line.trim_start().strip_prefix('>')?;
    Some(rest.strip_prefix(' ').unwrap_or(rest))
}

/// The number of an item, if it has one, and its text.
fn item(line: &str) -> Option<(Option<u32>, &str)> {
    let line = line.trim();
    let digits = line.bytes().take_while(u8::is_ascii_digit).count();
    let (number, rest) = match digits {
        0 => (None, line.strip_prefix(['-', '*', '+'])?),
        // With more, it is rather a year.
        1..=3 => (
            Some(line[..digits].parse().ok()?),
            line[digits..].strip_prefix(['.', ')'])?,
        ),
        _ => return None,
    };
    let text = rest.trim_start();
    (text.len() < rest.len() && !text.is_empty()).then_some((number, text))
}

/// The items of the list that starts here, and how many lines it takes.
fn list(lines: &[&str], numbered: bool) -> (Vec<String>, usize) {
    let mut items: Vec<String> = Vec::new();
    let mut read = 0;
    loop {
        let rest = &lines[read..];
        let Some(blank) = rest.iter().position(|line| !line.trim().is_empty()) else {
            break;
        };
        let line = rest[blank];
        match (item(line), items.last_mut()) {
            (Some((number, text)), _) if number.is_some() == numbered => {
                items.push(text.into());
                read += blank + 1;
            }
            // More of the last one, if it is indented.
            (None, Some(last))
                if blank == 0 && line.starts_with(char::is_whitespace) && fence(line).is_none() =>
            {
                last.push('\n');
                last.push_str(line.trim());
                read += 1;
            }
            _ => break,
        }
    }
    (items, read)
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Kind {
    Text,
    Code,
    Address,
    Break,
    /// A mark that did its work, and isn't shown.
    Used,
}

/// A piece of a paragraph. Each one says all it is, instead of being inside of others: that way
/// it doesn't matter how the marks are nested, or if they cross.
#[derive(Debug)]
struct Piece<'a> {
    kind: Kind,
    text: &'a str,
    bold: bool,
    italic: bool,
    /// Which one of the links it is in.
    link: Option<usize>,
}

/// Where something was opened, and how much had been written by then.
type Opened = Option<(usize, usize)>;

/// Goes through a paragraph only once. Marks that are never closed stay as text.
#[derive(Default)]
struct Reader<'a> {
    pieces: Vec<Piece<'a>>,
    links: Vec<&'a str>,
    /// How many pieces have something to read: nothing is closed without any inside.
    written: usize,
    /// The last one of `*`, `_`, `**` and `__`.
    marks: [Opened; 4],
    /// The last `[`.
    label: Opened,
}

impl<'a> Reader<'a> {
    fn push(&mut self, kind: Kind, text: &'a str) {
        self.pieces.push(Piece {
            kind,
            text,
            bold: false,
            italic: false,
            link: None,
        });
    }

    fn write(&mut self, kind: Kind, text: &'a str) {
        if !text.is_empty() {
            self.written += usize::from(!text.trim().is_empty());
            self.push(kind, text);
        }
    }

    /// One of `*`, `_`, `**` or `__`.
    fn mark(&mut self, mark: &'a str, opens: bool, closes: bool) {
        let bold = mark.len() == 2;
        let slot = usize::from(bold) * 2 + usize::from(mark.starts_with('_'));
        match self.marks[slot] {
            Some((at, written)) if closes && self.written > written => {
                self.pieces[at].kind = Kind::Used;
                for piece in &mut self.pieces[at + 1..] {
                    piece.bold |= bold;
                    piece.italic |= !bold;
                }
                self.marks[slot] = None;
            }
            _ => {
                if opens {
                    self.marks[slot] = Some((self.pieces.len(), self.written));
                }
                self.push(Kind::Text, mark);
            }
        }
    }

    /// Closes the last `[` with what follows its `]`, and returns the address.
    fn close_label(&mut self, rest: &'a str) -> Option<&'a str> {
        let (at, written) = self.label.take()?;
        if self.written == written {
            return None;
        }
        let url = destination(rest)?;
        self.pieces[at].kind = Kind::Used;
        for piece in &mut self.pieces[at + 1..] {
            piece.link = Some(self.links.len());
        }
        self.links.push(url);
        Some(url)
    }
}

fn read(text: &str) -> Reader<'_> {
    let code = code_ends(text);
    let mut reader = Reader::default();
    // Where the text that hasn't been written yet starts, and where it is reading.
    let (mut start, mut at) = (0, 0);
    while let Some(c) = text[at..].chars().next() {
        let rest = &text[at..];
        match c {
            '\\' if rest[1..].starts_with(['*', '_', '`', '[', ']']) => {
                reader.write(Kind::Text, &text[start..at]);
                start = at + 1;
                at += 2;
            }
            '\n' => {
                reader.write(Kind::Text, &text[start..at]);
                reader.push(Kind::Break, "");
                at += 1;
                start = at;
            }
            '`' => {
                let length = run(rest);
                let Some(end) = code.get(&at) else {
                    at += length;
                    continue;
                };
                reader.write(Kind::Text, &text[start..at]);
                reader.write(Kind::Code, without_padding(&text[at + length..*end]));
                at = end + length;
                start = at;
            }
            '*' | '_' => {
                let length = run(rest);
                let (opens, closes) = sides(text, at, length);
                if length <= 3 && (opens || closes) {
                    reader.write(Kind::Text, &text[start..at]);
                    // Three are two and one.
                    let (two, one) = rest[..length].split_at(length / 2 * 2);
                    for mark in [two, one] {
                        if !mark.is_empty() {
                            reader.mark(mark, opens, closes);
                        }
                    }
                    start = at + length;
                }
                at += length;
            }
            '[' => {
                reader.write(Kind::Text, &text[start..at]);
                reader.label = Some((reader.pieces.len(), reader.written));
                reader.push(Kind::Text, "[");
                at += 1;
                start = at;
            }
            ']' => {
                reader.write(Kind::Text, &text[start..at]);
                start = at;
                at += 1;
                if let Some(url) = reader.close_label(&text[at..]) {
                    at += url.len() + "()".len();
                    start = at;
                }
            }
            // Whole, because the marks in an address are part of it.
            'h' if let Some(url) = address(text, at, reader.label.is_some()) => {
                reader.write(Kind::Text, &text[start..at]);
                reader.write(Kind::Address, url);
                at += url.len();
                start = at;
            }
            _ => at += c.len_utf8(),
        }
    }
    reader.write(Kind::Text, &text[start..]);
    reader
}

/// How many times the first character is repeated. It has to be of one byte.
fn run(text: &str) -> usize {
    let bytes = text.as_bytes();
    bytes.iter().take_while(|b| **b == bytes[0]).count()
}

/// For each group of backticks, where the next one with as many starts.
fn code_ends(text: &str) -> HashMap<usize, usize> {
    let mut groups = Vec::new();
    let mut from = 0;
    while let Some(found) = text[from..].find('`') {
        let at = from + found;
        let length = run(&text[at..]);
        groups.push((at, length));
        from = at + length;
    }
    let mut next = HashMap::new();
    let mut ends = HashMap::new();
    for (at, length) in groups.into_iter().rev() {
        if let Some(end) = next.insert(length, at) {
            ends.insert(at, end);
        }
    }
    ends
}

/// Without the spaces that let code start or end with a backtick.
fn without_padding(code: &str) -> &str {
    let inside = code.strip_prefix(' ').and_then(|c| c.strip_suffix(' '));
    inside.filter(|c| !c.trim().is_empty()).unwrap_or(code)
}

/// Whether a mark can open and close, by what is at its sides, with the rules of Markdown:
/// neither in "2 * 3", and `_` never inside of a word, such as "snake_case".
fn sides(text: &str, at: usize, length: usize) -> (bool, bool) {
    let is_space = |c: Option<char>| c.is_none_or(char::is_whitespace);
    let is_symbol = |c: Option<char>| c.is_some_and(|c| !c.is_alphanumeric() && !c.is_whitespace());
    let before = text[..at].chars().next_back();
    let after = text[at + length..].chars().next();
    let left = !is_space(after) && (!is_symbol(after) || is_space(before) || is_symbol(before));
    let right = !is_space(before) && (!is_symbol(before) || is_space(after) || is_symbol(after));
    if text[at..].starts_with('_') {
        (
            left && (!right || is_symbol(before)),
            right && (!left || is_symbol(after)),
        )
    } else {
        (left, right)
    }
}

/// The address of a link, from its parenthesis.
fn destination(rest: &str) -> Option<&str> {
    let rest = rest.strip_prefix('(')?;
    let mut depth = 0;
    for (i, c) in rest.char_indices() {
        match c {
            '(' => depth += 1,
            ')' if depth == 0 => return Some(&rest[..i]).filter(|url| is_safe(url)),
            ')' => depth -= 1,
            // Stopping at `[` too, no part of the text is looked at twice.
            '[' | '<' | '>' => return None,
            _ if c.is_whitespace() || c.is_control() => return None,
            _ => {}
        }
    }
    None
}

/// Others, such as `javascript:`, could run code.
fn is_safe(url: &str) -> bool {
    ["https://", "http://", "mailto:"].iter().any(|scheme| {
        url.split_at_checked(scheme.len())
            .is_some_and(|(start, rest)| {
                start.eq_ignore_ascii_case(scheme) && rest.starts_with(char::is_alphanumeric)
            })
    })
}

fn inline(text: &str) -> Html {
    let Reader {
        mut pieces, links, ..
    } = read(text);
    pieces.retain(|piece| piece.kind != Kind::Used);
    html! {
        @for part in pieces.chunk_by(|a, b| a.link == b.link) {
            @if let Some(link) = part[0].link { (outside_link(links[link], styled(part))) }
            @else { (styled(part)) }
        }
    }
}

fn styled(pieces: &[Piece]) -> Html {
    let italics = |part: &[Piece]| {
        html! {
            @for part in part.chunk_by(|a, b| a.italic == b.italic) {
                @if part[0].italic { em { (plain(part)) } } @else { (plain(part)) }
            }
        }
    };
    html! {
        @for part in pieces.chunk_by(|a, b| a.bold == b.bold) {
            @if part[0].bold { strong { (italics(part)) } } @else { (italics(part)) }
        }
    }
}

fn plain(pieces: &[Piece]) -> Html {
    html! {
        @for piece in pieces {
            @match piece.kind {
                Kind::Code => { code { (piece.text) } }
                Kind::Break => { br; }
                // A link can't be inside of another one.
                Kind::Address if piece.link.is_none() => { (LinkedText::new(piece.text).html()) }
                _ => { (piece.text) }
            }
        }
    }
}

/// A file of a [`FileList`].
#[derive(Clone, Debug)]
pub struct FileItem {
    name: String,
    url: String,
    bytes: u64,
    author: Option<String>,
    utc: Option<String>,
    actions: Option<Html>,
}

impl FileItem {
    /// What `url` answers says whether it is downloaded, with `Content-Disposition: attachment`.
    /// Always do so with files that people upload.
    pub fn new(name: impl Into<String>, url: impl Into<String>, bytes: u64) -> Self {
        Self {
            name: name.into(),
            url: url.into(),
            bytes,
            author: None,
            utc: None,
            actions: None,
        }
    }
    /// Who added it.
    pub fn author(mut self, name: impl Into<String>) -> Self {
        self.author = Some(name.into());
        self
    }
    /// When it was added, in UTC, such as `2026-12-22T15:04:05Z`.
    pub fn added(mut self, utc: impl Into<String>) -> Self {
        self.utc = Some(utc.into());
        self
    }
    /// What can be done with it, such as a button to delete it.
    pub fn actions(mut self, content: Html) -> Self {
        self.actions = Some(content);
        self
    }
}

/// Files to download, each one with a drawing of its type, which comes from its name.
#[derive(Clone, Debug, Default)]
pub struct FileList(Vec<FileItem>);

impl FileList {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn file(mut self, file: FileItem) -> Self {
        self.0.push(file);
        self
    }

    pub(super) fn html(&self) -> Html {
        html! {
            @if !self.0.is_empty() {
                ul.file-list {
                    @for file in &self.0 {
                        li {
                            svg viewBox="0 0 24 24" width="28" height="28" aria-hidden="true" {
                                path d=(drawing(&file.name)) {}
                            }
                            div {
                                a href=(file.url) { (file.name) }
                                div.muted {
                                    (size(file.bytes))
                                    @if let Some(author) = &file.author { " · " (author) }
                                    @if let Some(utc) = &file.utc { " · " (LocalTime::new(utc).relative().html()) }
                                }
                            }
                            @if let Some(actions) = &file.actions { div.row { (actions) } }
                        }
                    }
                }
            }
        }
    }
}

/// Only a hint for the eyes: the name can say anything.
fn drawing(name: &str) -> &'static str {
    let extension = name.rsplit_once('.').map(|(_, end)| end.to_lowercase());
    match extension.as_deref().unwrap_or_default() {
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "svg" | "bmp" | "tif" | "tiff" | "heic"
        | "avif" => "M3 4.5h18v15H3zM3 16.5l5-5 4.5 4.5 3-3 5.5 5M16 8.5h.01",
        "pdf" | "doc" | "docx" | "odt" | "rtf" | "txt" | "md" | "ppt" | "pptx" | "odp" => {
            "M5 2.5h9.5L19 7v14.5H5zM14.5 2.5V7H19M8 11.5h8M8 14.5h8M8 17.5h5"
        }
        "xls" | "xlsx" | "xlsm" | "ods" | "csv" | "tsv" => {
            "M5 2.5h9.5L19 7v14.5H5zM14.5 2.5V7H19M8 11h8v7.5H8zM8 14.75h8M12 11v7.5"
        }
        "zip" | "rar" | "7z" | "gz" | "tgz" | "tar" | "bz2" | "xz" | "zst" => {
            "M5 2.5h9.5L19 7v14.5H5zM14.5 2.5V7H19M9 5h2M11 7.5h2M9 10h2M11 12.5h2M9.5 15.5h3v3h-3z"
        }
        _ => "M5 2.5h9.5L19 7v14.5H5zM14.5 2.5V7H19",
    }
}

/// Such as "1.2 MB".
fn size(bytes: u64) -> String {
    if bytes < 1024 {
        return format!("{bytes} B");
    }
    let mut size = bytes as f64 / 1024.0;
    let mut units = ["KB", "MB", "GB"].into_iter();
    // What would be rounded to 1024 is already one of the next.
    while size >= 1023.5 {
        size /= 1024.0;
        units.next();
        if units.len() == 0 {
            return decimal(format!("{size:.1} TB"));
        }
    }
    match units.next() {
        Some("KB") => format!("{size:.0} KB"),
        unit => decimal(format!("{size:.1} {}", unit.unwrap_or("TB"))),
    }
}

/// Long content, of which only the first lines are seen until someone asks for the rest. If it
/// fits, there is no button. All of it is always there for screen readers, to search in the page
/// and to print, and without JavaScript nothing is cut.
#[derive(Clone, Debug)]
pub struct ReadMore {
    content: Html,
    lines: u32,
    texts: [String; 2],
}

impl ReadMore {
    pub fn new(content: Html) -> Self {
        Self {
            content,
            lines: 5,
            texts: [
                say("Read more", "Leer más").into(),
                say("Show less", "Leer menos").into(),
            ],
        }
    }
    /// How much is seen, counted in lines of normal text. 5 if it isn't said.
    pub fn lines(mut self, lines: u32) -> Self {
        self.lines = lines.max(1);
        self
    }
    /// The button, before and after pressing it.
    pub fn texts(mut self, more: impl Into<String>, less: impl Into<String>) -> Self {
        self.texts = [more.into(), less.into()];
        self
    }

    pub(super) fn html(&self) -> Html {
        let [more, less] = &self.texts;
        html! {
            div.read-more data-lines=(self.lines) {
                div { div { (self.content) } }
                button."button neutral" type="button" data-other=(less) hidden { (more) }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn formatted(text: &str) -> String {
        let html = FormattedText::new(text).html().into_string();
        let inside = html.strip_prefix("<div class=\"formatted\">").unwrap();
        inside.strip_suffix("</div>").unwrap().into()
    }

    fn check(cases: &[(&str, &str)]) {
        for (text, expected) in cases {
            assert_eq!(formatted(text), *expected, "{text}");
        }
    }

    /// The same, without the paragraph around.
    fn check_inline(cases: &[(&str, &str)]) {
        for (text, expected) in cases {
            assert_eq!(inline(text).into_string(), *expected, "{text}");
        }
    }

    #[test]
    fn separates_blocks() {
        check(&[
            ("", ""),
            (" \n\n", ""),
            ("a\r\nb\n\n\n c ", "<p>a<br>b</p><p>c</p>"),
            // Nothing is a heading, a line or a table.
            ("# a\n---", "<p># a<br>---</p>"),
            (
                "```rust\n <b>\n\n**a**\n```\nb",
                "<pre><code> &lt;b&gt;\n\n**a**</code></pre><p>b</p>",
            ),
            ("````\n```\n````", "<pre><code>```</code></pre>"),
            (
                "a\n```\nnever closed",
                "<p>a</p><pre><code>never closed</code></pre>",
            ),
            ("```", "<pre><code></code></pre>"),
            ("```a```", "<p><code>a</code></p>"),
            (
                "> a\n>b\n>\n> - c\nd",
                "<blockquote><p>a<br>b</p><ul><li>c</li></ul></blockquote><p>d</p>",
            ),
            (">> a", "<blockquote><p>&gt; a</p></blockquote>"),
            (">", "<blockquote></blockquote>"),
        ]);
    }

    #[test]
    fn makes_lists() {
        check(&[
            (
                "Buy:\n- a\n* b\n\n+ *c*\nAnd that's it",
                "<p>Buy:</p><ul><li>a</li><li>b</li><li><em>c</em></li></ul><p>And that's it</p>",
            ),
            (
                "- a\n  more\n  - b",
                "<ul><li>a<br>more</li><li>b</li></ul>",
            ),
            (
                "1. a\n2) b\n- c",
                "<ol><li>a</li><li>b</li></ol><ul><li>c</li></ul>",
            ),
            ("3. a", "<ol start=\"3\"><li>a</li></ol>"),
            ("in the year\n12. a", "<p>in the year<br>12. a</p>"),
            ("2024. a", "<p>2024. a</p>"),
            ("-a\n-\n- \n1.a\n1.", "<p>-a<br>-<br>-<br>1.a<br>1.</p>"),
            ("- a\n\n\n", "<ul><li>a</li></ul>"),
            (
                "- a\n  ```\n  b\n  ```",
                "<ul><li>a</li></ul><pre><code>  b</code></pre>",
            ),
        ]);
    }

    #[test]
    fn marks_text() {
        check_inline(&[
            (
                "**a** and *b*, __c__ _d_",
                "<strong>a</strong> and <em>b</em>, <strong>c</strong> <em>d</em>",
            ),
            ("***a***", "<strong><em>a</em></strong>"),
            ("**a *b***", "<strong>a <em>b</em></strong>"),
            (
                "*a **b** c*",
                "<em>a </em><strong><em>b</em></strong><em> c</em>",
            ),
            // They cross.
            ("**a *b** c*", "<strong>a <em>b</em></strong><em> c</em>"),
            ("**a\nb**", "<strong>a<br>b</strong>"),
            ("*a *b*", "*a <em>b</em>"),
            // Unclosed, empty or not marks.
            ("**a", "**a"),
            ("a**", "a**"),
            ("**a*", "**a*"),
            ("** a **", "** a **"),
            ("2 * 3 * 4 snake_case_name", "2 * 3 * 4 snake_case_name"),
            ("**** ____ ****a****", "**** ____ ****a****"),
            ("**__**__", "**__**__"),
            (r"\*a\* C:\dir \", r"*a* C:\dir \"),
        ]);
    }

    #[test]
    fn keeps_code_as_it_is() {
        check_inline(&[
            (
                "`**a** <b> https://a.cl`",
                "<code>**a** &lt;b&gt; https://a.cl</code>",
            ),
            ("`` a`b `` `` ` ``", "<code>a`b</code> <code>`</code>"),
            ("`a ``b", "`a ``b"),
            (r"\`a`", "`a`"),
            ("**`a`**", "<strong><code>a</code></strong>"),
        ]);
    }

    #[test]
    fn links_only_to_safe_places() {
        let link = |url: &str, text: &str| {
            format!(
                "<a href=\"{url}\" target=\"_blank\" rel=\"noopener noreferrer nofollow\">{text}</a>"
            )
        };
        let a = "https://a.cl";
        for (text, expected) in [
            (
                "[**b** c](https://a.cl)!",
                link(a, "<strong>b</strong> c") + "!",
            ),
            (
                "**[b](https://a.cl) c**",
                link(a, "<strong>b</strong>") + "<strong> c</strong>",
            ),
            ("[b](https://a.cl/x_(y))", link("https://a.cl/x_(y)", "b")),
            ("[b](HTTP://a.cl)", link("HTTP://a.cl", "b")),
            ("[b](mailto:b@a.cl)", link("mailto:b@a.cl", "b")),
            // The text can be another address, without a link inside of the link.
            ("[https://a.cl](https://b.cl)", link("https://b.cl", a)),
            // Alone, with marks around or in them.
            (
                "**https://a.cl**.",
                format!("<strong>{}</strong>.", link(a, a)),
            ),
            (
                "https://a.cl/*b*/_c_/d",
                link("https://a.cl/*b*/_c_/d", "https://a.cl/*b*/_c_/d"),
            ),
            ("[](https://a.cl)", format!("[]({})", link(a, a))),
            ("[b] (https://a.cl)", format!("[b] ({})", link(a, a))),
            ("[a [b](https://a.cl)", format!("[a {}", link(a, "b"))),
        ] {
            assert_eq!(inline(text).into_string(), expected, "{text}");
        }
        for text in [
            "[a](javascript:alert(1))",
            "[a]( javascript:alert(1))",
            "[a](java\tscript:x)",
            "[a](data:text/html,x)",
            "[a](//a.cl)",
            "[a](/b)",
            "[a](mailto:)",
            "[a](https://)",
            "[a](ñññññññ)",
            "[a](",
            "[a]",
            "](",
        ] {
            assert_eq!(inline(text).into_string(), text);
        }
        let html = formatted("[a](https://a.cl/\"onclick=\"x) <img src=x onerror=y>");
        assert!(
            html.contains("href=\"https://a.cl/&quot;onclick=&quot;x\""),
            "{html}"
        );
        assert!(html.contains("&lt;img src=x onerror=y&gt;"), "{html}");
    }

    /// Each one would take minutes if the time grew with the square of the length.
    #[test]
    fn long_texts_take_little() {
        let start = std::time::Instant::now();
        for part in [
            "*",
            "_",
            "`",
            "[",
            "]",
            ">",
            "\\",
            "(",
            "- ",
            "1. ",
            "*a",
            "**a ",
            "*a**",
            "_a ",
            "a*",
            "`a``",
            "[a](",
            "[a",
            "[a](https://a",
            "](https://a",
            "[http://a](",
            "[http://a<",
            "http://.",
            "http://a ",
            "http",
            "https://a.cl)",
            "[*a*",
            "***a",
            "***a***",
            "\n",
            "\n\n- ",
            "- a\n\n",
            "> ",
            "> \n",
            ">```\n",
            "```\n",
            "1. a\n- b\n\n",
            "- a\n b\n",
            " ",
            "ñ*",
        ] {
            formatted(&part.repeat(300_000 / part.len()));
        }
        for text in [
            // Something short and then a lot of the same.
            format!("https://a{}", ")".repeat(300_000)),
            format!(
                "[{}](https://a/{})",
                "*a*b".repeat(50_000),
                "c".repeat(200_000)
            ),
            (1..700).map(|n| "`".repeat(n) + "a").collect(),
        ] {
            formatted(&text);
        }
        assert!(start.elapsed().as_secs() < 60, "{:?}", start.elapsed());
    }

    #[test]
    fn survives_anything() {
        let parts = [
            "*",
            "**",
            "***",
            "_",
            "__",
            "`",
            "``",
            "```",
            "[",
            "]",
            "(",
            ")",
            "](https://a.cl)",
            "](javascript:x)",
            "https://a.cl",
            "mailto:",
            "\\",
            "\n",
            "\n\n",
            "\n> ",
            "\n- ",
            "\n1. ",
            "\n```\n",
            "\r",
            "\t",
            " ",
            "  ",
            "ñ",
            "ñ",
            "ñ ",
            "字",
            "🙂",
            "\u{301}",
            "\u{a0}",
            "<b>",
            "&",
            "\"",
            "'",
            ".",
            "!",
            "\0",
        ];
        let tags = [
            "p",
            "br",
            "pre",
            "code",
            "blockquote",
            "ul",
            "ol",
            "li",
            "strong",
            "em",
            "a",
            "div",
        ];
        let mut random = 7_u64;
        for _ in 0..20_000 {
            let mut text = String::new();
            for _ in 0..random % 25 {
                // xorshift
                random ^= random << 13;
                random ^= random >> 7;
                random ^= random << 17;
                text.push_str(parts[(random >> 20) as usize % parts.len()]);
            }
            random = random.wrapping_add(0x9e37_79b9_7f4a_7c15);
            let html = formatted(&text);
            // Only our tags, each one closed where it should.
            let mut open = Vec::new();
            for tag in html.split('<').skip(1) {
                let (tag, _) = tag.split_once('>').unwrap();
                let name = tag.trim_start_matches('/').split(' ').next().unwrap();
                assert!(tags.contains(&name), "{text:?}: {html}");
                if tag.starts_with('/') {
                    assert_eq!(open.pop(), Some(name), "{text:?}: {html}");
                } else if name != "br" {
                    assert!(name != "a" || !open.contains(&"a"), "{text:?}: {html}");
                    open.push(name);
                }
            }
            assert!(open.is_empty(), "{text:?}: {html}");
            for href in html.split("href=\"").skip(1) {
                assert!(
                    ["https://a.cl", "mailto:"]
                        .iter()
                        .any(|s| href.starts_with(s)),
                    "{text:?}: {html}"
                );
            }
            // Nothing written is lost.
            let count = |text: &str| text.matches('ñ').count();
            assert!(
                count(&inline(&text).into_string()) >= count(&text),
                "{text:?}"
            );
        }
    }

    #[test]
    fn writes_sizes_for_people() {
        for (bytes, text) in [
            (0, "0 B"),
            (1023, "1023 B"),
            (1024, "1 KB"),
            (348_160, "340 KB"),
            (1_048_575, "1.0 MB"),
            (1_258_291, "1.2 MB"),
            (10 << 20, "10.0 MB"),
            (3 << 30, "3.0 GB"),
            (5 << 40, "5.0 TB"),
            (u64::MAX, "16777216.0 TB"),
        ] {
            assert_eq!(size(bytes), text);
        }
    }

    #[test]
    fn lists_files() {
        assert_eq!(FileList::new().html().into_string(), "");
        let html = FileList::new()
            .file(FileItem::new("<b>.PDF", "/a?b=1&c=2", 2048))
            .file(
                FileItem::new("b.zip", "/b", 0)
                    .author("Ana <i>")
                    .added("2026-12-22T15:04:05Z")
                    .actions(html! { b { "Delete" } }),
            )
            .html()
            .into_string();
        assert!(
            html.contains("<a href=\"/a?b=1&amp;c=2\">&lt;b&gt;.PDF</a>"),
            "{html}"
        );
        assert!(
            html.contains("<div class=\"muted\">2 KB</div></div></li>"),
            "{html}"
        );
        assert!(html.contains("0 B · Ana &lt;i&gt; · <time"), "{html}");
        assert!(
            html.contains("<div class=\"row\"><b>Delete</b></div>"),
            "{html}"
        );
        // One drawing for each type, whatever the case.
        let kinds = ["a.JPG", "a.pdf", "a.csv", "a.tar.gz", "a"].map(drawing);
        for (i, kind) in kinds.iter().enumerate() {
            assert!(!kinds[..i].contains(kind));
        }
        assert_eq!(drawing("a.pdf"), drawing("B.PDF"));
        assert_eq!(drawing(""), drawing("zip"));
    }

    #[test]
    fn sends_all_the_content() {
        let html = ReadMore::new(html! { p { "a" } })
            .lines(0)
            .texts("More", "\"Less\"")
            .html()
            .into_string();
        assert_eq!(
            html,
            "<div class=\"read-more\" data-lines=\"1\"><div><div><p>a</p></div></div>\
             <button class=\"button neutral\" type=\"button\" data-other=\"&quot;Less&quot;\" hidden>More</button></div>"
        );
    }
}
