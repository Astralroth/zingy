//! Every component, by what it is for.

use crate::{api, code, examples::*};
use maud::Html;
use std::sync::LazyLock;

pub struct Group {
    pub title: &'static str,
    pub slug: &'static str,
    pub components: Vec<Component>,
}

pub struct Component {
    pub name: &'static str,
    /// Of its address.
    pub slug: String,
    pub example: fn() -> Html,
    pub code: String,
    /// The types that it needs, to explain them on the same page.
    pub related: &'static [&'static str],
}

impl Group {
    pub fn url(&self) -> String {
        format!("/components/group/{}", self.slug)
    }
}

impl Component {
    pub fn url(&self) -> String {
        format!("/components/{}", self.slug)
    }
    pub fn summary(&self) -> String {
        api::find(self.name).map_or_else(String::new, |entry| api::summary(&entry.docs))
    }
}

macro_rules! groups {
    ($($title:literal $slug:literal $module:ident {
        $($function:ident $name:ident $([$($related:literal),*])?,)*
    })*) => {
        vec![$({
            let source = include_str!(concat!("examples/", stringify!($module), ".rs"));
            Group {
                title: $title,
                slug: $slug,
                components: vec![$(Component {
                    name: stringify!($name),
                    slug: api::slug(stringify!($name)),
                    example: $module::$function,
                    code: code::body(source, stringify!($function)).expect("it is in the file"),
                    related: &[$($($related),*)?],
                }),*],
            }
        }),*]
    };
}

pub static GROUPS: LazyLock<Vec<Group>> = LazyLock::new(|| {
    groups! {
        "Buttons and actions" "actions" actions {
            button Button ["Tone", "Hx"],
            split_button SplitButton,
            menu Menu,
            shortcuts Shortcuts,
            help Help,
            copy_text CopyText,
            theme_button ThemeButton,
            vote_buttons VoteButtons ["Vote"],
            back_to_top BackToTop,
        }
        "Messages" "messages" messages {
            alert Alert ["Tone"],
            banner Banner,
            modal Modal,
            notification_bell NotificationBell ["Notice"],
            tour Tour,
            checklist Checklist,
            empty_state EmptyState,
        }
        "Whole forms" "forms" forms {
            hx_form HxForm,
            wizard Wizard,
            repeated_fields RepeatedFields,
            editable_table EditableTable ["EditableRow", "EditedRow"],
        }
        "Fields to type" "fields" fields {
            field Field,
            text_area TextArea,
            number_field NumberField,
            money_field MoneyField,
            masked_field MaskedField,
            code_field CodeField,
            password_strength PasswordStrength,
            tags_field TagsField,
            search_box SearchBox,
            inline_edit InlineEdit,
            signature_field SignatureField,
        }
        "Fields to choose" "choosing" choosing {
            select Select,
            autocomplete Autocomplete ["Options"],
            radio_group RadioGroup,
            checkbox_group CheckboxGroup,
            checkbox Checkbox,
            color_choice ColorChoice,
            choice_grid ChoiceGrid,
            transfer_list TransferList,
            sortable_list SortableList,
            slider Slider,
            rating Rating,
            file_field FileField,
        }
        "Dates and times" "dates" dates {
            date_range DateRange,
            time_range TimeRange,
            date_time_field DateTimeField,
            duration_field DurationField,
            local_time LocalTime,
            countdown Countdown,
            calendar Calendar,
            schedule Schedule ["ScheduleEvent"],
            gantt Gantt,
        }
        "Tables and lists" "lists" lists {
            table Table ["Selection"],
            pagination Pagination,
            active_filters ActiveFilters,
            facets Facets ["Facet"],
            load_more LoadMore,
            comparison Comparison ["ComparedValue"],
            pivot_table PivotTable,
            tree_table TreeTable ["TreeRow"],
            description_list DescriptionList,
            file_list FileList ["FileItem"],
            faq_list FaqList,
            todo_list TodoList ["TodoItem"],
            timeline Timeline,
            board Board,
            tree Tree,
        }
        "Numbers and charts" "charts" charts {
            key_figures KeyFigures ["KeyFigure", "GoodWhen"],
            stats Stats,
            progress Progress,
            steps Steps,
            gauge Gauge,
            bars Bars,
            columns Columns,
            line_chart LineChart,
            sparkline Sparkline,
            donut Donut,
            stacked_bars StackedBars,
            stacked_columns StackedColumns,
            funnel Funnel,
            scatter_chart ScatterChart,
            treemap Treemap,
            heatmap Heatmap,
            org_chart OrgChart ["OrgNode"],
            flow Flow,
        }
        "People and content" "content" content {
            badge Badge ["Tone"],
            status_dot StatusDot,
            avatar Avatar,
            avatar_group AvatarGroup,
            person_card PersonCard,
            conversation Conversation ["Message"],
            code_block CodeBlock,
            diff Diff,
            linked_text LinkedText,
            formatted_text FormattedText,
            read_more ReadMore,
            picture_link PictureLink,
            gallery Gallery,
            before_after BeforeAfter,
            carousel Carousel,
            print_sheet PrintSheet,
        }
        "Structure of the page" "structure" structure {
            card Card,
            tabs Tabs,
            accordion Accordion,
            details Details,
            side_nav SideNav,
            split_view SplitView,
            breadcrumbs Breadcrumbs,
            page_index PageIndex,
            lazy Lazy,
        }
    }
});

/// In the order of the menu.
pub fn all() -> impl Iterator<Item = (&'static Group, &'static Component)> {
    GROUPS
        .iter()
        .flat_map(|group| group.components.iter().map(move |c| (group, c)))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// If a component is added, it needs its example.
    #[test]
    fn has_every_component() {
        let source = include_str!("../../zingy/src/components/mod.rs");
        let (_, list) = source.split_once("\ninsertable!(").unwrap();
        let (list, _) = list.split_once(");").unwrap();
        let names = list
            .split(',')
            .map(str::trim)
            .filter(|name| !name.is_empty());
        let shown = |name: &str| all().any(|(_, c)| c.name == name || c.related.contains(&name));
        let missing: Vec<_> = names.filter(|name| !shown(name)).collect();
        assert!(missing.is_empty(), "{missing:?}");
    }

    #[test]
    fn explains_all_of_them() {
        for (_, c) in all() {
            for name in c.related.iter().chain([&c.name]) {
                let entry = api::find(name).unwrap_or_else(|| panic!("{name} isn't in the source"));
                assert!(!entry.docs.is_empty(), "{name} has no documentation");
            }
            assert!(c.code.contains(c.name), "{}", c.name);
            assert!(!(c.example)().into_string().is_empty());
        }
    }
}
