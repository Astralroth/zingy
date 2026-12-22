//! Interface components. Create them with `new`, adjust them by chaining
//! methods and insert them in `html!` with `(component)`.

mod basics;
mod forms;
mod lists;

pub use basics::{Alert, Badge, Button, Card, LocalTime, Modal, Tabs, Tone};
pub use forms::{Checkbox, Field, FileField, HxForm, SearchBox, Select, TextArea};
pub use lists::{Pagination, Table};

/// Lets each component be inserted in `html!` with `(component)`.
macro_rules! insertable {
    ($($component:ty),* $(,)?) => {$(
        impl maud::ToHtml for $component {
            fn append_html_to(&self, output: &mut maud::Output) {
                output.push(self.html());
            }
        }
    )*};
}

insertable!(
    Alert, Badge, Button, Card, Checkbox, Field, FileField, HxForm, LocalTime, Modal, Pagination,
    SearchBox, Select, Table, Tabs, TextArea,
);
