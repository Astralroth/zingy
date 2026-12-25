use super::{Button, Details, Tone};
use crate::{Hx, language::say};
use maud::{Html, html};

/// Tasks that are saved as they are ticked, each one at its own URL, with a field to add more.
/// It goes outside of any form and needs JavaScript. The `id` must be unique on the page.
///
/// Adding one sends `text` with a POST to the `url` of the list. It answers with the new
/// [`TodoItem`] or, with status 422, with what is wrong as text. Only that task changes in the
/// page, so nobody loses the focus or a tick that is still being saved.
#[derive(Clone, Debug)]
pub struct TodoList {
    id: String,
    label: String,
    url: String,
    items: Vec<TodoItem>,
    max: u32,
    texts: [String; 3],
    add: [String; 2],
}

impl TodoList {
    pub fn new(id: impl Into<String>, label: impl Into<String>, url: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            url: url.into(),
            items: Vec::new(),
            max: 200,
            texts: [
                say("{count} left", "Quedan: {count}"),
                say("All done.", "Todo listo."),
                say("There are no tasks.", "No hay tareas."),
            ]
            .map(Into::into),
            add: [say("New task", "Nueva tarea"), say("Add", "Agregar")].map(Into::into),
        }
    }
    pub fn item(mut self, item: TodoItem) -> Self {
        self.items.push(item);
        self
    }
    /// How long the text of a new one can be: 200 characters unless it is changed. The server
    /// must check it too.
    pub fn max_length(mut self, max: u32) -> Self {
        self.max = max;
        self
    }
    /// How many are left, with `{count}` in its place, and what it says once all are done and
    /// without any.
    pub fn texts(
        mut self,
        left: impl Into<String>,
        done: impl Into<String>,
        empty: impl Into<String>,
    ) -> Self {
        self.texts = [left.into(), done.into(), empty.into()];
        self
    }
    /// The field for a new one, and its button.
    pub fn add_texts(mut self, field: impl Into<String>, button: impl Into<String>) -> Self {
        self.add = [field.into(), button.into()];
        self
    }

    pub(super) fn html(&self) -> Html {
        let id = &self.id;
        let [left, done, empty] = &self.texts;
        let [field, button] = &self.add;
        let count = self.items.iter().filter(|item| !item.done).count();
        html! {
            section.todo aria-labelledby={ (id) "-title" } {
                div.todo-title {
                    strong id={ (id) "-title" } { (self.label) }
                    // zingy.js keeps it up to date.
                    span.muted role="status" data-left=(left) data-done=(done) data-empty=(empty) {
                        @if self.items.is_empty() { (empty) }
                        @else if count == 0 { (done) }
                        @else { (left.replace("{count}", &count.to_string())) }
                    }
                }
                ul.todo-items { @for item in &self.items { (item) } }
                form.todo-add.field method="post" hx-post=(self.url) hx-target="previous .todo-items" hx-swap="beforeend" {
                    label for={ (id) "-text" } { (field) }
                    div.row {
                        input id={ (id) "-text" } name="text" required maxlength=(self.max)
                            autocomplete="off" aria-describedby={ (id) "-error" };
                        (Button::new(button).tone(Tone::Primary).submit())
                    }
                    p.error id={ (id) "-error" } role="alert" {}
                }
            }
        }
    }
}

/// One of the tasks of a [`TodoList`], and what the server answers after adding it.
///
/// Its `url` receives a PUT with `done=true`, or without `done` if it isn't any more, and a
/// DELETE. What they answer isn't shown. With an error, the tick goes back or the task stays.
#[derive(Clone, Debug)]
pub struct TodoItem {
    text: String,
    url: String,
    done: bool,
    delete: String,
}

