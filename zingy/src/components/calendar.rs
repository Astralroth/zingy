use crate::language::say;
use maud::{Html, html};

/// A month with something on some of its days. Weeks start on Monday. On small screens it
/// becomes a list of the days that have something.
#[derive(Clone, Debug)]
pub struct Calendar {
    year: i32,
    month: u32,
    title: String,
    today: Option<u32>,
    items: Vec<(u32, Html)>,
    links: Vec<(String, String)>,
    target: String,
    texts: [String; 2],
    weekdays: [String; 7],
    empty: String,
}

fn months() -> [&'static str; 12] {
    say(
        [
            "January",
            "February",
            "March",
            "April",
            "May",
            "June",
            "July",
            "August",
            "September",
            "October",
            "November",
            "December",
        ],
        [
            "Enero",
            "Febrero",
            "Marzo",
            "Abril",
            "Mayo",
            "Junio",
            "Julio",
            "Agosto",
            "Septiembre",
            "Octubre",
            "Noviembre",
            "Diciembre",
        ],
    )
}

impl Calendar {
    /// `month` goes from 1 to 12.
    pub fn new(year: i32, month: u32) -> Self {
        let month = month.clamp(1, 12);
        Self {
            year,
            month,
            title: format!("{}{}{year}", months()[month as usize - 1], say(" ", " de ")),
            today: None,
            items: Vec::new(),
            links: Vec::new(),
            target: String::new(),
            texts: [
                say("Previous", "Anterior").into(),
                say("Next", "Siguiente").into(),
            ],
            weekdays: say(
                ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"],
                ["Lun", "Mar", "Mié", "Jue", "Vie", "Sáb", "Dom"],
            )
            .map(Into::into),
            empty: say("There is nothing this month.", "No hay nada este mes.").into(),
        }
    }
    /// Adds something to a day, after what it already has. Days that the month doesn't have
    /// are ignored.
    pub fn item(mut self, day: u32, content: Html) -> Self {
        self.items.push((day, content));
        self
    }
    /// Highlights a day, if today is in this month.
    pub fn today(mut self, day: Option<u32>) -> Self {
        self.today = day;
        self
    }
    /// Links to other months. `url` receives the year and the month, and what it answers
    /// replaces `target`.
    pub fn links(mut self, target: impl Into<String>, url: impl Fn(i32, u32) -> String) -> Self {
        let (year, month) = (self.year, self.month);
        let previous = if month == 1 {
            (year - 1, 12)
        } else {
            (year, month - 1)
        };
        let next = if month == 12 {
            (year + 1, 1)
        } else {
            (year, month + 1)
        };
        self.links = [("previous", previous), ("next", next)]
            .map(|(name, (year, month))| (name.into(), url(year, month)))
            .into();
        self.target = target.into();
        self
    }
    /// Instead of the name of the month and the year.
    pub fn title(mut self, text: impl Into<String>) -> Self {
        self.title = text.into();
        self
    }
    /// Names of the links to the previous and the next month.
    pub fn texts(mut self, previous: impl Into<String>, next: impl Into<String>) -> Self {
        self.texts = [previous.into(), next.into()];
        self
    }
    /// Starting on Monday.
    pub fn weekdays<T: Into<String>>(mut self, names: [T; 7]) -> Self {
        self.weekdays = names.map(Into::into);
        self
    }
    /// What small screens say if there is nothing.
    pub fn empty_text(mut self, text: impl Into<String>) -> Self {
        self.empty = text.into();
        self
    }

