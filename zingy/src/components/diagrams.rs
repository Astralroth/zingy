//! Drawings of how things are related: who depends on whom, the parts of a whole, and the
//! steps of a process.

use super::charts::{largest, sum};
use super::more_charts::percentage;
use super::{Avatar, Details, Table};
use crate::language::say;
use maud::{Html, ToHtml, html};
use std::{collections::HashMap, fmt::Display};

/// How many levels are drawn one inside another, so that the last one still has room on a
/// phone.
const LEVELS: usize = 8;

/// How many boxes fit side by side where the CSS draws the chart from top to bottom.
const COLUMNS: usize = 6;

/// Someone, or some area, in an [`OrgChart`].
#[derive(Clone, Debug)]
pub struct OrgNode {
    id: String,
    parent: Option<String>,
    name: String,
    role: String,
    avatar: bool,
    url: Option<String>,
}

impl OrgNode {
    /// `parent` is the `id` of the one it depends on.
    pub fn new<T: Display>(
        id: T,
        parent: Option<T>,
        name: impl Into<String>,
        role: impl Into<String>,
    ) -> Self {
        Self {
            id: id.to_string(),
            parent: parent.map(|parent| parent.to_string()),
            name: name.into(),
            role: role.into(),
            avatar: false,
            url: None,
        }
    }
    /// Shows the initials of the name.
    pub fn avatar(mut self) -> Self {
        self.avatar = true;
        self
    }
    pub fn link(mut self, url: impl Into<String>) -> Self {
        self.url = Some(url.into());
        self
    }
}

/// Who depends on whom. Where it doesn't fit, such as on a phone or with more than 6 boxes
/// side by side, it is a list with each one below the one it depends on.
///
/// The nodes can come in any order, straight from a table, and each one is drawn once
/// whatever they say: those whose parent doesn't exist go at the top, and so does one of
/// those that depend on each other in a circle. If an `id` is repeated, what depends on it
/// goes below the first one.
#[derive(Clone, Debug)]
pub struct OrgChart {
    label: String,
    nodes: Vec<OrgNode>,
    depends: String,
}

/// Where each node goes.
struct Places {
    top: Vec<usize>,
    /// The ones below each one.
    below: Vec<Vec<usize>>,
    /// The parent of those that are too deep to be drawn below it.
    moved: Vec<Option<usize>>,
}