impl TodoItem {
    pub fn new(text: impl Into<String>, url: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            url: url.into(),
            done: false,
            delete: say("Delete", "Eliminar").into(),
        }
    }
    pub fn done(mut self, done: bool) -> Self {
        self.done = done;
        self
    }
    /// The button to delete it, for screen readers.
    pub fn delete_text(mut self, text: impl Into<String>) -> Self {
        self.delete = text.into();
        self
    }

    pub(super) fn html(&self) -> Html {
        let delete = Hx::delete(&self.url).target("closest li").swap("delete");
        html! {
            li.todo-item {
                label {
                    // Nothing replaces it, so that it keeps the focus and what is pressed next.
                    input type="checkbox" name="done" value="true" checked[self.done] autocomplete="off"
                        hx-put=(self.url) hx-swap="none";
                    span { (self.text) }
                }
                (Button::new("×").label(format!("{}: {}", self.delete, self.text)).hx(delete))
            }
        }
    }
}

/// Frequent questions, with a box that finds them by their words, without minding accents or
/// capitals. A link to `#id` opens that question. Without JavaScript they are all there, without
/// the box. For a few, [`Accordion`](super::Accordion) is enough.
#[derive(Clone, Debug)]
pub struct FaqList {
    questions: Vec<(String, String, Html)>,
    texts: [String; 4],
}

impl Default for FaqList {
    fn default() -> Self {
        Self::new()
    }
}

impl FaqList {
    pub fn new() -> Self {
        Self {
            questions: Vec::new(),
            texts: [
                say("Search the questions", "Buscar en las preguntas"),
                say("Questions: {count}", "Preguntas: {count}"),
                say(
                    "No question has those words.",
                    "Ninguna pregunta tiene esas palabras.",
                ),
                say("Link to this question", "Enlace a esta pregunta"),
            ]
            .map(Into::into),
        }
    }
    /// The `id` goes in the address of the question and must be unique on the page: better
    /// without spaces, such as `change-password`.
    pub fn question(
        mut self,
        id: impl Into<String>,
        question: impl Into<String>,
        answer: Html,
    ) -> Self {
        self.questions.push((id.into(), question.into(), answer));
        self
    }
    /// The box, how many there are, with `{count}` in its place, what it says when none is
    /// found, and the link of each one.
    pub fn texts(
        mut self,
        search: impl Into<String>,
        count: impl Into<String>,
        none: impl Into<String>,
        link: impl Into<String>,
    ) -> Self {
        self.texts = [search.into(), count.into(), none.into(), link.into()];
        self
    }

    pub(super) fn html(&self) -> Html {
        let [search, count, none, link] = &self.texts;
        html! {
            @if !self.questions.is_empty() {
                div.faq {
                    input type="search" placeholder=(search) aria-label=(search) autocomplete="off";
                    p.muted role="status" data-count=(count) data-none=(none) {
                        (count.replace("{count}", &self.questions.len().to_string()))
                    }
                    @for (id, question, answer) in &self.questions {
                        (Details::new(question, html! {
                            div.answer { (answer) }
                            a href={ "#" (id) } { (link) }
                        }).id(id))
                    }
                }
            }
        }
    }
}

/// What someone has chosen in [`VoteButtons`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Vote {
    /// Also the only one of [`VoteButtons::like`].
    Yes,
    No,
}

impl Vote {
    /// From the `vote` that the server receives. `None` takes back the one there was.
    pub fn read(sent: &str) -> Option<Self> {
        match sent {
            "yes" => Some(Self::Yes),
            "no" => Some(Self::No),
            _ => None,
        }
    }
    fn name(self) -> &'static str {
        match self {
            Self::Yes => "yes",
            Self::No => "no",
        }
    }
}

/// Question with yes and no, or a single button such as "Like", with how many have chosen each
/// one. Pressing the chosen one takes it back. It needs JavaScript, and the `id` must be unique
/// on the page.
///
/// It sends a POST to `url` with the `vote` as it must be, not as a change: read it with
/// [`Vote::read`], keep one for each person and answer with the same component, up to date. The
/// choice is shown at once, and goes back if it couldn't be saved.
#[derive(Clone, Debug)]
pub struct VoteButtons {
    id: String,
    url: String,
    question: Option<String>,
    buttons: Vec<(Vote, String, u64)>,
    chosen: Option<Vote>,
}

