//! What happens when, and how close a number is to its limits.

use super::{StatusDot, Tone};
use crate::language::{decimal, say};
use maud::{Html, html};
use std::{cmp::Reverse, f64::consts::PI, fmt::Display};

/// The shortest that an event is drawn, in minutes, so that a line of text fits.
const SHORTEST: u32 = 30;

/// Something in a [`Schedule`].
#[derive(Clone, Debug)]
pub struct ScheduleEvent {
    day: usize,
    start: u32,
    end: u32,
    title: String,
    url: Option<String>,
    tone: Tone,
}

impl ScheduleEvent {
    /// `day` is its position among the days of the schedule, from 0. `start` and `end` are
    /// minutes from midnight: 9:30 is `9 * 60 + 30`. After midnight, `end` goes on from 1440.
    /// If it is before `start`, only the start counts.
    pub fn new(day: usize, start: u32, end: u32, title: impl Into<String>) -> Self {
        Self {
            day,
            start,
            end: end.max(start),
            title: title.into(),
            url: None,
            tone: Tone::Primary,
        }
    }
    pub fn link(mut self, url: impl Into<String>) -> Self {
        self.url = Some(url.into());
        self
    }
    /// The title should also say what it means, for those who don't see the color.
    pub fn tone(mut self, tone: Tone) -> Self {
        self.tone = tone;
        self
    }

    fn time(&self) -> String {
        if self.start == self.end {
            return clock(self.start);
        }
        format!("{}–{}", clock(self.start), clock(self.end))
    }
}

fn clock(minutes: u32) -> String {
    // A whole day doesn't go from 00:00 to 00:00.
    if minutes == 24 * 60 {
        return "24:00".into();
    }
    format!("{:02}:{:02}", minutes / 60 % 24, minutes % 60)
}

/// The events of a week, or of fewer days, by hours. Those at the same time go side by
/// side. On small screens it becomes a list of the days that have something.
#[derive(Clone, Debug)]
pub struct Schedule {
    label: String,
    days: Vec<String>,
    hours: (u32, u32),
    events: Vec<ScheduleEvent>,
    empty: String,
}

impl Schedule {
    /// `label` says what it shows, for screen readers. There is room for 7 days: any others
    /// are ignored.
    pub fn new<T: Into<String>>(
        label: impl Into<String>,
        days: impl IntoIterator<Item = T>,
    ) -> Self {
        Self {
            label: label.into(),
            days: days.into_iter().take(7).map(Into::into).collect(),
            hours: (8, 18),
            events: Vec::new(),
            empty: say("There is nothing these days.", "No hay nada en estos días.").into(),
        }
    }
    /// The ones to show, up to 24. By default, from 8 to 18. Events outside of them stay at
    /// the edge, with their real time.
    pub fn hours(mut self, from: u32, to: u32) -> Self {
        let from = from.min(23);
        self.hours = (from, to.clamp(from + 1, 24));
        self
    }
    /// Adds one, in any order. On a day that the schedule doesn't have, it is ignored.
    pub fn event(mut self, event: ScheduleEvent) -> Self {
        self.events.push(event);
        self
    }
    /// What small screens say if there is nothing.
    pub fn empty_text(mut self, text: impl Into<String>) -> Self {
        self.empty = text.into();
        self
    }

    pub(super) fn html(&self) -> Html {
        let (from, to) = self.hours;
        let y = |hour: u32| percent(f64::from(hour - from), f64::from(to - from));
        let nothing = self.events.iter().all(|event| event.day >= self.days.len());
        html! {
            div.schedule role="group" aria-label=(self.label) {
                svg.lines aria-hidden="true" {
                    @for hour in from..to { line x2="100%" y1=(y(hour)) y2=(y(hour)) {} }
                }
                div.hours aria-hidden="true" {
                    svg width="3.2em" height={ ((to - from) * 4) "em" } {
                        @for hour in from..to { text y=(y(hour)) dy="1.1em" { (clock(hour * 60)) } }
                    }
                }
                @for (i, name) in self.days.iter().enumerate() {
                    @let events = self.day(i);
                    section.free[events.is_empty()] {
                        h3 { (name) }
                        @if !events.is_empty() { ol { @for place in &events { (self.place(place)) } } }
                    }
                }
                @if nothing { p.nothing { (self.empty) } }
            }
        }
    }