impl OrgChart {
    /// `label` says what it shows, for screen readers.
    pub fn new(label: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            nodes: Vec::new(),
            depends: say("Depends on", "Depende de").into(),
        }
    }
    pub fn node(mut self, node: OrgNode) -> Self {
        self.nodes.push(node);
        self
    }
    /// From the ninth level on, the boxes go together in the eighth, and this goes before
    /// the name of the one each depends on.
    pub fn depends_text(mut self, text: impl Into<String>) -> Self {
        self.depends = text.into();
        self
    }

    /// The parent of each one, without circles.
    fn parents(&self) -> Vec<Option<usize>> {
        let mut ids = HashMap::new();
        for (i, node) in self.nodes.iter().enumerate() {
            ids.entry(node.id.as_str()).or_insert(i);
        }
        let parent = |node: &OrgNode| ids.get(node.parent.as_deref()?).copied();
        let mut parents: Vec<_> = self.nodes.iter().map(parent).collect();
        // Going up from each one, until one already seen. If it was on this same way, it is
        // a circle.
        let mut seen = vec![None; parents.len()];
        for start in 0..parents.len() {
            let mut next = Some(start);
            while let Some(i) = next {
                if seen[i].is_some() {
                    if seen[i] == Some(start) {
                        parents[i] = None;
                    }
                    break;
                }
                seen[i] = Some(start);
                next = parents[i];
            }
        }
        parents
    }

    fn places(&self) -> Places {
        let parents = self.parents();
        let count = parents.len();
        let mut children = vec![Vec::new(); count];
        let mut top = Vec::new();
        for (i, parent) in parents.iter().enumerate() {
            match parent {
                Some(parent) => children[*parent].push(i),
                None => top.push(i),
            }
        }
        // By levels and without recursion, since they may be very deep.
        let mut below = vec![Vec::new(); count];
        let mut moved = vec![None; count];
        // The one each is drawn below.
        let mut above = vec![None; count];
        let mut row = top.clone();
        let mut level = 1;
        while !row.is_empty() {
            let mut next = Vec::new();
            for parent in row {
                for child in &children[parent] {
                    let place = match above[parent] {
                        Some(place) if level >= LEVELS => {
                            moved[*child] = Some(parent);
                            place
                        }
                        _ => parent,
                    };
                    above[*child] = Some(place);
                    below[place].push(*child);
                    next.push(*child);
                }
            }
            row = next;
            level += 1;
        }
        Places { top, below, moved }
    }

    pub(super) fn html(&self) -> Html {
        if self.nodes.is_empty() {
            return html! {};
        }
        let places = self.places();
        let fits = places.columns(&places.top, 1) <= COLUMNS;
        html! {
            div.org-chart.org-tree[fits] { (self.list(&places, &places.top, 1)) }
        }
    }

    fn list(&self, places: &Places, nodes: &[usize], level: usize) -> Html {
        let stack = places.stack(nodes, level);
        html! {
            ul class=(if stack { "stack" } else { "side" }) aria-label=[(level == 1).then_some(&self.label)] {
                @for i in nodes {
                    @let node = &self.nodes[*i];
                    li {
                        div.org-box {
                            @if node.avatar { (Avatar::new(&node.name)) }
                            div {
                                @if let Some(url) = &node.url { a href=(url) { (node.name) } } @else { strong { (node.name) } }
                                @if !node.role.is_empty() { div.muted { (node.role) } }
                                @if let Some(parent) = places.moved[*i] {
                                    div.muted { (self.depends) ": " (self.nodes[parent].name) }
                                }
                            }
                        }
                        @if !places.below[*i].is_empty() { (self.list(places, &places.below[*i], level + 1)) }
                    }
                }
            }
        }
    }
}

impl Places {
    /// Those with nobody below go one under another, to take less width. Not right below the
    /// top, where the whole chart may be a single row.
    fn stack(&self, nodes: &[usize], level: usize) -> bool {
        level > 2 && nodes.iter().all(|i| self.below[*i].is_empty())
    }

    /// How many boxes go side by side.
    fn columns(&self, nodes: &[usize], level: usize) -> usize {
        if nodes.is_empty() || self.stack(nodes, level) {
            return 1;
        }
        let below = nodes.iter().map(|i| &self.below[*i]);
        below.map(|below| self.columns(below, level + 1)).sum()
    }
}

/// How many rectangles there are at most.
const PARTS: usize = 12;

/// The proportions of the drawing, as in the CSS.
const WIDTH: f64 = 150.0;
const HEIGHT: f64 = 100.0;

/// Parts of a whole, as rectangles by size. It has room for more parts than
/// [`Donut`](super::Donut): with more than 12, the smallest ones go together. Each says its
/// name and its percentage if they fit, and on hover, and there is a table with them all.
///
/// They have the same color, since their names tell them apart.
#[derive(Clone, Debug)]
pub struct Treemap {
    label: String,
    parts: Vec<(String, u64)>,
    other: String,
    texts: [String; 4],
}

