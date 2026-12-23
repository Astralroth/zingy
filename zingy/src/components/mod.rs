//! Interface components. Create them with `new`, adjust them by chaining
//! methods and insert them in `html!` with `(component)`.

mod amounts;
mod autocomplete;
mod basics;
mod board;
mod calendar;
mod charts;
mod choosing;
mod content;
mod diagrams;
mod diff;
mod display;
mod entries;
mod exploring;
mod forms;
mod grids;
mod guidance;
mod guided;
mod heatmap;
mod inputs;
mod line_chart;
mod lists;
mod more_charts;
mod navigation;
mod people;
mod planning;
mod showing;
mod structure;
mod text;
mod typing;
mod wayfinding;
mod working;
mod writing;

pub use amounts::{ColorChoice, MoneyField, TimeRange};
pub use autocomplete::{Autocomplete, Options};
pub use basics::{
    Alert, Badge, Button, Card, CopyText, LocalTime, Modal, PictureLink, Tabs, ThemeButton, Tone,
};
pub use board::Board;
pub use calendar::Calendar;
pub use charts::{Donut, Sparkline, StackedBars};
pub use choosing::{ChoiceGrid, SortableList, TransferList};
pub use content::{CodeBlock, Conversation, Gallery, Message};
pub use diagrams::{Flow, OrgChart, OrgNode, Treemap};
pub use diff::Diff;
pub use display::{
    Avatar, Bars, Columns, DescriptionList, EmptyState, Progress, Stats, Steps, Timeline,
};
pub use entries::{CodeField, DurationField, RepeatedFields};
pub use exploring::{
    ComparedValue, Comparison, EditableRow, EditableTable, EditedRow, Facet, Facets,
};
pub use forms::{
    Checkbox, CheckboxGroup, Field, FileField, HxForm, RadioGroup, SearchBox, Select, TextArea,
};
pub use grids::{GoodWhen, KeyFigure, KeyFigures, PivotTable, TreeRow, TreeTable};
pub use guidance::{Checklist, Notice, NotificationBell, Tour};
pub use guided::{DateTimeField, PasswordStrength, Wizard};
pub use heatmap::Heatmap;
pub use inputs::{DateRange, InlineEdit, NumberField, Rating, Slider};
pub use line_chart::LineChart;
pub use lists::{ActiveFilters, LoadMore, Pagination, Selection, Table};
pub use more_charts::{Funnel, ScatterChart, StackedColumns};
pub use navigation::{Breadcrumbs, Details, Help, Lazy, Menu, PageIndex, Tree};
pub use people::{AvatarGroup, Countdown, PersonCard, StatusDot};
pub use planning::{Gantt, Gauge, Schedule, ScheduleEvent};
pub use showing::{BeforeAfter, Carousel, PrintSheet};
pub use structure::{Accordion, Banner, SideNav, SplitView};
pub use text::LinkedText;
pub use typing::{MaskedField, SignatureField, TagsField};
pub use wayfinding::{BackToTop, Shortcuts, SplitButton};
pub use working::{FaqList, TodoItem, TodoList, Vote, VoteButtons};
pub use writing::{FileItem, FileList, FormattedText, ReadMore};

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
    FaqList,
    TodoItem,
    TodoList,
    VoteButtons,
    MaskedField,
    SignatureField,
    TagsField,
    ColorChoice,
    MoneyField,
    TimeRange,
    Checklist,
    NotificationBell,
    Tour,
    FileList,
    FormattedText,
    ReadMore,
    KeyFigures,
    PivotTable,
    TreeTable,
    Comparison,
    EditableTable,
    Facets,
    CodeBlock,
    Conversation,
    Gallery,
    BeforeAfter,
    Carousel,
    PrintSheet,
    Accordion,
    Banner,
    SideNav,
    SplitView,
    ChoiceGrid,
    SortableList,
    TransferList,
    Schedule,
    Gantt,
    Gauge,
    Donut,
    Sparkline,
    StackedBars,
    StackedColumns,
    Funnel,
    ScatterChart,
    OrgChart,
    Treemap,
    Flow,
    CodeField,
    DurationField,
    RepeatedFields,
    DateTimeField,
    PasswordStrength,
    Wizard,
    AvatarGroup,
    Countdown,
    PersonCard,
    StatusDot,
    BackToTop,
    Shortcuts,
    SplitButton,
    Heatmap,
    Rating,
    Slider,
    PageIndex,
    LinkedText,
    PictureLink,
    Tree,
    ActiveFilters,
    LoadMore,
    Bars,
    ThemeButton,
    Autocomplete,
    CopyText,
    Options,
    Alert,
    Avatar,
    Badge,
    Board,
    Breadcrumbs,
    Button,
    Calendar,
    Card,
    Checkbox,
    CheckboxGroup,
    Columns,
    DateRange,
    DescriptionList,
    Details,
    Diff,
    EmptyState,
    Field,
    FileField,
    Help,
    HxForm,
    InlineEdit,
    Lazy,
    LineChart,
    LocalTime,
    Menu,
    Modal,
    NumberField,
    Pagination,
    Progress,
    RadioGroup,
    SearchBox,
    Select,
    Stats,
    Steps,
    Table,
    Tabs,
    TextArea,
    Timeline,
);
