use zingy::prelude::*;

pub fn select() -> Html {
    Select::new("area", "Area")
        .option("it", "Systems")
        .option("hr", "People")
        .value("hr")
        .to_html()
}

pub fn autocomplete() -> Html {
    // "/customers/options" receives what is typed, and answers with Options.
    html! {
        (Autocomplete::new("customer", "Customer", "/customers/options"))
        (Autocomplete::new("person", "Several people", "/customers/options").several([(7, "Ana Rojas")]))
    }
}

pub fn radio_group() -> Html {
    html! {
        (RadioGroup::new("size", "Size").option("s", "Small").option("m", "Medium").option("l", "Large").value("m"))
        (RadioGroup::new("view", "View").option("day", "Day").option("week", "Week").value("week").as_buttons())
    }
}

pub fn checkbox_group() -> Html {
    CheckboxGroup::new("day", "Days")
        .option("mon", "Monday", true)
        .option("wed", "Wednesday", false)
        .option("fri", "Friday", true)
        .to_html()
}

pub fn checkbox() -> Html {
    html! {
        (Checkbox::new("news", "Receive news").checked(true))
        (Checkbox::new("quiet", "Quiet hours").switch())
    }
}

pub fn color_choice() -> Html {
    ColorChoice::new("color", "Color of the label")
        .value("#1a5fb4")
        .color("#1a5fb4", "Blue")
        .color("#17693a", "Green")
        .color("#f0bf6a", "Sand")
        .to_html()
}

pub fn choice_grid() -> Html {
    ChoiceGrid::new(
        "can",
        "Permissions",
        [("admin", "Administrator"), ("guest", "Guest")],
    )
    .row("read", "Read")
    .row("edit", "Edit")
    .chosen([("read", "admin"), ("edit", "admin"), ("read", "guest")])
    .disabled([("read", "admin")])
    .to_html()
}

pub fn transfer_list() -> Html {
    TransferList::new("member", "Members of the team")
        .option(1, "Ana Rojas", true)
        .option(2, "Luis Soto", false)
        .option(3, "Eva Díaz", false)
        .to_html()
}

pub fn sortable_list() -> Html {
    SortableList::new("step", "Steps of an order")
        .item(1, "Ask for prices")
        .item(2, "Approve the expense")
        .item(3, "Order it")
        .to_html()
}

pub fn slider() -> Html {
    Slider::new("volume", "Volume", 0..=100)
        .value(40)
        .step(5)
        .unit("%")
        .to_html()
}

pub fn rating() -> Html {
    Rating::new("stars", "How was it?").value(4).to_html()
}

pub fn file_field() -> Html {
    FileField::new("document", "Document")
        .drop_area("Choose it or drop it here.")
        .to_html()
}
