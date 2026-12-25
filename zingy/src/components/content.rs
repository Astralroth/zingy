use super::{Avatar, LinkedText, LocalTime, PictureLink};
use crate::language::say;
use maud::{Html, html};
use std::ops::RangeInclusive;

/// Grid of small pictures. Each one opens large over the page, and from there the others are
/// reached with buttons or the arrow keys.
#[derive(Clone, Debug)]
pub struct Gallery {
    pictures: Vec<[String; 3]>,
    texts: [String; 3],
    close: String,
}

impl Default for Gallery {
    fn default() -> Self {
        Self::new()
    }
}

impl Gallery {
    pub fn new() -> Self {
        Self {
            pictures: Vec::new(),
            texts: [
                say("Previous", "Anterior").into(),
                say("Next", "Siguiente").into(),
                say("{number} of {total}", "{number} de {total}").into(),
            ],
            close: say("Close", "Cerrar").into(),
        }
    }
    /// `description` is its name, also for whoever can't see it. `small` is the address of a
    /// small copy, for the grid: with the same one, the grid downloads the large ones.
    pub fn picture(
        mut self,
        url: impl Into<String>,
        description: impl Into<String>,
        small: impl Into<String>,
    ) -> Self {
        self.pictures
            .push([url.into(), description.into(), small.into()]);
        self
    }
    /// The buttons, and where someone is, such as "{number} of {total}".
    pub fn texts(
        mut self,
        previous: impl Into<String>,
        next: impl Into<String>,
        position: impl Into<String>,
    ) -> Self {
        self.texts = [previous.into(), next.into(), position.into()];
        self
    }
    /// The button that closes the large one, for screen readers.
    pub fn close_label(mut self, text: impl Into<String>) -> Self {
        self.close = text.into();
        self
    }

    pub(super) fn html(&self) -> Html {
        let [previous, next, position] = &self.texts;
        let link = |[url, description, small]: &[String; 3]| {
            let content = html! { img src=(small) alt=(description) loading="lazy"; };
            PictureLink::new(url, description, content)
                .close_label(&self.close)
                .html()
        };
        html! {
            @if !self.pictures.is_empty() {
                ul.gallery data-previous=(previous) data-next=(next) data-position=(position) {
                    @for picture in &self.pictures { li { (link(picture)) } }
                }
            }
        }
    }
}

/// Code, or any text where each space counts, with its lines numbered and a button to copy
/// it. The numbers are never copied.
#[derive(Clone, Debug)]
pub struct CodeBlock {
    text: String,
    title: Option<String>,
    highlighted: Vec<RangeInclusive<usize>>,
    texts: [String; 4],
}

impl CodeBlock {
    pub fn new(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            title: None,
            highlighted: Vec::new(),
            texts: [
                say("Copy", "Copiar").into(),
                say("Copied.", "Copiado.").into(),
                say("Code", "Código").into(),
                say("Highlighted lines:", "Líneas destacadas:").into(),
            ],
        }
    }
    /// Such as the name of the file.
    pub fn title(mut self, title: impl Into<String>) -> Self {
        self.title = Some(title.into());
        self
    }
    /// Marks these lines, counting from 1. It can be called several times.
    pub fn highlight(mut self, lines: RangeInclusive<usize>) -> Self {
        self.highlighted.push(lines);
        self
    }
    /// The button, the message once copied and, for screen readers, the name of a block
    /// without a title and what comes before the numbers of the highlighted lines.
    pub fn texts(
        mut self,
        button: impl Into<String>,
        copied: impl Into<String>,
        code: impl Into<String>,
        highlighted: impl Into<String>,
    ) -> Self {
        self.texts = [
            button.into(),
            copied.into(),
            code.into(),
            highlighted.into(),
        ];
        self
    }

    /// The highlighted lines that exist, such as "2-4, 7".
    fn marked(&self, count: usize) -> String {
        let range = |lines: &RangeInclusive<usize>| {
            let (first, last) = (*lines.start().max(&1), *lines.end().min(&count));
            (first <= last).then(|| match first == last {
                true => first.to_string(),
                false => format!("{first}-{last}"),
            })
        };
        let ranges: Vec<_> = self.highlighted.iter().filter_map(range).collect();
        ranges.join(", ")
    }

    pub(super) fn html(&self) -> Html {
        let [button, copied, code, highlighted] = &self.texts;
        let lines: Vec<_> = self.text.lines().collect();
        let marked = self.marked(lines.len());
        let name = self.title.as_ref().unwrap_or(code);
        html! {
            // The button copies the `code` beside it, like the one of CopyText.
            figure.code-block {
                @if let Some(title) = &self.title { figcaption { (title) } }
                button.button.neutral type="button" data-copied=(copied) { (button) }
                @if !marked.is_empty() { p.unseen { (highlighted) " " (marked) } }
                // With the focus, the arrow keys move it sideways.
                pre tabindex="0" role="region" aria-label=(name) {
                    code {
                        @for (i, line) in lines.iter().enumerate() {
                            @if i > 0 { "\n" }
                            @if self.highlighted.iter().any(|lines| lines.contains(&(i + 1))) {
                                mark.line { (line) }
                            } @else {
                                span.line { (line) }
                            }
                        }
                    }
                }
            }
        }
    }
}

/// Something that someone says in a [`Conversation`].
#[derive(Clone, Debug)]
pub struct Message {
    author: String,
    utc: String,
    text: String,
    mine: bool,
    extra: Option<Html>,
}