impl VoteButtons {
    /// `yes` and `no` are how many there are of each, with the one of this person.
    pub fn new(
        id: impl Into<String>,
        question: impl Into<String>,
        url: impl Into<String>,
        yes: u64,
        no: u64,
    ) -> Self {
        Self {
            id: id.into(),
            url: url.into(),
            question: Some(question.into()),
            buttons: vec![
                (Vote::Yes, say("Yes", "Sí").into(), yes),
                (Vote::No, say("No", "No").into(), no),
            ],
            chosen: None,
        }
    }
    /// A single button. Once chosen, it is [`Vote::Yes`].
    pub fn like(
        id: impl Into<String>,
        text: impl Into<String>,
        url: impl Into<String>,
        count: u64,
    ) -> Self {
        Self {
            id: id.into(),
            url: url.into(),
            question: None,
            buttons: vec![(Vote::Yes, text.into(), count)],
            chosen: None,
        }
    }
    /// The one of the person who sees it.
    pub fn chosen(mut self, vote: Option<Vote>) -> Self {
        self.chosen = vote;
        self
    }
    /// The buttons of a question.
    pub fn texts(mut self, yes: impl Into<String>, no: impl Into<String>) -> Self {
        for ((_, text, _), new) in self.buttons.iter_mut().zip([yes.into(), no.into()]) {
            *text = new;
        }
        self
    }

