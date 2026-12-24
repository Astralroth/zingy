use zingy::prelude::*;

pub fn date_range() -> Html {
    DateRange::new("from", "to", "Holidays")
        .values("2026-12-24", "2027-01-04")
        .to_html()
}

pub fn time_range() -> Html {
    html! {
        (TimeRange::new("opens", "closes", "Opening hours").values("09:00", "18:30"))
        (TimeRange::new("starts", "ends", "Night shift").values("22:00", "06:00").overnight())
    }
}

pub fn date_time_field() -> Html {
    // Shown in the time zone of whoever is looking, and sent in UTC.
    DateTimeField::new("meeting", "Meeting")
        .value("2026-12-28T15:00Z")
        .to_html()
}

pub fn duration_field() -> Html {
    DurationField::new("hours", "minutes", "How long did it take?")
        .value(135)
        .to_html()
}

pub fn local_time() -> Html {
    html! {
        p { "Paid on " (LocalTime::new("2026-12-22T15:04:05Z")) }
        p { "Delivered on " (LocalTime::new("2026-12-24")) }
    }
}

pub fn countdown() -> Html {
    html! { p { "The offer ends in " strong { (Countdown::new("2030-01-01T00:00:00Z").over("no time")) } } }
}

pub fn calendar() -> Html {
    // "/calendar" answers with the one of another month.
    html! {
        div id="calendar" {
            (Calendar::new(2026, 12)
                .item(18, html! { a href="/orders/7" { "Order 7" } })
                .item(25, html! { "Christmas" })
                .links("#calendar", |year, month| format!("/calendar?month={year}-{month:02}")))
        }
    }
}

pub fn schedule() -> Html {
    // Minutes from midnight. Those at the same time go side by side.
    Schedule::new("This week", ["Mon 21", "Tue 22", "Wed 23"])
        .hours(8, 16)
        .event(ScheduleEvent::new(0, 9 * 60, 10 * 60 + 30, "Planning").link("/meetings/7"))
        .event(ScheduleEvent::new(0, 10 * 60, 12 * 60, "Interviews").tone(Tone::Warning))
        .event(ScheduleEvent::new(2, 13 * 60, 15 * 60, "Training").tone(Tone::Success))
        .to_html()
}

pub fn gantt() -> Html {
    Gantt::new("Move to the new office")
        .today("2026-12-22")
        .task("Find a place", "2026-12-01", "2026-12-12", Some(100))
        .task("Paint", "2026-12-14", "2026-12-26", Some(60))
        .task("Move", "2026-12-28", "2026-12-28", None)
        .to_html()
}