    /// The events of a day, in order, each one in its place.
    fn day(&self, day: usize) -> Vec<Place<'_>> {
        let mut events: Vec<_> = self.events.iter().filter(|e| e.day == day).collect();
        events.sort_by_key(|event| (event.start, Reverse(event.end)));
        let spans: Vec<_> = events.iter().map(|event| self.visible(event)).collect();
        let columns = side_by_side(&spans);
        let places = events.into_iter().zip(spans).zip(columns);
        places
            .map(|((event, (start, end)), (column, columns))| Place {
                event,
                start,
                end,
                column,
                columns,
            })
            .collect()
    }

    /// From when to when it is drawn. It keeps the order of the starts.
    fn visible(&self, event: &ScheduleEvent) -> (u32, u32) {
        let (from, to) = (self.hours.0 * 60, self.hours.1 * 60);
        let start = event.start.clamp(from, to - SHORTEST);
        (start, event.end.clamp(start + SHORTEST, to))
    }

    /// Without inline styles, which the CSP forbids, empty drawings around each event push
    /// it to its place. Small screens only have to hide them to get a list.
    fn place(&self, place: &Place) -> Html {
        let (from, to) = (self.hours.0 * 60, self.hours.1 * 60);
        let width = |columns: usize| percent(columns as f64, place.columns as f64);
        let height = |minutes: u32| percent(f64::from(minutes), f64::from(to - from));
        let event = place.event;
        let time = event.time();
        let class = format!("event {}", event.tone.class());
        let content = html! { span.time { (time) } " " (event.title) };
        html! {
            li {
                svg width=(width(place.column)) height="0" aria-hidden="true" {}
                // What doesn't fit is seen on hover.
                div title={ (time) " " (event.title) } {
                    svg width="0" height=(height(place.start - from)) aria-hidden="true" {}
                    @if let Some(url) = &event.url {
                        a class=(class) href=(url) { (content) }
                    } @else {
                        div class=(class) { (content) }
                    }
                    svg width="0" height=(height(to - place.end)) aria-hidden="true" {}
                }
                svg width=(width(place.columns - place.column - 1)) height="0" aria-hidden="true" {}
            }
        }
    }
}

/// Where an event is drawn: its minutes, and its column among those at the same time.
struct Place<'a> {
    event: &'a ScheduleEvent,
    start: u32,
    end: u32,
    column: usize,
    columns: usize,
}

/// The column of each one, and how many there are. They come ordered by their start. Those
/// that touch, even if only through others, share the width: so none covers another.
fn side_by_side(spans: &[(u32, u32)]) -> Vec<(usize, usize)> {
    let mut all = Vec::new();
    // When the last one of each column ends, in the current group.
    let mut ends: Vec<u32> = Vec::new();
    let mut group = 0;
    for (i, (start, end)) in spans.iter().enumerate() {
        if ends.iter().all(|end| end <= start) {
            close_group(&mut all[group..], ends.len());
            ends.clear();
            group = i;
        }
        let column = ends.iter().position(|end| end <= start);
        let column = column.unwrap_or(ends.len());
        if column == ends.len() {
            ends.push(*end);
        } else {
            ends[column] = *end;
        }
        all.push((column, 0));
    }
    close_group(&mut all[group..], ends.len());
    all
}

fn close_group(group: &mut [(usize, usize)], columns: usize) {
    for place in group {
        place.1 = columns;
    }
}

fn percent(part: f64, whole: f64) -> String {
    format!("{:.2}%", part * 100.0 / whole)
}

/// Tasks over time, with a line for today. The scale goes by days, weeks or months,
/// depending on how long it all is. The dates of each task appear on hover, and screen
/// readers read them.
#[derive(Clone, Debug)]
pub struct Gantt {
    label: String,
    tasks: Vec<Task>,
    today: Option<i64>,
    today_text: String,
    months: [String; 12],
    empty: String,
}

#[derive(Clone, Debug)]
struct Task {
    name: String,
    first: i64,
    last: i64,
    progress: Option<u8>,
}

