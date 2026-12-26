use crate::language::say;
use maud::{Html, html};

/// Slides of any content, one at a time. They are moved with fingers, a touchpad, the arrow
/// keys or the buttons, and never by themselves. For pictures that open large, there is
/// [`Gallery`](super::Gallery).
///
/// Without JavaScript there are no buttons, and it scrolls sideways all the same. On paper,
/// the slides go one after the other.
#[derive(Clone, Debug)]
pub struct Carousel {
    label: String,
    slides: Vec<Html>,
    texts: [String; 3],
}

impl Carousel {
    /// `label` says what the slides are, for screen readers.
    pub fn new(label: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            slides: Vec::new(),
            texts: [
                say("Previous", "Anterior").into(),
                say("Next", "Siguiente").into(),
                say("{number} of {total}", "{number} de {total}").into(),
            ],
        }
    }
    pub fn slide(mut self, content: Html) -> Self {
        self.slides.push(content);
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

    pub(super) fn html(&self) -> Html {
        let [previous, next, position] = &self.texts;
        let total = self.slides.len();
        let first = position
            .replace("{number}", "1")
            .replace("{total}", &total.to_string());
        html! {
            @if total > 0 {
                section.carousel aria-label=(self.label) {
                    // Not every browser lets the keyboard reach what scrolls.
                    ul.slides role="list" aria-label=(self.label) tabindex=[(total > 1).then_some("0")] {
                        @for slide in &self.slides { li { (slide) } }
                    }
                    @if total > 1 {
                        div.row {
                            // At the ends they aren't `disabled`, because they would lose the focus.
                            button.button.neutral type="button" data-turn="-1" aria-disabled="true" { (previous) }
                            p aria-live="polite" data-text=(position) { (first) }
                            button.button.neutral type="button" data-turn="1" aria-disabled="false" { (next) }
                        }
                    }
                }
            }
        }
    }
}

/// Two pictures of the same size, one over the other, with a divider that shows more of one
/// or of the other. It moves with the mouse, a finger or the arrow keys.
///
/// Without JavaScript, and on paper, they go one after the other.
#[derive(Clone, Debug)]
pub struct BeforeAfter {
    label: String,
    pictures: [[String; 2]; 2],
    texts: [String; 2],
}

impl BeforeAfter {
    /// `label` names the divider, for screen readers. Each picture is its address and its
    /// description, for whoever can't see it.
    pub fn new(
        label: impl Into<String>,
        before: (impl Into<String>, impl Into<String>),
        after: (impl Into<String>, impl Into<String>),
    ) -> Self {
        Self {
            label: label.into(),
            pictures: [
                [before.0.into(), before.1.into()],
                [after.0.into(), after.1.into()],
            ],
            texts: [
                say("Before", "Antes").into(),
                say("After", "Después").into(),
            ],
        }
    }
    /// What is read on each picture. Keep them short.
    pub fn texts(mut self, before: impl Into<String>, after: impl Into<String>) -> Self {
        self.texts = [before.into(), after.into()];
        self
    }

    pub(super) fn html(&self) -> Html {
        html! {
            div.before-after {
                @for ([url, description], text) in self.pictures.iter().zip(&self.texts) {
                    figure {
                        img src=(url) alt=(description);
                        figcaption { (text) }
                    }
                }
                span.divider aria-hidden="true" {}
                // Without a name, forms don't send it.
                input type="range" min="0" max="100" value="50" autocomplete="off" aria-label=(self.label);
            }
        }
    }
}

/// Document to print, such as an order or a receipt. With its button, only the sheet comes
/// out, in black on white, and nothing else on the page. The button needs JavaScript.
///
/// Printing from the menu of the browser prints the whole page, unless it is
/// [`alone`](Self::alone).
#[derive(Clone, Debug)]
pub struct PrintSheet {
    sender: String,
    title: String,
    details: Option<String>,
    blocks: Vec<(String, Html)>,
    columns: [String; 4],
    lines: Vec<[String; 4]>,
    totals: Vec<(String, String)>,
    notes: Option<String>,
    print: String,
    alone: bool,
}

impl PrintSheet {
    /// `title` is what it is, with its number, such as "Order 1042".
    pub fn new(sender: impl Into<String>, title: impl Into<String>) -> Self {
        Self {
            sender: sender.into(),
            title: title.into(),
            details: None,
            blocks: Vec::new(),
            columns: [
                say("Description", "Descripción"),
                say("Quantity", "Cantidad"),
                say("Price", "Precio"),
                say("Amount", "Importe"),
            ]
            .map(Into::into),
            lines: Vec::new(),
            totals: Vec::new(),
            notes: None,
            print: say("Print", "Imprimir").into(),
            alone: false,
        }
    }
    /// Below the name of the sender, such as its address. Line breaks are kept.
    pub fn sender_details(mut self, text: impl Into<String>) -> Self {
        self.details = Some(text.into());
        self
    }
    /// Data with a title, such as who it is for. They go in two columns.
    pub fn block(mut self, title: impl Into<String>, content: Html) -> Self {
        self.blocks.push((title.into(), content));
        self
    }
    /// The prices and amounts are shown as they come: write them with their currency.
    pub fn line(
        mut self,
        description: impl Into<String>,
        quantity: impl ToString,
        price: impl Into<String>,
        amount: impl Into<String>,
    ) -> Self {
        self.lines.push([
            description.into(),
            quantity.to_string(),
            price.into(),
            amount.into(),
        ]);
        self
    }
    /// They go below the lines, in order. The last one stands out.
    pub fn total(mut self, label: impl Into<String>, amount: impl Into<String>) -> Self {
        self.totals.push((label.into(), amount.into()));
        self
    }
    /// At the end. Line breaks are kept.
    pub fn notes(mut self, text: impl Into<String>) -> Self {
        self.notes = Some(text.into());
        self
    }
    /// For a page that is only about this sheet: the rest is left out too when printing from
    /// the menu of the browser, which also works without JavaScript.
    pub fn alone(mut self) -> Self {
        self.alone = true;
        self
    }
    /// The titles of the table: description, quantity, price and amount.
    pub fn columns<T: Into<String>>(mut self, titles: [T; 4]) -> Self {
        self.columns = titles.map(Into::into);
        self
    }
    pub fn print_text(mut self, text: impl Into<String>) -> Self {
        self.print = text.into();
        self
    }