    pub(super) fn html(&self) -> Html {
        let vote = self.chosen.map_or("", Vote::name);
        let question = self.question.as_ref();
        html! {
            // zingy.js changes `data-vote` and leaves `data-saved`, to be able to go back.
            div.votes.row role=[question.map(|_| "group")] aria-label=[question]
                data-vote=(vote) data-saved=(vote)
                hx-post=(self.url) hx-trigger="vote" hx-swap="outerHTML"
            {
                @if let Some(question) = question { span aria-hidden="true" { (question) } }
                @for (value, text, count) in &self.buttons {
                    @let pressed = self.chosen == Some(*value);
                    // With an id, htmx gives it back the focus once the answer arrives.
                    button.button.neutral id={ (self.id) "-" (value.name()) } type="button" value=(value.name())
                        aria-pressed=(pressed) data-others=(count.saturating_sub(pressed.into()))
                    {
                        svg.down[*value == Vote::No] viewBox="0 0 16 16" width="18" height="18" aria-hidden="true" {
                            path d="M5 7l2.6-5.5c1.2 0 1.9.9 1.7 2.1L8.9 6h3.7c1 0 1.7.9 1.4 1.9l-1.2 4.5c-.2.7-.8 1.1-1.5 1.1H5zM2 7h3v6.5H2z" {}
                        }
                        span { (text) } " "
                        span.count { (count) }
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn says_how_many_tasks_are_left() {
        let list = TodoList::new("a", "Today", "/tasks?a=1&b=2");
        let html = list.html().into_string();
        assert!(html.contains(">There are no tasks.</span>"));
        assert!(html.contains("<ul class=\"todo-items\"></ul>"));
        assert!(html.contains("hx-post=\"/tasks?a=1&amp;b=2\""));
        let list = list.item(TodoItem::new("One", "/tasks/1").done(true));
        assert!(list.html().into_string().contains(">All done.</span>"));
        let list = list.item(TodoItem::new("Two", "/tasks/2"));
        let html = list.html().into_string();
        assert!(html.contains(">1 left</span>"));
        assert_eq!(html.matches(" checked").count(), 1);
    }

    #[test]
    fn each_task_has_its_own_address() {
        let item = TodoItem::new("Buy <milk>", "/tasks/7?a=1&b=2");
        let html = item.html().into_string();
        for expected in [
            "<li class=\"todo-item\">",
            "hx-put=\"/tasks/7?a=1&amp;b=2\" hx-swap=\"none\"",
            "hx-delete=\"/tasks/7?a=1&amp;b=2\" hx-target=\"closest li\" hx-swap=\"delete\"",
            "<span>Buy &lt;milk&gt;</span>",
            "aria-label=\"Delete: Buy &lt;milk&gt;\"",
        ] {
            assert!(html.contains(expected), "{expected}");
        }
        assert!(!html.contains(" checked"));
    }

    #[test]
    fn translates_the_tasks() {
        let list = TodoList::new("a", "Hoy", "/tareas")
            .texts("Quedan {count}", "Todo listo.", "No hay tareas.")
            .add_texts("Nueva tarea", "Agregar")
            .max_length(50)
            .item(TodoItem::new("Pan", "/tareas/1").delete_text("Borrar"));
        let html = list.html().into_string();
        for expected in [
            ">Quedan 1</span>",
            "data-left=\"Quedan {count}\" data-done=\"Todo listo.\" data-empty=\"No hay tareas.\"",
            "Nueva tarea</label>",
            ">Agregar</button>",
            "maxlength=\"50\"",
            "aria-label=\"Borrar: Pan\"",
        ] {
            assert!(html.contains(expected), "{expected}");
        }
    }

    #[test]
    fn each_question_has_its_link() {
        assert_eq!(FaqList::new().html().into_string(), "");
        let list = FaqList::new()
            .question("a&b", "Is <it> free?", html! { p { "Yes." } })
            .question("other", "Other", html! {});
        let html = list.html().into_string();
        for expected in [
            "Questions: 2</p>",
            "<details id=\"a&amp;b\"><summary>Is &lt;it&gt; free?</summary>",
            "<p>Yes.</p>",
            "<a href=\"#a&amp;b\">Link to this question</a>",
        ] {
            assert!(html.contains(expected), "{expected}");
        }
        assert_eq!(html.matches("<details").count(), 2);
        let html = list
            .texts("Buscar", "Preguntas: {count}", "Ninguna.", "Enlace")
            .html()
            .into_string();
        for expected in [
            "placeholder=\"Buscar\" aria-label=\"Buscar\"",
            "data-count=\"Preguntas: {count}\" data-none=\"Ninguna.\">Preguntas: 2<",
            ">Enlace</a>",
        ] {
            assert!(html.contains(expected), "{expected}");
        }
    }

    #[test]
    fn marks_what_was_voted() {
        let votes = VoteButtons::new("help", "Useful & clear?", "/votes", 5, 0);
        let html = votes.html().into_string();
        assert!(html.contains("role=\"group\" aria-label=\"Useful &amp; clear?\""));
        assert!(html.contains("data-vote=\"\" data-saved=\"\""));
        assert_eq!(html.matches("aria-pressed=\"false\"").count(), 2);
        assert!(html.contains("data-others=\"5\"") && html.contains("data-others=\"0\""));
        let html = votes
            .chosen(Some(Vote::Yes))
            .texts("Sí", "Nop")
            .html()
            .into_string();
        assert!(html.contains("data-vote=\"yes\" data-saved=\"yes\""));
        // The others are counted without this one.
        assert!(html.contains("aria-pressed=\"true\" data-others=\"4\""));
        assert!(html.contains("<span>Sí</span> <span class=\"count\">5</span>"));
        assert!(html.contains("<span>Nop</span> <span class=\"count\">0</span>"));
    }

    #[test]
    fn likes_with_a_single_button() {
        // A count that doesn't have the vote yet can't go below zero.
        let like = VoteButtons::like("a", "Like", "/likes", 0).chosen(Some(Vote::Yes));
        let html = like.html().into_string();
        assert_eq!(html.matches("<button").count(), 1);
        assert!(html.contains("id=\"a-yes\"") && html.contains("data-others=\"0\""));
        assert!(!html.contains("role=\"group\"") && !html.contains("aria-label"));
        let huge = VoteButtons::like("a", "Like", "/likes", u64::MAX);
        assert!(huge.html().into_string().contains(">18446744073709551615<"));
    }

    #[test]
    fn reads_a_vote() {
        for vote in [Vote::Yes, Vote::No] {
            assert_eq!(Vote::read(vote.name()), Some(vote));
        }
        assert_eq!(Vote::read(""), None);
        assert_eq!(Vote::read("maybe"), None);
    }
}