    pub(super) fn html(&self) -> Html {
        let days = days_in(self.year, self.month);
        // Position in the first week of each day, starting from a Monday.
        let start = weekday(self.year, self.month);
        let weeks = (start + days).div_ceil(7);
        let link = |i: usize| {
            let link = self.links.get(i);
            html! {
                @if let Some((name, url)) = link {
                    // With an id, htmx gives it back the focus.
                    a.button.neutral id={ "calendar-" (name) } href=(url) hx-get=(url)
                        hx-target=(self.target) hx-swap="outerHTML" hx-push-url="true"
                    { (self.texts[i]) }
                }
            }
        };
        html! {
            div.calendar {
                div.row { h2 aria-live="polite" { (self.title) } (link(0)) (link(1)) }
                table aria-label=(self.title) {
                    thead { tr { @for name in &self.weekdays { th scope="col" { (name) } } } }
                    tbody {
                        @for week in 0..weeks {
                            tr { @for column in 0..7 {
                                @let day = (week * 7 + column + 1).checked_sub(start).filter(|d| (1..=days).contains(d));
                                @if let Some(day) = day { (self.day(day, column)) } @else { td.outside {} }
                            } }
                        }
                    }
                }
                @if !self.items.iter().any(|(day, _)| (1..=days).contains(day)) { p.nothing { (self.empty) } }
            }
        }
    }

    fn day(&self, day: u32, column: u32) -> Html {
        let items: Vec<_> = self.items.iter().filter(|(d, _)| *d == day).collect();
        html! {
            td.free[items.is_empty()] aria-current=[(self.today == Some(day)).then_some("date")] {
                span.day { span.weekday { (self.weekdays[column as usize]) " " } (day) }
                @if !items.is_empty() { ul { @for (_, item) in items { li { (item) } } } }
            }
        }
    }
}

pub(super) fn days_in(year: i32, month: u32) -> u32 {
    match month {
        2 if year % 4 == 0 && (year % 100 != 0 || year % 400 == 0) => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

/// Day of the week of the first day of a month: 0 is Monday. It is Sakamoto's method.
fn weekday(year: i32, month: u32) -> u32 {
    const SHIFT: [i32; 12] = [0, 3, 2, 5, 0, 3, 5, 1, 4, 6, 2, 4];
    let y = if month < 3 { year - 1 } else { year };
    let leaps = y.div_euclid(4) - y.div_euclid(100) + y.div_euclid(400);
    // It starts counting on Sunday: with the 1 of the day and 6 more, on Monday.
    (y + leaps + SHIFT[month as usize - 1] + 1 + 6).rem_euclid(7) as u32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn knows_the_days() {
        // From the calendar: Tuesday, Thursday, Sunday, Saturday and Monday.
        for (year, month, start, days) in [
            (2026, 12, 1, 31),
            (2024, 2, 3, 29),
            (2026, 2, 6, 28),
            (2000, 1, 5, 31),
            (2100, 2, 0, 28),
        ] {
            assert_eq!((weekday(year, month), days_in(year, month)), (start, days));
        }
        // Each month starts where the previous one ends.
        let mut expected = weekday(1999, 1);
        for (year, month) in (1999..2101).flat_map(|y| (1..=12).map(move |m| (y, m))) {
            assert_eq!(weekday(year, month), expected, "{year}-{month}");
            expected = (expected + days_in(year, month)) % 7;
        }
    }

    #[test]
    fn places_items_and_links() {
        let calendar = Calendar::new(2026, 12)
            .item(31, html! { "Party" })
            .item(32, html! { "Never" })
            .today(Some(22))
            .links("#c", |y, m| format!("/c?m={y}-{m:02}"));
        let html = calendar.html().into_string();
        assert_eq!(html.matches("<tr>").count(), 6);
        assert_eq!(html.matches("class=\"outside\"").count(), 4);
        assert!(html.contains("31</span><ul><li>Party</li></ul>") && !html.contains("Never"));
        assert_eq!(html.matches("aria-current=\"date\"").count(), 1);
        assert!(html.contains("/c?m=2026-11") && html.contains("/c?m=2027-01"));
        assert!(!html.contains("nothing this month"));
        let empty = Calendar::new(2026, 1).item(0, html! { "Never" }).html();
        assert!(empty.into_string().contains("nothing this month"));
    }
}
