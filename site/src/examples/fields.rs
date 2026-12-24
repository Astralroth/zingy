use zingy::prelude::*;

pub fn field() -> Html {
    html! {
        (Field::new("email", "Email").kind("email").value("ana@example.com").required())
        (Field::new("city", "City").hint("Any city.").suggestions(["Arica", "Iquique"]))
        (Field::new("password", "Password").kind("password").autocomplete("off"))
        (Field::new("stock", "Stock").value("abc").error(Some("Enter a number.")))
    }
}

pub fn text_area() -> Html {
    TextArea::new("notes", "Notes")
        .value("Ring the bell twice.")
        .max_length(200)
        .to_html()
}

pub fn number_field() -> Html {
    NumberField::new("copies", "Copies")
        .value(5)
        .range(1..=20)
        .unit("pages")
        .to_html()
}

pub fn money_field() -> Html {
    // In the smallest unit: 123450 cents.
    MoneyField::new("price", "Price", "USD", 2)
        .value(123450)
        .min(0)
        .to_html()
}

pub fn masked_field() -> Html {
    html! {
        (MaskedField::new("phone", "Phone", "+56 9 #### ####"))
        (MaskedField::new("code", "Product code", "@@-####").value("AB1234"))
        (MaskedField::chilean_rut("rut", "RUT"))
    }
}

pub fn code_field() -> Html {
    CodeField::new("code", "Code from your phone").to_html()
}

pub fn password_strength() -> Html {
    html! {
        // It reads the field of its same form.
        form {
            (Field::new("password", "New password").kind("password").autocomplete("off"))
            (PasswordStrength::new("password"))
        }
    }
}

pub fn tags_field() -> Html {
    TagsField::new("tag", "Labels")
        .values(["Fragile", "Office"])
        .suggestions(["Heavy", "Urgent"])
        .maximum(5)
        .to_html()
}

pub fn search_box() -> Html {
    // What "/items" answers replaces the list.
    html! {
        (SearchBox::new("/items", "#found"))
        div id="found" { p.muted { "The list goes here." } }
    }
}

pub fn inline_edit() -> Html {
    InlineEdit::new("item-7", "/items/7/name", "name", "Change the name")
        .value("Desk lamp")
        .to_html()
}

pub fn signature_field() -> Html {
    SignatureField::new("signature", "signer", "Your signature").to_html()
}