impl Treemap {
    /// `label` says what it shows, for screen readers.
    pub fn new(label: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            parts: Vec::new(),
            other: say("Other", "Otros").into(),
            texts: [
                say("See the numbers", "Ver los números"),
                say("Name", "Nombre"),
                say("Amount", "Cantidad"),
                say("Part", "Parte"),
            ]
            .map(Into::into),
        }
    }
    /// Those with 0 are only in the table.
    pub fn part(mut self, name: impl Into<String>, value: u64) -> Self {
        self.parts.push((name.into(), value));
        self
    }
    /// The name of the smallest ones together.
    pub fn other_text(mut self, text: impl Into<String>) -> Self {
        self.other = text.into();
        self
    }
    /// What opens the table with the numbers, and the headers of its columns.
    pub fn texts(
        mut self,
        open: impl Into<String>,
        name: impl Into<String>,
        value: impl Into<String>,
        part: impl Into<String>,
    ) -> Self {
        self.texts = [open.into(), name.into(), value.into(), part.into()];
        self
    }

    /// The ones to draw, from the largest, and whether each is the rest together.
    fn shown(&self) -> Vec<(&str, u128, bool)> {
        let parts: Vec<_> = self.parts.iter().filter(|(_, value)| *value > 0).collect();
        let sizes: Vec<_> = parts.iter().map(|(_, value)| *value).collect();
        let mut shown: Vec<_> = largest(&sizes, PARTS)
            .into_iter()
            .map(|i| (parts[i].0.as_str(), u128::from(sizes[i]), false))
            .collect();
        if parts.len() > PARTS {
            let rest = sum(sizes.into_iter()) - shown.iter().map(|part| part.1).sum::<u128>();
            shown.push((&self.other, rest, true));
        }
        shown.sort_by_key(|part| std::cmp::Reverse(part.1));
        shown
    }

    pub(super) fn html(&self) -> Html {
        if self.parts.is_empty() {
            return html! {};
        }
        let total = sum(self.parts.iter().map(|(_, value)| *value));
        let shown = self.shown();
        let sizes: Vec<_> = shown.iter().map(|part| part.1).collect();
        let [open, name, value, part] = &self.texts;
        let mut table = Table::new([name, value, part]).numeric(1..=2);
        for (name, value) in &self.parts {
            table = table.row([
                html! { (name) },
                html! { (value) },
                html! { (percentage(*value, total)) },
            ]);
        }
        html! {
            div.treemap {
                svg role="img" aria-label={ (self.label) ": " (total) } {
                    @if shown.is_empty() { rect.nothing width="100%" height="100%" {} }
                    @for ((name, value, rest), area) in shown.iter().zip(squarified(&sizes)) {
                        @let part = percentage(*value, total);
                        // Its own drawing, which cuts a text longer than expected.
                        svg.rest[*rest] x=(percent(area.x, WIDTH)) y=(percent(area.y, HEIGHT)) width=(percent(area.width, WIDTH)) height=(percent(area.height, HEIGHT)) {
                            title { (name) ": " (value) " (" (part) ")" }
                            rect width="100%" height="100%" {}
                            @if area.fits(name, WIDE) {
                                g.if-wide[!area.fits(name, NARROW)] {
                                    text.name x=".6em" y="1.5em" { (name) }
                                    text x=".6em" y="2.8em" { (part) }
                                }
                            }
                        }
                    }
                }
            }
            (Details::new(open, table.to_html()))
        }
    }
}

/// The width of the drawing on a phone, and from where the CSS shows more names, in `rem`.
const NARROW: f64 = 18.0;
const WIDE: f64 = 36.0;

#[derive(Clone, Copy, Debug)]
struct Area {
    x: f64,
    y: f64,
    width: f64,
    height: f64,
}

impl Area {
    /// Whether the name and the percentage fit in a drawing of that width.
    fn fits(&self, name: &str, drawing: f64) -> bool {
        let rem = drawing / WIDTH;
        let letters = name.chars().count().max(4) as f64;
        self.width * rem >= letters * 0.55 + 1.0 && self.height * rem >= 3.0
    }
}

fn percent(part: f64, whole: f64) -> String {
    format!("{:.2}%", part * 100.0 / whole)
}

/// Divides the drawing in rectangles as square as possible, for numbers above 0 from the
/// largest: each row, along the short side of what is left, takes more of them while that
/// makes them more square.
fn squarified(values: &[u128]) -> Vec<Area> {
    let total = values.iter().sum::<u128>() as f64;
    let sizes = values.iter().map(|value| *value as f64 / total);
    let sizes: Vec<_> = sizes.map(|part| part * WIDTH * HEIGHT).collect();
    let mut areas = Vec::new();
    let (mut x, mut y, mut width, mut height) = (0.0, 0.0, WIDTH, HEIGHT);
    let mut rest = &sizes[..];
    while !rest.is_empty() {
        // Next to huge ones, there may be nothing left for the tiny ones.
        let side = width.min(height).max(1e-6);
        let mut count = 1;
        while count < rest.len() && longest(&rest[..=count], side) <= longest(&rest[..count], side)
        {
            count += 1;
        }
        let (row, others) = rest.split_at(count);
        let depth = row.iter().sum::<f64>() / side;
        let mut start = 0.0;
        for size in row {
            let length = size / depth;
            areas.push(if width >= height {
                Area {
                    x,
                    y: y + start,
                    width: depth,
                    height: length,
                }
            } else {
                Area {
                    x: x + start,
                    y,
                    width: length,
                    height: depth,
                }
            });
            start += length;
        }
        if width >= height {
            x += depth;
            width = (width - depth).max(0.0);
        } else {
            y += depth;
            height = (height - depth).max(0.0);
        }
        rest = others;
    }
    areas
}