impl Gantt {
    /// `label` says what it shows, for screen readers.
    pub fn new(label: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            tasks: Vec::new(),
            today: None,
            today_text: say("Today", "Hoy").into(),
            months: say(
                [
                    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov",
                    "Dec",
                ],
                [
                    "ene", "feb", "mar", "abr", "may", "jun", "jul", "ago", "sep", "oct", "nov",
                    "dic",
                ],
            )
            .map(Into::into),
            empty: say("There are no tasks.", "No hay tareas.").into(),
        }
    }
    /// Adds one below, with its first and last days, both included, and how much of it is
    /// done, from 0 to 100. The dates can be a `NaiveDate` of chrono, or a text such as
    /// `2026-12-22`: a task with anything else is ignored. If they come the other way
    /// around, they are swapped.
    pub fn task(
        mut self,
        name: impl Into<String>,
        first: impl Display,
        last: impl Display,
        progress: Option<u8>,
    ) -> Self {
        if let (Some(first), Some(last)) = (parse(first), parse(last)) {
            self.tasks.push(Task {
                name: name.into(),
                first: first.min(last),
                last: first.max(last),
                progress: progress.map(|done| done.min(100)),
            });
        }
        self
    }
    /// Draws a line on that day, if the tasks reach it. Dates are as in [`Gantt::task`].
    pub fn today(mut self, date: impl Display) -> Self {
        self.today = parse(date);
        self
    }
    /// What the line of today says.
    pub fn today_text(mut self, text: impl Into<String>) -> Self {
        self.today_text = text.into();
        self
    }
    /// Short names, starting with January.
    pub fn months<T: Into<String>>(mut self, names: [T; 12]) -> Self {
        self.months = names.map(Into::into);
        self
    }
    /// What it says without tasks.
    pub fn empty_text(mut self, text: impl Into<String>) -> Self {
        self.empty = text.into();
        self
    }

    pub(super) fn html(&self) -> Html {
        let first = self.tasks.iter().map(|task| task.first).min();
        let last = self.tasks.iter().map(|task| task.last).max();
        let (Some(first), Some(last)) = (first, last) else {
            return html! { p.muted { (self.empty) } };
        };
        let scale = Scale::new(first, last);
        let ticks = &scale.ticks;
        let today = self.today.filter(|day| (ticks[0]..scale.end).contains(day));
        // In the middle of the day.
        let now = today.map(|day| scale.share(day as f64 + 0.5));
        let width = ticks.len() * if scale.unit == Unit::Day { 2 } else { 3 };
        // The line of today has its text below the dates.
        let height = if today.is_some() { "4.2em" } else { "2.8em" };
        html! {
            // It scrolls, so the keyboard has to be able to reach it.
            div.gantt role="group" aria-label=(self.label) tabindex="0" {
                svg.lines aria-hidden="true" {
                    @for day in ticks { @let x = scale.x(*day); line x1=(x) x2=(x) y2="100%" {} }
                }
                div.dates {
                    span.name {
                        @if let Some(day) = today { span.unseen { (self.today_text) ": " (self.date(day)) } }
                    }
                    svg width={ (width) "em" } height=(height) aria-hidden="true" {
                        @for (day, (above, below)) in ticks.iter().zip(self.names(&scale)) {
                            @let x = scale.x(*day);
                            @if let Some(above) = above { text x=(x) dx=".3em" y="1.1em" { (above) } }
                            text x=(x) dx=".3em" y="2.4em" { (below) }
                        }
                        @if let Some(now) = now {
                            // On the side of the line that has room.
                            @let (anchor, dx) = if now > 0.8 { ("end", "-.4em") } else { ("start", ".4em") };
                            text.now x=(percent(now, 1.0)) dx=(dx) y="3.8em" text-anchor=(anchor) { (self.today_text) }
                        }
                    }
                }
                ul { @for task in &self.tasks { (self.row(task, &scale)) } }
                @if let Some(now) = now {
                    @let x = percent(now, 1.0);
                    svg.today aria-hidden="true" { line x1=(x) x2=(x) y1="2.8em" y2="100%" {} }
                }
            }
        }
    }

    fn row(&self, task: &Task, scale: &Scale) -> Html {
        let mut text = self.date(task.first);
        if task.last > task.first {
            text = format!("{text} – {}", self.date(task.last));
        }
        if let Some(done) = task.progress {
            text = format!("{text}, {done}%");
        }
        let start = scale.share(task.first as f64);
        let width = scale.share(task.last as f64 + 1.0) - start;
        let done = width * f64::from(task.progress.unwrap_or(100)) / 100.0;
        let x = percent(start, 1.0);
        html! {
            li {
                span.name { (task.name) span.unseen { ": " (text) } }
                svg aria-hidden="true" {
                    title { (task.name) ": " (text) }
                    // The whole row answers: a day can be very narrow.
                    rect.row-area width="100%" height="100%" {}
                    rect.whole x=(x) y="20%" width=(percent(width, 1.0)) height="60%" {}
                    @if done > 0.0 { rect.done x=(x) y="20%" width=(percent(done, 1.0)) height="60%" {} }
                }
            }
        }
    }

    fn date(&self, day: i64) -> String {
        let (year, month, day) = date(day);
        format!("{day} {} {year}", self.months[month as usize - 1])
    }

    /// Of each mark: what goes below, and above it the month or the year, only where it
    /// changes and has room until the next one.
    fn names(&self, scale: &Scale) -> Vec<(Option<String>, String)> {
        let names = scale.ticks.iter().map(|tick| {
            let (year, month, day) = date(*tick);
            let month = &self.months[month as usize - 1];
            match scale.unit {
                Unit::Day => (format!("{month} {year}"), day.to_string()),
                Unit::Month => (year.to_string(), month.clone()),
                Unit::Year => (String::new(), year.to_string()),
            }
        });
        let names: Vec<_> = names.collect();
        let room = if scale.unit == Unit::Day { 3 } else { 1 };
        let above = |i: usize| {
            let name = &names[i].0;
            let changes = i == 0 || names[i - 1].0 != *name;
            let same = names[i..].iter().take_while(|(other, _)| other == name);
            (!name.is_empty() && changes && same.count() >= room).then(|| name.clone())
        };
        (0..names.len())
            .map(|i| (above(i), names[i].1.clone()))
            .collect()
    }
}