impl Message {
    /// `utc` is as in [`LocalTime`], and web addresses in the text become links.
    pub fn new(author: impl Into<String>, utc: impl Into<String>, text: impl Into<String>) -> Self {
        Self {
            author: author.into(),
            utc: utc.into(),
            text: text.into(),
            mine: false,
            extra: None,
        }
    }
    /// Whether whoever is looking wrote it.
    pub fn mine(mut self, mine: bool) -> Self {
        self.mine = mine;
        self
    }
    /// Goes under the text, such as its files. The text can be empty.
    pub fn extra(mut self, content: Html) -> Self {
        self.extra = Some(content);
        self
    }
}

/// What several people say, in order. Messages in a row with the same author go together, under
/// the name only once.
#[derive(Clone, Debug)]
pub struct Conversation {
    messages: Vec<Message>,
    you: String,
}

impl Default for Conversation {
    fn default() -> Self {
        Self::new()
    }
}

impl Conversation {
    pub fn new() -> Self {
        Self {
            messages: Vec::new(),
            you: say("(you)", "(tú)").into(),
        }
    }
    pub fn message(mut self, message: Message) -> Self {
        self.messages.push(message);
        self
    }
    /// What follows the name of whoever is looking.
    pub fn you_text(mut self, text: impl Into<String>) -> Self {
        self.you = text.into();
        self
    }

    pub(super) fn html(&self) -> Html {
        let same = |a: &Message, b: &Message| a.mine == b.mine && a.author == b.author;
        html! {
            @if !self.messages.is_empty() {
                ol.conversation {
                    @for group in self.messages.chunk_by(same) {
                        li.mine[group[0].mine] {
                            (Avatar::new(&group[0].author).html())
                            div {
                                @for (i, message) in group.iter().enumerate() {
                                    div.message {
                                        div.muted {
                                            @if i == 0 {
                                                (message.author) " "
                                                @if message.mine { strong { (self.you) } " " }
                                                "· "
                                            }
                                            (LocalTime::new(&message.utc).relative().html())
                                        }
                                        @if !message.text.is_empty() {
                                            div."text said" { (LinkedText::new(&message.text).html()) }
                                        }
                                        @if let Some(extra) = &message.extra { (extra) }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn count(html: &str, part: &str) -> usize {
        html.matches(part).count()
    }

    #[test]
    fn shows_small_pictures_that_open_the_large_ones() {
        assert_eq!(Gallery::new().html().into_string(), "");
        let html = Gallery::new()
            .picture("/1", "A \"<lamp>\"", "/1/small")
            .picture("/2", "Desk", "/2/small")
            .texts("Anterior", "Siguiente", "{number} de {total}")
            .close_label("Cerrar")
            .html()
            .into_string();
        assert_eq!(count(&html, "data-picture="), 2);
        assert_eq!(count(&html, "loading=\"lazy\""), 2);
        assert_eq!(count(&html, "data-close-label=\"Cerrar\""), 2);
        assert!(html.contains("href=\"/1\"") && html.contains("src=\"/1/small\""));
        assert!(html.contains("alt=\"A &quot;&lt;lamp&gt;&quot;\""));
        assert!(html.contains("data-next=\"Siguiente\" data-position=\"{number} de {total}\""));
    }

    #[test]
    fn keeps_the_code_as_it_is() {
        let html = CodeBlock::new("<a>\r\n\n  b\n").html().into_string();
        let lines = "<code><span class=\"line\">&lt;a&gt;</span>\n<span class=\"line\"></span>\n\
                     <span class=\"line\">  b</span></code>";
        assert!(html.contains(lines), "{html}");
        assert!(html.contains("aria-label=\"Code\"") && !html.contains("figcaption"));
        assert!(!html.contains("Highlighted"));
        let html = CodeBlock::new("").title("a<b").html().into_string();
        assert!(html.contains("<code></code>") && html.contains("<figcaption>a&lt;b<"));
        assert!(html.contains("aria-label=\"a&lt;b\""));
    }

    #[test]
    fn highlights_only_lines_that_exist() {
        let block = |lines| CodeBlock::new("a\nb\nc\nd").highlight(lines);
        for (lines, marked, total) in [
            (2..=3, "2-3", 2),
            (4..=4, "4", 1),
            (0..=1, "1", 1),
            (3..=usize::MAX, "3-4", 2),
            (5..=9, "", 0),
            (0..=0, "", 0),
        ] {
            let block = block(lines);
            assert_eq!(block.marked(4), marked);
            assert_eq!(count(&block.html().into_string(), "<mark"), total);
        }
        let html = block(1..=2).highlight(4..=4).html().into_string();
        assert!(html.contains("Highlighted lines: 1-2, 4<"));
        assert_eq!(CodeBlock::new("").highlight(1..=2).marked(0), "");
    }

    #[test]
    fn groups_messages_in_a_row() {
        assert_eq!(Conversation::new().html().into_string(), "");
        let say = |who: &str, text: &str| Message::new(who, "2026-12-22T15:04:05Z", text);
        let html = Conversation::new()
            .message(say("Ana", "<b> https://a.cl"))
            .message(say("Ana", "").extra(html! { i { "file" } }))
            .message(say("Luis", "Hi").mine(true))
            // Someone else with the same name.
            .message(say("Luis", "Hello"))
            .message(say("Ana", "Bye"))
            .you_text("(yo)")
            .html()
            .into_string();
        assert_eq!(count(&html, "<li"), 4);
        assert_eq!(count(&html, "class=\"message\""), 5);
        assert_eq!(count(&html, "<time"), 5);
        assert_eq!(count(&html, "text said"), 4);
        assert_eq!(count(&html, "(yo)"), 1);
        assert_eq!(count(&html, "class=\"mine\""), 1);
        assert!(
            html.contains("&lt;b&gt; <a href=\"https://a.cl\"") && html.contains("<i>file</i>")
        );
    }
}
