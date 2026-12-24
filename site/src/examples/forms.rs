use zingy::prelude::*;

pub fn hx_form() -> Html {
    // If something is wrong, "/messages" answers 422 with the same form and its errors.
    let fields = html! {
        (Field::new("name", "Name").required())
        (TextArea::new("text", "Message").max_length(200))
    };
    let hx = Hx::post("/messages").target("this").swap("outerHTML");
    HxForm::new(hx, fields)
        .save_text("Send")
        .without_cancel()
        .to_html()
}

pub fn wizard() -> Html {
    let steps = Wizard::new()
        .step(
            "What",
            Field::new("name", "Name of the party").required().to_html(),
        )
        .step("When", DateTimeField::new("starts", "It starts").to_html())
        .step("Anything else", TextArea::new("notes", "Notes").to_html());
    HxForm::new(Hx::post("/parties").swap("none"), steps.to_html())
        .without_cancel()
        .to_html()
}

pub fn repeated_fields() -> Html {
    let lines = [("Laptop", 2), ("Mouse", 5)];
    RepeatedFields::new("lines", "Products", lines, |row, (product, quantity)| {
        html! {
            (Field::new("product", "Product").id(format!("{row}-product")).value(product))
            (Field::new("quantity", "Quantity").id(format!("{row}-quantity")).value(quantity.to_string()))
        }
    })
    .minimum(1)
    .maximum(5)
    .to_html()
}

pub fn editable_table() -> Html {
    let products = [
        (11, "Office chair", 45),
        (12, "Standing desk", 320),
        (13, "Desk lamp", 9),
    ];
    let table = EditableTable::new("prices", "Prices", "Product").number("price", "Price");
    let table = products
        .into_iter()
        .fold(table, |table, (id, name, price)| {
            table.row(EditableRow::new(id, name).value("price", price))
        });
    // It only sends the rows with some change.
    HxForm::new(Hx::post("/prices").swap("none"), table.to_html())
        .without_cancel()
        .to_html()
}