/// What the names of the marks say.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Unit {
    Day,
    Month,
    Year,
}

/// The days with a mark, and the one after the last that is drawn.
struct Scale {
    ticks: Vec<i64>,
    end: i64,
    unit: Unit,
}

impl Scale {
    fn new(first: i64, last: i64) -> Self {
        let end = last + 1;
        match end - first {
            // At least a week, so that a single day doesn't fill it all.
            0..=31 => Self::days(first, end.max(first + 7), 1),
            32..=182 => {
                // Weeks start on Monday, and day 0 was a Wednesday.
                let start = first - (first + 2).rem_euclid(7);
                Self::days(start, start + (end - start + 6) / 7 * 7, 7)
            }
            _ => Self::months(first, last),
        }
    }

    fn days(start: i64, end: i64, step: usize) -> Self {
        Self {
            ticks: (start..end).step_by(step).collect(),
            end,
            unit: Unit::Day,
        }
    }

    /// After three years, one mark for several months, so that there are never too many.
    fn months(first: i64, last: i64) -> Self {
        let month = |day| {
            let (year, month, _) = date(day);
            year * 12 + month - 1
        };
        let (first, end) = (month(first), month(last) + 1);
        let steps = [1, 3, 12, 60, 120, 600, 1200, 12_000];
        let step = steps.into_iter().find(|step| (end - first) / step <= 36);
        let step = step.unwrap_or(120_000);
        let start = first.div_euclid(step);
        let end = (end + step - 1).div_euclid(step);
        let day = |n: i64| {
            let month = n * step;
            number(month.div_euclid(12), month.rem_euclid(12) + 1, 1)
        };
        Self {
            ticks: (start..end).map(day).collect(),
            end: day(end),
            unit: if step < 12 { Unit::Month } else { Unit::Year },
        }
    }

    /// Where a moment is, from 0 to 1.
    fn share(&self, day: f64) -> f64 {
        let start = self.ticks[0] as f64;
        (day - start) / (self.end as f64 - start)
    }

    fn x(&self, day: i64) -> String {
        percent(self.share(day as f64), 1.0)
    }
}

/// The number of a day written as `2026-12-22`, which is also how chrono writes its dates.
fn parse(text: impl Display) -> Option<i64> {
    let text = text.to_string();
    // From the end, since a year can have a sign.
    let mut parts = text.rsplitn(3, '-').map(|part| part.parse::<i64>().ok());
    let (day, month, year) = (parts.next()??, parts.next()??, parts.next()??);
    let years = -999_999..=999_999;
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) || !years.contains(&year) {
        return None;
    }
    let found = number(year, month, day);
    // February 30 would be another day.
    (date(found) == (year, month, day)).then_some(found)
}

/// Days since March 1 of the year 0. Starting in March leaves February 29 at the end.
fn number(year: i64, month: i64, day: i64) -> i64 {
    let year = if month < 3 { year - 1 } else { year };
    let leaps = year.div_euclid(4) - year.div_euclid(100) + year.div_euclid(400);
    year * 365 + leaps + (153 * ((month + 9) % 12) + 2) / 5 + day - 1
}

/// Year, month and day of a number: the opposite of [`number`].
fn date(number: i64) -> (i64, i64, i64) {
    // Every 400 years, the calendar repeats.
    let (era, day) = (number.div_euclid(146_097), number.rem_euclid(146_097));
    let year = (day - day / 1460 + day / 36_524 - day / 146_096) / 365;
    let day = day - (365 * year + year / 4 - year / 100);
    let month = (5 * day + 2) / 153;
    let day = day - (153 * month + 2) / 5 + 1;
    let year = era * 400 + year;
    if month < 10 {
        (year, month + 3, day)
    } else {
        (year + 1, month - 9, day)
    }
}

/// A number within a range, on a half circle, such as how full a disk is. With limits, its
/// tone changes from each one on, and a text says it.
#[derive(Clone, Debug)]
pub struct Gauge {
    label: String,
    value: f64,
    range: (f64, f64),
    unit: String,
    warning: Option<f64>,
    danger: Option<f64>,
    texts: [String; 3],
}