/// How many times longer than wide the least square one of a row is.
fn longest(row: &[f64], side: f64) -> f64 {
    let depth = row.iter().sum::<f64>() / side;
    let ratios = row.iter().map(|size| {
        let length = size / depth;
        (length / depth).max(depth / length)
    });
    ratios.fold(1.0, f64::max)
}

/// Explains a process, such as the states of an order or an approval: what happens in each
/// step, what it takes to go on, and where else it can end. To only say how far something
/// is, [`Steps`](super::Steps) takes less room.
#[derive(Clone, Debug)]
pub struct Flow {
    label: String,
    steps: Vec<FlowStep>,
    current: Option<usize>,
    texts: [String; 4],
}

#[derive(Clone, Debug)]
struct FlowStep {
    title: String,
    text: String,
    condition: Option<String>,
    exit: Option<(String, String)>,
}

impl Flow {
    /// `label` says what it shows, for screen readers.
    pub fn new(label: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            steps: Vec::new(),
            current: None,
            texts: [
                say("Done", "Hecho"),
                say("Now", "Ahora"),
                say("Pending", "Pendiente"),
                say("Next", "Siguiente"),
            ]
            .map(Into::into),
        }
    }
    /// Adds a step at the end, with what happens in it.
    pub fn step(mut self, title: impl Into<String>, text: impl Into<String>) -> Self {
        self.steps.push(FlowStep {
            title: title.into(),
            text: text.into(),
            condition: None,
            exit: None,
        });
        self
    }
    /// What it takes to go from the last step added to the next one, such as "Approved".
    /// Without effect if there is no next one.
    pub fn condition(mut self, text: impl Into<String>) -> Self {
        if let Some(step) = self.steps.last_mut() {
            step.condition = Some(text.into());
        }
        self
    }
    /// Another way out of the last step added, and where it ends, such as "Rejected" and
    /// "End". Each step has one at most.
    pub fn exit(mut self, condition: impl Into<String>, to: impl Into<String>) -> Self {
        if let Some(step) = self.steps.last_mut() {
            step.exit = Some((condition.into(), to.into()));
        }
        self
    }
    /// The step it is at, from 0. With the number of steps, all of them are done. Without
    /// this, it explains the process and no step has a state.
    pub fn current(mut self, step: usize) -> Self {
        self.current = Some(step);
        self
    }
    /// The states of the steps, and what screen readers read before the condition to go on.
    pub fn texts(
        mut self,
        done: impl Into<String>,
        current: impl Into<String>,
        pending: impl Into<String>,
        next: impl Into<String>,
    ) -> Self {
        self.texts = [done.into(), current.into(), pending.into(), next.into()];
        self
    }

    pub(super) fn html(&self) -> Html {
        if self.steps.is_empty() {
            return html! {};
        }
        let [done, now, pending, next] = &self.texts;
        html! {
            div.flow {
                ol aria-label=(self.label) {
                    @for (i, step) in self.steps.iter().enumerate() {
                        @let is_done = self.current.is_some_and(|current| i < current);
                        @let is_current = self.current == Some(i);
                        li aria-current=[is_current.then_some("step")] {
                            div.flow-step.done[is_done].current[is_current] {
                                strong { (step.title) }
                                @if !step.text.is_empty() { p { (step.text) } }
                                @if self.current.is_some() {
                                    span.flow-state {
                                        @if is_done { span aria-hidden="true" { "✓ " } (done) }
                                        @else if is_current { (now) }
                                        @else { (pending) }
                                    }
                                }
                            }
                            @if let Some((condition, to)) = &step.exit {
                                div.flow-exit {
                                    svg viewBox="0 0 24 24" aria-hidden="true" { path d="M4 0V14H21M16 9l5 5-5 5" {} }
                                    span { (condition) span.unseen { ": " } }
                                    span.flow-end { (to) }
                                }
                            }
                            @if i + 1 < self.steps.len() {
                                div.flow-next {
                                    @if let Some(condition) = &step.condition {
                                        span { span.unseen { (next) ": " } (condition) }
                                    }
                                    svg viewBox="0 0 24 24" aria-hidden="true" { path d="M1 12H22M16 6l6 6-6 6" {} }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chart(nodes: &[(u32, Option<u32>)]) -> OrgChart {
        nodes
            .iter()
            .fold(OrgChart::new("Team"), |chart, (id, parent)| {
                chart.node(OrgNode::new(*id, *parent, format!("N{id}"), ""))
            })
    }

    #[test]
    fn draws_who_depends_on_whom() {
        assert_eq!(OrgChart::new("Team").html().into_string(), "");
        let html = OrgChart::new("<Team>")
            .node(OrgNode::new("b", Some("a"), "<Luis>", "Sales").link("/people/2"))
            .node(OrgNode::new("a", None, "Ana Rojas", "").avatar())
            .html()
            .into_string();
        assert!(html.starts_with(
            "<div class=\"org-chart org-tree\"><ul class=\"side\" aria-label=\"&lt;Team&gt;\"><li>"
        ));
        assert!(html.contains(">AR</span><div><strong>Ana Rojas</strong></div></div><ul"));
        assert!(html.contains("<a href=\"/people/2\">&lt;Luis&gt;</a>"));
        assert_eq!(html.matches("aria-label").count(), 1);
    }

    #[test]
    fn draws_each_node_once_whatever_they_say() {
        for (nodes, top) in [
            // Itself, and one that doesn't exist.
            (vec![(1, Some(1)), (2, Some(9))], vec![0, 1]),
            // A circle, with one hanging from it that comes first.
            (vec![(3, Some(1)), (1, Some(2)), (2, Some(1))], vec![1]),
            // Repeated.
            (vec![(1, None), (1, None), (2, Some(1))], vec![0, 1]),
            (vec![(1, None), (1, Some(1))], vec![0]),
        ] {
            let chart = chart(&nodes);
            let places = chart.places();
            assert_eq!(places.top, top, "{nodes:?}");
            let html = chart.html().into_string();
            assert_eq!(html.matches("<li>").count(), nodes.len(), "{nodes:?}");
        }
    }

    #[test]
    fn puts_together_what_is_too_deep() {
        let nodes: Vec<_> = (0..50_000_u32).map(|i| (i, i.checked_sub(1))).collect();
        let places = chart(&nodes).places();
        assert_eq!(places.moved[LEVELS - 1], None);
        assert_eq!(places.moved[LEVELS], Some(LEVELS - 1));
        assert_eq!(places.below[LEVELS - 2].len(), nodes.len() - LEVELS + 1);
        let html = chart(&nodes[..10]).html().into_string();
        assert_eq!(html.matches("<ul").count(), LEVELS);
        assert!(html.contains("Depends on: N8</div>") && !html.contains("Depends on: N6<"));
    }

    #[test]
    fn is_a_tree_only_if_it_fits() {
        let tree = |nodes: &[_]| {
            chart(nodes)
                .html()
                .into_string()
                .contains("org-chart org-tree")
        };
        let team = |count: u32| -> Vec<_> {
            let below = (1..=count).map(|i| (i, Some(0)));
            [(0, None)].into_iter().chain(below).collect()
        };
        assert!(tree(&team(6)) && !tree(&team(7)));
        // Those below take a single column.
        let mut nodes = team(6);
        nodes.extend((10..30).map(|i| (i, Some(1))));
        assert!(tree(&nodes));
        assert!(
            chart(&nodes)
                .html()
                .into_string()
                .contains("class=\"stack\"")
        );
    }

    #[test]
    fn divides_the_whole_drawing() {
        let max = u128::from(u64::MAX);
        for values in [
            vec![7],
            vec![6, 6, 4, 3, 2, 2, 1],
            vec![1; 12],
            vec![max; 12],
            vec![max, 1],
            vec![max, max, 1, 1, 1],
        ] {
            let areas = squarified(&values);
            assert_eq!(areas.len(), values.len());
            let total: f64 = areas.iter().map(|area| area.width * area.height).sum();
            assert!((total - WIDTH * HEIGHT).abs() < 0.01, "{values:?}: {total}");
            for area in &areas {
                let Area {
                    x,
                    y,
                    width,
                    height,
                } = *area;
                assert!(x >= 0.0 && y >= 0.0 && width > 0.0 && height > 0.0);
                assert!(x + width < WIDTH + 0.01 && y + height < HEIGHT + 0.01);
            }
        }
        assert!(squarified(&[]).is_empty());
        // As square as they can be.
        for area in squarified(&[1; 6]) {
            assert!((area.width - 50.0).abs() < 0.01 && (area.height - 50.0).abs() < 0.01);
        }
    }

    #[test]
    fn draws_any_number_of_parts() {
        let draw = |map: &Treemap| map.html().into_string();
        assert_eq!(draw(&Treemap::new("Space")), "");
        let zero = Treemap::new("Space").part("<A>", 0);
        let html = draw(&zero);
        assert!(html.contains("class=\"nothing\"") && html.contains("&lt;A&gt;"));
        let html = draw(&zero.part("B", 5));
        assert!(html.contains("x=\"0.00%\" y=\"0.00%\" width=\"100.00%\" height=\"100.00%\""));
        assert!(html.contains("<title>B: 5 (100%)</title>") && !html.contains("nothing"));
        // The name is cut nowhere: it isn't there if it doesn't fit.
        let html = draw(&Treemap::new("").part("A", u64::MAX).part("Tiny", 1));
        assert!(html.contains("<title>Tiny: 1 (&lt;1%)</title>") && !html.contains("NaN"));
        assert_eq!(html.matches("class=\"name\"").count(), 1);
    }

    #[test]
    fn puts_the_smallest_parts_together() {
        let map = (1..=12).fold(Treemap::new("").part("Zero", 0), |map, i| {
            map.part(format!("P{i}"), i)
        });
        assert_eq!(map.shown().len(), 12);
        assert_eq!(map.shown()[0], ("P12", 12, false));
        let map = map.part("P13", 13).other_text("Rest");
        assert_eq!(map.shown().len(), 12);
        assert!(map.shown().contains(&("Rest", 3, true)));
        // All of them are in the table.
        assert_eq!(map.html().into_string().matches("<tr>").count(), 15);
    }

    #[test]
    fn explains_the_steps() {
        assert_eq!(Flow::new("Approval").html().into_string(), "");
        // Nothing to add them to.
        assert!(Flow::new("").condition("A").exit("B", "C").steps.is_empty());
        let flow = Flow::new("<Approval>")
            .step("Request", "")
            .step("Review", "<b>")
            .condition("Approved")
            .exit("Rejected", "End")
            .step("Pay", "")
            .condition("Nowhere");
        let html = flow.html().into_string();
        assert!(html.contains("&lt;Approval&gt;") && html.contains("<p>&lt;b&gt;</p>"));
        assert!(!html.contains("flow-state") && !html.contains("aria-current"));
        assert_eq!(html.matches("class=\"flow-next\"").count(), 2);
        assert_eq!(html.matches("class=\"flow-exit\"").count(), 1);
        assert!(html.contains("Next: </span>Approved") && !html.contains("Nowhere"));
        let html = flow.clone().current(1).html().into_string();
        for text in ["</span>Done", ">Now<", ">Pending<"] {
            assert_eq!(html.matches(text).count(), 1, "{text}");
        }
        assert_eq!(html.matches("aria-current=\"step\"").count(), 1);
        let html = flow.current(3).html().into_string();
        assert_eq!(html.matches("</span>Done").count(), 3);
    }
}
