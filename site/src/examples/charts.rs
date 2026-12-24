use zingy::prelude::*;

pub fn key_figures() -> Html {
    KeyFigures::new("against November")
        .figure(
            KeyFigure::new("Sales", "$ 48,200")
                .change(12.5, "%", GoodWhen::Up)
                .line(Sparkline::new("Sales by month", [31, 35, 33, 40, 43, 48]))
                .target("Target: $ 60,000", 48_200, 60_000),
        )
        .figure(
            KeyFigure::new("Complaints", 17)
                .change(4, "", GoodWhen::Down)
                .line(Sparkline::new(
                    "Complaints by month",
                    [9, 12, 8, 11, 13, 17],
                )),
        )
        .to_html()
}

pub fn stats() -> Html {
    Stats::new()
        .stat("Visits", 1280)
        .note("↑ 12% more than last month", Tone::Success)
        .link("Customers", 36, "/customers")
        .to_html()
}

pub fn progress() -> Html {
    Progress::new("Files used", 7, 20).to_html()
}

pub fn steps() -> Html {
    // From 0. With 3, the three of them are done.
    Steps::new(["Order", "Payment", "Delivery"], 1).to_html()
}

pub fn gauge() -> Html {
    html! {
        div.row {
            (Gauge::new("Memory", 45).unit("%").warning_from(70).danger_from(90))
            (Gauge::new("Disk", 78.5).unit("%").warning_from(70).danger_from(90))
        }
    }
}

pub fn bars() -> Html {
    Bars::new()
        .bar("North", 42)
        .bar("Center", 17)
        .link("South", 8, "/orders?area=south")
        .to_html()
}

pub fn columns() -> Html {
    Columns::new("Orders by month")
        .column("Sep", 12)
        .column("Oct", 31)
        .column("Nov", 19)
        .column("Dec", 24)
        .to_html()
}

pub fn line_chart() -> Html {
    let visits = [40, 52, 47, 65, 71, 58, 80, 92, 85, 104];
    let chart = LineChart::new("Visits in December");
    (1..)
        .zip(visits)
        .fold(chart, |chart, (day, visits)| {
            chart.point(format!("Dec {day}"), visits)
        })
        .to_html()
}

pub fn sparkline() -> Html {
    Table::new(["Product", "Last weeks"])
        .row([
            html! { "Laptops" },
            Sparkline::new("Laptops sold", [4, 6, 5, 9, 8, 12, 11, 15]).to_html(),
        ])
        .row([
            html! { "Screens" },
            Sparkline::new("Screens sold", [9, 9, 7, 8, 4, 5, 2, 3]).to_html(),
        ])
        .to_html()
}

pub fn donut() -> Html {
    Donut::new("Orders by area")
        .part("North", 42)
        .part("Center", 31)
        .part("South", 17)
        .to_html()
}

pub fn stacked_bars() -> Html {
    StackedBars::new(
        "Orders by area and state",
        ["Delivered", "On the way", "Late"],
    )
    .row("North", [24, 12, 6])
    .row("Center", [20, 11, 0])
    .row("South", [9, 5, 3])
    .to_html()
}

pub fn stacked_columns() -> Html {
    StackedColumns::new("Orders by month", ["Delivered", "Late"])
        .column("Oct", [28, 9])
        .column("Nov", [36, 6])
        .column("Dec", [31, 0])
        .to_html()
}

pub fn funnel() -> Html {
    Funnel::new("From visit to order")
        .step("Visits", 1200)
        .step("Cart", 415)
        .step("Orders", 183)
        .to_html()
}

pub fn scatter_chart() -> Html {
    ScatterChart::new("Deliveries", "Distance (km)", "Minutes")
        .group("By car")
        .point(2.5, 18.0)
        .point(7.0, 41.5)
        .point(9.2, 44.0)
        .group("By bike")
        .point(1.2, 9.0)
        .named_point("Order 118", 3.4, 21.0)
        .to_html()
}

pub fn treemap() -> Html {
    Treemap::new("Space used, in GB")
        .part("Photos", 420)
        .part("Videos", 310)
        .part("Documents", 120)
        .part("Mail", 95)
        .part("Music", 22)
        .to_html()
}

pub fn heatmap() -> Html {
    Heatmap::new("Visits by day and time", ["Morning", "Afternoon", "Night"])
        .row("Fri", [12, 30, 44])
        .row("Sat", [5, 21, 60])
        .row("Sun", [0, 9, 14])
        .to_html()
}

pub fn org_chart() -> Html {
    let people = [
        ("ana", None, "Ana Rojas", "Director"),
        ("luis", Some("ana"), "Luis Soto", "Sales"),
        ("eva", Some("ana"), "Eva Muñoz", "Systems"),
        ("nora", Some("eva"), "Nora Gil", "Support"),
    ];
    let chart = OrgChart::new("Who depends on whom");
    people
        .into_iter()
        .fold(chart, |chart, (id, boss, name, role)| {
            chart.node(OrgNode::new(id, boss, name, role).avatar())
        })
        .to_html()
}

pub fn flow() -> Html {
    Flow::new("How a purchase is approved")
        .step("Request", "Anyone says what they need.")
        .step("Review", "Their boss looks at it.")
        .condition("Approved")
        .exit("Rejected", "End")
        .step("Purchase", "The office orders it.")
        .current(1)
        .to_html()
}