impl Gauge {
    /// `label` says what it shows, and goes below. The number is shown with up to two
    /// decimals, even outside of the range.
    pub fn new(label: impl Into<String>, value: impl Into<f64>) -> Self {
        Self {
            label: label.into(),
            value: value.into(),
            range: (0.0, 100.0),
            unit: String::new(),
            warning: None,
            danger: None,
            texts: [
                say("Normal", "Normal"),
                say("High", "Alto"),
                say("Critical", "Crítico"),
            ]
            .map(Into::into),
        }
    }
    /// By default, from 0 to 100.
    pub fn range(mut self, from: impl Into<f64>, to: impl Into<f64>) -> Self {
        self.range = (from.into(), to.into());
        self
    }
    /// What goes right after the number, such as "%" or " GB".
    pub fn unit(mut self, text: impl Into<String>) -> Self {
        self.unit = text.into();
        self
    }
    pub fn warning_from(mut self, value: impl Into<f64>) -> Self {
        self.warning = Some(value.into());
        self
    }
    pub fn danger_from(mut self, value: impl Into<f64>) -> Self {
        self.danger = Some(value.into());
        self
    }
    /// What it says before the limits, from the one of warning and from the one of danger.
    pub fn texts(
        mut self,
        normal: impl Into<String>,
        warning: impl Into<String>,
        danger: impl Into<String>,
    ) -> Self {
        self.texts = [normal.into(), warning.into(), danger.into()];
        self
    }

    /// The tone, and the text if there are limits.
    fn state(&self) -> (Tone, Option<&str>) {
        let over = |limit: Option<f64>| limit.is_some_and(|limit| self.value >= limit);
        let [normal, warning, danger] = &self.texts;
        if self.value.is_nan() || (self.warning.is_none() && self.danger.is_none()) {
            (Tone::Primary, None)
        } else if over(self.danger) {
            (Tone::Danger, Some(danger))
        } else if over(self.warning) {
            (Tone::Warning, Some(warning))
        } else {
            (Tone::Success, Some(normal))
        }
    }

    /// Where a number is in the range, from 0 to 1.
    fn share(&self, value: f64) -> f64 {
        let (from, to) = self.range;
        let share = (value - from) / (to - from);
        // From dividing 0 by 0.
        if share.is_nan() {
            0.0
        } else {
            share.clamp(0.0, 1.0)
        }
    }

    pub(super) fn html(&self) -> Html {
        let (from, to) = self.range;
        let (tone, state) = self.state();
        let number = if self.value.is_nan() {
            "–".into()
        } else {
            decimal(decimals(self.value)) + &self.unit
        };
        let text = match state {
            Some(state) => format!("{number}, {state}"),
            None => number.clone(),
        };
        // A meter can't be outside of its range: the text says the real number.
        let now = self.value.max(from.min(to)).min(from.max(to));
        let share = self.share(self.value);
        let limits = [self.warning, self.danger].into_iter().flatten();
        let limits = limits
            .map(|limit| self.share(limit))
            .filter(|share| *share > 0.0 && *share < 1.0);
        // The longest numbers are smaller, to fit inside.
        let size = (100.0 / number.chars().count() as f64).min(20.0);
        html! {
            div class={ "gauge " (tone.class()) } role="meter" aria-label=(self.label) aria-valuetext=(text)
                aria-valuemin=(decimals(from.min(to))) aria-valuemax=(decimals(from.max(to))) aria-valuenow=(decimals(now))
            {
                svg viewBox="0 0 100 62" aria-hidden="true" {
                    path.whole d={ "M" (at(0.0, 42.0)) "A42 42 0 0 1 " (at(1.0, 42.0)) } {}
                    @if share > 0.0 { path.value d={ "M" (at(0.0, 42.0)) "A42 42 0 0 1 " (at(share, 42.0)) } {} }
                    @for limit in limits { path.limit d={ "M" (at(limit, 34.0)) "L" (at(limit, 50.0)) } {} }
                    text.number-text x="50" y="42" font-size=(format!("{size:.1}")) { (number) }
                    text x="1" y="59" font-size="7" { (decimal(decimals(from))) }
                    text.to x="99" y="59" font-size="7" { (decimal(decimals(to))) }
                }
                p { (self.label) }
                @if let Some(state) = state { p { (StatusDot::new(state, tone).html()) } }
            }
        }
    }
}

/// The point of the half circle at that part of the way, from 0 on the left to 1.
fn at(share: f64, radius: f64) -> String {
    let (sin, cos) = (share * PI).sin_cos();
    format!("{:.3} {:.3}", 50.0 - radius * cos, 50.0 - radius * sin)
}