    pub(super) fn html(&self) -> Html {
        let class = |i: usize| (i > 0).then_some("numeric");
        html! {
            article.print-sheet.only-printed[self.alone] aria-label=(self.title) {
                div.sheet-head {
                    div {
                        strong { (self.sender) }
                        @if let Some(text) = &self.details { p.text { (text) } }
                    }
                    h2 { (self.title) }
                }
                @if !self.blocks.is_empty() {
                    div.sheet-blocks {
                        @for (title, content) in &self.blocks { section { h3 { (title) } (content) } }
                    }
                }
                @if !self.lines.is_empty() || !self.totals.is_empty() {
                    div.table {
                        table {
                            thead { tr {
                                @for (i, title) in self.columns.iter().enumerate() {
                                    th scope="col" class=[class(i)] { (title) }
                                }
                            } }
                            tbody {
                                @for line in &self.lines {
                                    tr { @for (i, cell) in line.iter().enumerate() { td class=[class(i)] { (cell) } } }
                                }
                            }
                            @if !self.totals.is_empty() {
                                tfoot {
                                    @for (label, amount) in &self.totals {
                                        tr { th.numeric scope="row" colspan="3" { (label) } td.numeric { (amount) } }
                                    }
                                }
                            }
                        }
                    }
                }
                @if let Some(text) = &self.notes { p.text { (text) } }
                div.actions { button."button primary print-now" type="button" { (self.print) } }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn count(html: &str, text: &str) -> usize {
        html.matches(text).count()
    }

    #[test]
    fn has_buttons_only_with_several_slides() {
        assert_eq!(Carousel::new("News").html().into_string(), "");
        let one = Carousel::new("News").slide(html! { "<One>" });
        let html = one.html().into_string();
        assert!(html.contains("<li>&lt;One&gt;</li>"));
        assert!(!html.contains("<button") && !html.contains("tabindex"));

        let html = one
            .slide(html! { a href="/2" { "Two" } })
            .texts("Anterior", "Siguiente", "{number} de {total}")
            .html()
            .into_string();
        assert_eq!(count(&html, "<li>"), 2);
        assert!(html.contains("tabindex=\"0\""));
        assert!(html.contains("data-text=\"{number} de {total}\">1 de 2</p>"));
        assert!(html.contains("data-turn=\"-1\" aria-disabled=\"true\">Anterior<"));
        assert!(html.contains("data-turn=\"1\" aria-disabled=\"false\">Siguiente<"));
    }

    #[test]
    fn puts_both_pictures_in_order() {
        let html = BeforeAfter::new("Divider", ("/1", "A \"<wall>\""), ("/2", "A window"))
            .texts("2019", "<2024>")
            .html()
            .into_string();
        let first = html.find("src=\"/1\" alt=\"A &quot;&lt;wall&gt;&quot;\"");
        assert!(first.unwrap() < html.find("src=\"/2\" alt=\"A window\"").unwrap());
        assert!(html.contains("<figcaption>2019<") && html.contains("<figcaption>&lt;2024&gt;<"));
        assert!(html.contains("aria-label=\"Divider\""));
        assert!(!html.contains(" name=") && !html.contains("style="));
    }

    #[test]
    fn leaves_out_what_the_sheet_does_not_have() {
        let html = PrintSheet::new("Zingy", "Order 1").html().into_string();
        assert!(html.contains("<h2>Order 1</h2>") && html.contains(">Print</button>"));
        for part in ["<table", "sheet-blocks", "class=\"text\"", "only-printed"] {
            assert!(!html.contains(part), "{part}");
        }
        let html = PrintSheet::new("Zingy", "Order 1").alone().html();
        assert!(html.into_string().contains("print-sheet only-printed"));
    }

    #[test]
    fn writes_the_lines_and_totals() {
        let html = PrintSheet::new("<Zingy>", "Order 1")
            .sender_details("Street 1\nTown")
            .block("For", html! { "Ana" })
            .columns(["Qué", "Cuántos", "Precio", "Monto"])
            .line("<Lamp>", 2, "$ 10", "$ 20")
            .line("Desk", "1.5 m", "$ 100", "$ 150")
            .total("Tax", "$ 0")
            .total("Total", "$ 170")
            .notes("Thanks\n<b>")
            .print_text("Imprimir")
            .html()
            .into_string();
        assert!(
            html.contains("<strong>&lt;Zingy&gt;</strong><p class=\"text\">Street 1\nTown</p>")
        );
        assert!(html.contains("<section><h3>For</h3>Ana</section>"));
        assert!(html.contains("<th scope=\"col\">Qué</th>"));
        assert!(html.contains("<td>&lt;Lamp&gt;</td><td class=\"numeric\">2</td>"));
        assert!(html.contains("colspan=\"3\">Total</th><td class=\"numeric\">$ 170</td>"));
        assert_eq!(count(&html, "<tr>"), 5);
        assert!(html.contains("Thanks\n&lt;b&gt;") && html.contains(">Imprimir</button>"));
    }
}