/// With up to two decimals, and none if they are 0.
fn decimals(value: f64) -> String {
    let text = format!("{value:.2}");
    match text.trim_end_matches('0').trim_end_matches('.') {
        "-0" => "0".into(),
        text => text.into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn puts_side_by_side_only_what_touches() {
        for (spans, expected) in [
            (vec![], vec![]),
            (vec![(0, 60)], vec![(0, 1)]),
            // One ends when the next one starts.
            (vec![(0, 60), (60, 90)], vec![(0, 1), (0, 1)]),
            (vec![(0, 60), (0, 60)], vec![(0, 2), (1, 2)]),
            // The third fits below the second, and shares the width because of the first.
            (
                vec![(0, 100), (10, 20), (30, 40)],
                vec![(0, 2), (1, 2), (1, 2)],
            ),
            // A chain: the first and the last don't touch.
            (
                vec![(0, 50), (40, 90), (80, 120)],
                vec![(0, 2), (1, 2), (0, 2)],
            ),
            // Each group has its own columns.
            (
                vec![(0, 30), (0, 30), (0, 30), (30, 60), (40, 60), (60, 70)],
                vec![(0, 3), (1, 3), (2, 3), (0, 2), (1, 2), (0, 1)],
            ),
        ] {
            assert_eq!(side_by_side(&spans), expected, "{spans:?}");
        }
    }

    #[test]
    fn no_event_covers_another() {
        // Many sets of events, always the same ones.
        let mut seed = 7u32;
        let mut random = |below: u32| {
            seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            (seed >> 16) % below
        };
        for round in 0..300 {
            let mut schedule = Schedule::new("", ["Mon"]).hours(8, 18);
            for _ in 0..random(25) {
                let start = random(1440);
                let event = ScheduleEvent::new(0, start, start + random(300), "");
                schedule = schedule.event(event);
            }
            let places = schedule.day(0);
            assert_eq!(places.len(), schedule.events.len());
            for (i, a) in places.iter().enumerate() {
                assert!(a.column < a.columns && a.start + SHORTEST <= a.end);
                assert!(a.start >= 8 * 60 && a.end <= 18 * 60);
                for b in &places[i + 1..] {
                    if a.start < b.end && b.start < a.end {
                        assert_eq!(a.columns, b.columns, "{round}");
                        assert_ne!(a.column, b.column, "{round}");
                    }
                }
            }
        }
    }

    #[test]
    fn cuts_events_and_says_their_time() {
        let schedule = Schedule::new("Week", ["Mon", "Tue"]).hours(8, 18);
        let visible = |start, end| schedule.visible(&ScheduleEvent::new(0, start, end, ""));
        assert_eq!(visible(540, 600), (540, 600));
        assert_eq!(visible(420, 600), (480, 600));
        assert_eq!(visible(1020, 1500), (1020, 1080));
        // Outside of it all, or too short, or backwards.
        assert_eq!(visible(0, 60), (480, 510));
        assert_eq!(visible(1200, 1300), (1050, 1080));
        assert_eq!(visible(540, 541), (540, 570));
        assert_eq!(visible(540, 0), (540, 570));
        assert_eq!(visible(u32::MAX, u32::MAX), (1050, 1080));
        assert_eq!(ScheduleEvent::new(0, 540, 0, "").time(), "09:00");
        assert_eq!(ScheduleEvent::new(0, 1380, 1500, "").time(), "23:00–01:00");
        assert_eq!(ScheduleEvent::new(0, 0, 1440, "").time(), "00:00–24:00");
    }

    #[test]
    fn draws_the_events_of_each_day() {
        let empty = Schedule::new("Week", ["Mon", "Tue"]).hours(8, 18);
        let html = empty.html().into_string();
        assert!(html.contains("There is nothing these days.") && !html.contains("<ol>"));
        assert_eq!(html.matches("class=\"free\"").count(), 2);
        let schedule = empty
            .event(ScheduleEvent::new(1, 660, 720, "Later"))
            .event(
                ScheduleEvent::new(1, 420, 540, "<b>Early</b>")
                    .link("/e?a=1&b=2")
                    .tone(Tone::Danger),
            )
            .event(ScheduleEvent::new(2, 660, 720, "Never"));
        let html = schedule.html().into_string();
        assert!(!html.contains("Never") && !html.contains("There is nothing"));
        assert!(html.contains("<a class=\"event danger\" href=\"/e?a=1&amp;b=2\"><span class=\"time\">07:00–09:00</span> &lt;b&gt;Early"));
        assert!(html.contains("<div class=\"event primary\""));
        assert!(html.find("Early") < html.find("Later"));
        // From 11 to 12 of 8 to 18.
        assert!(html.contains("height=\"30.00%\"") && html.contains("height=\"60.00%\""));
        assert!(!html.contains("style="));
        // Hours that can't be.
        for (from, to, expected) in [(9, 9, (9, 10)), (50, 90, (23, 24)), (10, 2, (10, 11))] {
            assert_eq!(Schedule::new("", ["Mon"]).hours(from, to).hours, expected);
        }
        assert_eq!(Schedule::new("", ["Mon"; 9]).days.len(), 7);
        let none = Schedule::new("", [""; 0]).event(ScheduleEvent::new(0, 0, 0, "Never"));
        assert!(!none.html().into_string().contains("Never"));
    }

    #[test]
    fn numbers_the_days() {
        let mut expected = number(-401, 1, 1);
        for (year, month) in (-401..2401).flat_map(|y| (1..=12).map(move |m| (y, m))) {
            let days = match month {
                2 if year % 4 == 0 && (year % 100 != 0 || year % 400 == 0) => 29,
                2 => 28,
                4 | 6 | 9 | 11 => 30,
                _ => 31,
            };
            for day in [1, days] {
                assert_eq!(number(year, month, day), expected + day - 1);
                assert_eq!(date(expected + day - 1), (year, month, day));
            }
            expected += days;
        }
        assert_eq!(parse("2026-12-22"), Some(number(2026, 12, 22)));
        assert_eq!(parse("-0005-01-02"), Some(number(-5, 1, 2)));
        assert_eq!(parse("+262142-12-31"), Some(number(262_142, 12, 31)));
        for wrong in ["", "2026-02-30", "2026-13-01", "2026-1", "x-01-01", "--"] {
            assert_eq!(parse(wrong), None, "{wrong}");
        }
        assert_eq!(parse("2026-12-22 10:00:00"), None);
        assert_eq!(parse(format!("{}-01-01", i64::MIN)), None);
    }

    fn scale(first: &str, last: &str) -> (Unit, usize, String, String) {
        let (first, last) = (parse(first).unwrap(), parse(last).unwrap());
        let scale = Scale::new(first, last);
        assert!(scale.ticks[0] <= first && scale.end > last);
        let text = |day| {
            let (year, month, day) = date(day);
            format!("{year}-{month}-{day}")
        };
        let ends = (text(scale.ticks[0]), text(scale.end));
        (scale.unit, scale.ticks.len(), ends.0, ends.1)
    }

    #[test]
    fn chooses_the_scale() {
        for (first, last, unit, ticks, start, end) in [
            // A single day still has a week.
            (
                "2026-12-30",
                "2026-12-30",
                Unit::Day,
                7,
                "2026-12-30",
                "2027-1-6",
            ),
            (
                "2026-12-01",
                "2026-12-31",
                Unit::Day,
                31,
                "2026-12-1",
                "2027-1-1",
            ),
            // By weeks, from a Monday to another.
            (
                "2026-12-01",
                "2027-01-01",
                Unit::Day,
                5,
                "2026-11-30",
                "2027-1-4",
            ),
            (
                "2026-11-15",
                "2027-08-02",
                Unit::Month,
                10,
                "2026-11-1",
                "2027-9-1",
            ),
            (
                "2020-02-15",
                "2026-12-31",
                Unit::Month,
                28,
                "2020-1-1",
                "2027-1-1",
            ),
            (
                "2001-02-15",
                "2026-12-31",
                Unit::Year,
                26,
                "2001-1-1",
                "2027-1-1",
            ),
            (
                "-0003-02-15",
                "0010-12-31",
                Unit::Year,
                14,
                "-3-1-1",
                "11-1-1",
            ),
        ] {
            let expected = (unit, ticks, start.to_string(), end.to_string());
            assert_eq!(scale(first, last), expected, "{first} {last}");
        }
        assert!(scale("-262143-01-01", "+262142-12-31").1 < 60);
    }

    #[test]
    fn draws_the_tasks() {
        let empty = Gantt::new("Plan").today("2026-12-22");
        let html = empty.html().into_string();
        assert_eq!(html, "<p class=\"muted\">There are no tasks.</p>");
        let wrong = empty.clone().task("Never", "soon", "2026-12-22", None);
        assert!(wrong.html().into_string().contains("There are no tasks."));
        let gantt = empty
            .task("<One day>", "2026-12-20", "2026-12-20", None)
            // Backwards, and more than done.
            .task("Swapped", "2026-12-29", "2026-12-25", Some(200))
            .task("Half", "2026-12-20", "2026-12-29", Some(50))
            .task("New", "2026-12-20", "2026-12-21", Some(0));
        let html = gantt.html().into_string();
        assert!(html.contains("<title>&lt;One day&gt;: 20 Dec 2026</title>"));
        assert!(html.contains("Swapped: 25 Dec 2026 – 29 Dec 2026, 100%"));
        assert!(
            html.contains("class=\"whole\" x=\"0.00%\" y=\"20%\" width=\"10.00%\" height=\"60%\"")
        );
        assert!(
            html.contains("class=\"done\" x=\"50.00%\" y=\"20%\" width=\"50.00%\" height=\"60%\"")
        );
        assert!(
            html.contains("class=\"done\" x=\"0.00%\" y=\"20%\" width=\"50.00%\" height=\"60%\"")
        );
        assert!(html.contains("New: 20 Dec 2026 – 21 Dec 2026, 0%"));
        assert_eq!(html.matches("class=\"done\"").count(), 3);
        // Today, in the middle of its day.
        assert!(html.contains("Today: 22 Dec 2026") && html.contains("x1=\"25.00%\""));
        assert!(!html.contains("style=") && !html.contains("NaN"));
        let html = gantt.today("2027-12-22").html().into_string();
        assert!(!html.contains("Today") && !html.contains("class=\"today\""));
    }

    #[test]
    fn names_the_months_where_they_fit() {
        let gantt = Gantt::new("Plan");
        let above = |first: &str, last: &str| {
            let scale = Scale::new(parse(first).unwrap(), parse(last).unwrap());
            let names = gantt.names(&scale).into_iter().enumerate();
            let names = names.filter_map(|(i, (above, _))| Some(format!("{i} {}", above?)));
            names.collect::<Vec<_>>().join(", ")
        };
        assert_eq!(above("2026-12-01", "2026-12-20"), "0 Dec 2026");
        // The end of November has no room.
        assert_eq!(above("2026-11-30", "2026-12-05"), "1 Dec 2026");
        assert_eq!(above("2026-11-28", "2026-12-05"), "0 Nov 2026, 3 Dec 2026");
        assert_eq!(above("2026-12-05", "2027-08-05"), "0 2026, 1 2027");
        assert_eq!(above("2001-12-05", "2027-08-05"), "");
    }

    #[test]
    fn changes_tone_at_the_limits() {
        let state = |value: f64| {
            let gauge = Gauge::new("Disk", value).warning_from(70).danger_from(90);
            let (tone, text) = gauge.state();
            (tone, text.unwrap_or_default().to_string())
        };
        for (value, tone, text) in [
            (-5.0, Tone::Success, "Normal"),
            (69.9, Tone::Success, "Normal"),
            (70.0, Tone::Warning, "High"),
            (90.0, Tone::Danger, "Critical"),
            (f64::INFINITY, Tone::Danger, "Critical"),
            (f64::NAN, Tone::Primary, ""),
        ] {
            assert_eq!(state(value), (tone, text.to_string()), "{value}");
        }
        assert_eq!(Gauge::new("Disk", 95).state(), (Tone::Primary, None));
        let only = Gauge::new("Disk", 95).danger_from(90);
        assert_eq!(only.state().0, Tone::Danger);
    }

    #[test]
    fn keeps_the_meter_within_its_range() {
        let html = |gauge: Gauge| gauge.html().into_string();
        let over = html(
            Gauge::new("<Disk>", 120)
                .unit("%")
                .warning_from(70)
                .danger_from(90),
        );
        assert!(
            over.contains("aria-valuenow=\"100\"") && over.contains("aria-label=\"&lt;Disk&gt;\"")
        );
        assert!(over.contains("aria-valuetext=\"120%, Critical\"") && over.contains(">120%<"));
        assert!(over.contains("class=\"value\" d=\"M8.000 50.000A42 42 0 0 1 92.000 50.000\""));
        assert_eq!(over.matches("class=\"limit\"").count(), 2);
        let under = html(Gauge::new("", -7.5).range(-5, 5).warning_from(5));
        assert!(under.contains("aria-valuenow=\"-5\"") && under.contains(">-7.5<"));
        assert!(!under.contains("class=\"value\"") && !under.contains("class=\"limit\""));
        let half = html(Gauge::new("", 50));
        assert!(half.contains("A42 42 0 0 1 50.000 8.000") && !half.contains("status-dot"));
        for gauge in [
            Gauge::new("", f64::NAN),
            Gauge::new("", 5).range(5, 5),
            Gauge::new("", 0).range(0, 0).warning_from(0),
            Gauge::new("", 5).range(10, 0),
            Gauge::new("", f64::MAX),
        ] {
            assert!(!html(gauge).contains("NaN"));
        }
        for (value, text) in [
            (0.0, "0"),
            (-0.001, "0"),
            (100.0, "100"),
            (100.0 / 3.0, "33.33"),
        ] {
            assert_eq!(decimals(value), text);
        }
    }
}
