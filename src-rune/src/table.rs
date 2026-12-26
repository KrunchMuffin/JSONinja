//! Records as rows and their top-level fields as columns.
use super::*;
use crate::filtering::{chip, chips};
use crate::storage::Preferences;
use crate::tree::Tree;
use crate::ui::{Palette, btn, label, mono, space};
use rune::{Color, Cursor, El, Phase, ScrollSpec, Tx, col, el, row, text};
use std::{
    cell::Cell,
    collections::{HashMap, HashSet},
    rc::Rc,
};

const ROW: f32 = 29.;
/// Wider records start with this many columns, and the rest wait in the column list.
const FIRST: usize = 30;
const MAX: usize = 500;
const NARROW: f32 = 48.;
const WIDE: f32 = 1200.;

pub struct Column {
    pub name: String,
    /// The key as the tree shows it, or empty for the record itself.
    key: String,
    pub width: f32,
    pub shown: bool,
}
#[derive(Default)]
pub struct Table {
    pub on: bool,
    pub choosing: bool,
    pub columns: Vec<Column>,
    /// Record nodes in display order.
    pub rows: Vec<usize>,
    /// Sideways offset and its limit, as last laid out.
    sideways: Rc<Cell<(f32, f32)>>,
    /// Width of one letter at the chosen font size.
    letter: f32,
    /// A node to bring into view once the tree is on screen again.
    reveal: Option<(usize, u8)>,
}
fn letter(p: &Preferences) -> f32 {
    p.size as f32 * 0.61
}
fn children(tree: &Tree, id: usize) -> impl Iterator<Item = usize> + '_ {
    let end = tree.nodes[id].end;
    let mut next = id + 1;
    std::iter::from_fn(move || {
        let id = (next < end).then_some(next)?;
        next = tree.nodes[id].end;
        Some(id)
    })
}
/// The node a column shows for a record.
fn cell(tree: &Tree, record: usize, column: &Column) -> Option<usize> {
    let object = tree.nodes[record].value.starts_with('{');
    if column.key.is_empty() {
        return (!object).then_some(record);
    }
    object
        .then(|| children(tree, record).find(|id| tree.nodes[*id].key == column.key))
        .flatten()
}
/// A short, single-line form of a value.
fn preview(tree: &Tree, id: usize, limit: usize) -> String {
    fn write(tree: &Tree, id: usize, limit: usize, out: &mut String) {
        let n = &tree.nodes[id];
        if n.partial || !n.value.starts_with(['[', '{']) {
            out.extend(n.value.chars().take(limit + 1));
            return;
        }
        let object = n.value.starts_with('{');
        out.push(if object { '{' } else { '[' });
        for (i, child) in children(tree, id).enumerate() {
            if out.len() > limit {
                return;
            }
            if i > 0 {
                out.push_str(", ")
            }
            if object {
                out.push_str(&tree.nodes[child].key);
                out.push_str(": ")
            }
            write(tree, child, limit, out)
        }
        out.push(if object { '}' } else { ']' })
    }
    let mut out = String::new();
    write(tree, id, limit, &mut out);
    if out.chars().count() > limit {
        out = out.chars().take(limit).chain(['…']).collect()
    }
    out
}
impl Document {
    pub fn show_table(&mut self, on: bool) {
        self.table.on = on;
        self.table.choosing = false;
        self.previous = None;
        self.scroll.set(None);
        self.sync_table()
    }
    /// Follow a change of records. Mapped files add columns as new fields come into view.
    pub fn sync_table(&mut self) {
        if !self.table.on {
            return;
        }
        let lines = self.format == Format::Lines;
        self.tree.ensure_group(lines);
        let mapped = self.records.is_some();
        self.table.rows = if mapped {
            self.tree.records.clone()
        } else {
            self.tree
                .shown(!self.query.is_empty())
                .map(|(_, id)| id)
                .collect()
        };
        // A loaded document knows every field, so columns do not depend on the filter.
        let source = if mapped {
            &self.tree.records
        } else {
            &self.tree.group
        };
        let mut known = self
            .table
            .columns
            .iter()
            .map(|c| c.key.clone())
            .collect::<HashSet<_>>();
        let mut found = HashSet::new();
        let mut fresh = Vec::new();
        let mut note = |key: &str, found: &mut HashSet<String>| {
            if !found.contains(key) {
                found.insert(key.to_owned());
                if known.len() < MAX && known.insert(key.to_owned()) {
                    fresh.push(key.to_owned())
                }
            }
        };
        for id in source {
            if self.tree.nodes[*id].value.starts_with('{') {
                for child in children(&self.tree, *id) {
                    note(&self.tree.nodes[child].key, &mut found)
                }
            } else {
                note("", &mut found)
            }
        }
        if !mapped {
            self.table.columns.retain(|c| found.contains(&c.key))
        }
        for key in fresh {
            let shown = self.table.columns.iter().filter(|c| c.shown).count() < FIRST;
            let mut column = Column {
                name: serde_json::from_str(&key).unwrap_or_default(),
                key,
                width: 0.,
                shown,
            };
            column.width = self.natural(&column);
            self.table.columns.push(column)
        }
        // Bare values, often a few details beside the main list, go after the named fields.
        self.table.columns.sort_by_key(|c| c.key.is_empty())
    }
    /// Width that fits the title and the first rows.
    fn natural(&self, column: &Column) -> f32 {
        let letter = if self.table.letter > 0. {
            self.table.letter
        } else {
            8.6
        };
        let title = column.name.chars().count().max(5) + 2;
        let widest = self
            .table
            .rows
            .iter()
            .take(60)
            .filter_map(|id| cell(&self.tree, *id, column))
            .map(|id| preview(&self.tree, id, 44).chars().count())
            .fold(title, usize::max);
        widest as f32 * letter + 22.
    }
    fn fit(&mut self, i: usize) {
        if let Some(c) = self.table.columns.get(i) {
            let width = self.natural(c).clamp(NARROW, WIDE);
            self.table.columns[i].width = width
        }
    }
    /// Return to the tree with a value unfolded and in view.
    pub fn show_in_tree(&mut self, id: usize) {
        let mut at = self.tree.nodes.get(id).and_then(|n| n.parent);
        while let Some(parent) = at {
            self.tree.nodes[parent].folded = false;
            at = self.tree.nodes[parent].parent
        }
        if let Some(n) = self.tree.nodes.get_mut(id) {
            n.folded = false
        }
        self.tree.scoped(&self.query, &self.scope);
        self.show_table(false);
        self.selected = Some(id);
        self.table.reveal = Some((id, 3))
    }
    /// The first frames after a switch may come before the tree is laid out.
    pub fn reveal(&mut self, tx: &mut Tx) -> bool {
        let Some((id, tries)) = self.table.reveal else {
            return false;
        };
        self.table.reveal = (tries > 1).then_some((id, tries - 1));
        let at = self.tree.visible.binary_search(&id).unwrap_or_default();
        tx.scroll_to_instant(self.scroll_key(), 0., at.saturating_sub(3) as f32 * ROW);
        tx.wake_after(std::time::Duration::from_millis(30));
        true
    }
    pub fn scroll_key(&self) -> String {
        if self.table.on {
            format!("table-{}", self.generation)
        } else {
            format!("scroll-{}", self.generation)
        }
    }
    pub fn sideways(&self) -> f32 {
        self.table.sideways.get().0
    }
    /// The nearest sideways offset that shows the column holding a node.
    fn sideways_to(&self, record: usize, id: usize) -> f32 {
        let (x, max) = self.table.sideways.get();
        // The frozen labels cover their own width on both sides of this sum.
        let shown = || self.table.columns.iter().filter(|c| c.shown);
        let room = shown().map(|c| c.width).sum::<f32>() - max;
        let mut left = 0.;
        for column in shown() {
            let holds = cell(&self.tree, record, column)
                .is_some_and(|c| (c..self.tree.nodes[c].end).contains(&id));
            if holds {
                return if left < x {
                    left
                } else if left + column.width > x + room {
                    (left + column.width - room).min(left).clamp(0., max)
                } else {
                    x
                };
            }
            left += column.width
        }
        x
    }
    /// Bring a match into view, whichever view is open.
    pub fn scroll_to_node(&self, id: usize, tx: &mut Tx) {
        if self.table.on {
            let at = self.table.rows.partition_point(|r| *r <= id).max(1) - 1;
            let x = self
                .table
                .rows
                .get(at)
                .map_or(0., |record| self.sideways_to(*record, id));
            tx.scroll_to_instant(self.scroll_key(), x, at.saturating_sub(3) as f32 * ROW);
        } else {
            let at = self.tree.visible.binary_search(&id).unwrap_or_default();
            tx.scroll_to_instant(self.scroll_key(), 0., at.saturating_sub(3) as f32 * ROW);
            tx.scroll_into_view(format!("node-{id}"))
        }
    }
}

/// The Tree and Table choice at the end of the tab bar.
pub fn switch(s: &State, p: Palette) -> El {
    let mut out = row().gap(2.).padding(2.).radius(6.).fill(p.well);
    for (key, name, on) in [("view-tree", "Tree", false), ("view-table", "Table", true)] {
        let active = s.active.table.on == on;
        out = out.child(
            row()
                .key(key)
                .role("button")
                .label(name)
                .focusable(true)
                .h(27.)
                .px(10.)
                .center()
                .radius(4.)
                .fill(if active { p.line } else { p.well })
                .hover_fill(p.line)
                .child(label(name, 12., if active { p.accent } else { p.dim }))
                .on_press(move |s: &mut State| {
                    s.active.table.letter = letter(&s.prefs);
                    s.active.show_table(on)
                }),
        )
    }
    out
}
fn head_width(d: &Document) -> f32 {
    let longest = |id: Option<&usize>| {
        id.map_or(0, |id| d.tree.nodes[*id].key.chars().count().min(28)) as f32
    };
    let rows = &d.table.rows;
    let sample = rows.iter().take(40).map(|id| longest(Some(id)));
    sample.fold(longest(rows.last()), f32::max).max(6.) * 8. + 26.
}
fn value_color(p: Palette, value: &str) -> Color {
    p.code[match value.as_bytes().first() {
        Some(b'"') => 1,
        Some(b't' | b'f') => 3,
        Some(b'n') => 4,
        Some(b'{' | b'[') => 5,
        _ => 2,
    }]
}
fn divider(p: Palette) -> El {
    el().w(1.).h(ROW).fill(p.line)
}
fn table_row(s: &State, i: usize) -> El {
    let p = Palette::new(&s.prefs);
    let d = &s.active;
    let Some(&record) = d.table.rows.get(i) else {
        return el();
    };
    let Some(node) = d.tree.nodes.get(record) else {
        return el();
    };
    let selected = d.selected.filter(|id| (record..node.end).contains(id));
    let fill = if selected.is_some() { p.active } else { p.bg };
    let font = mono(&s.prefs);
    let mut out = row().h(ROW).center_y().fill(fill).hover_fill(p.well).child(
        row()
            .key(format!("record-{record}"))
            .sticky_left(0.)
            .w(head_width(d))
            .h(ROW)
            .center_y()
            .px(12.)
            .fill(if selected.is_some() { p.active } else { p.bar })
            .child(
                text(node.key.clone())
                    .font(font)
                    .color(if selected.is_some() { p.accent } else { p.dim })
                    .shrink()
                    .truncate_fade(),
            )
            .on_press(move |s: &mut State| s.active.select(record)),
    );
    let fields = children(&d.tree, record)
        .map(|id| (d.tree.nodes[id].key.as_str(), id))
        .collect::<HashMap<_, _>>();
    for column in d.table.columns.iter().filter(|c| c.shown) {
        let id = if column.key.is_empty() {
            (!node.value.starts_with('{')).then_some(record)
        } else {
            fields.get(column.key.as_str()).copied()
        };
        let mut cell = row().w(column.width - 1.).h(ROW).center_y().px(10.);
        if let Some(id) = id {
            let n = &d.tree.nodes[id];
            let hit = d.tree.hits.partition_point(|h| *h < id);
            let hit = d.tree.hits.get(hit).is_some_and(|h| *h < n.end);
            if d.selected == Some(id) {
                cell = cell.border(1., p.accent)
            } else if hit && s.prefs.highlight {
                cell = cell.fill(p.accent.alpha(0.13))
            }
            // Room for what fits, plus a little for the fade.
            let limit = (column.width / letter(&s.prefs)) as usize + 4;
            cell = cell
                .key(format!("cell-{id}"))
                .child(
                    text(preview(&d.tree, id, limit))
                        .font(font)
                        .color(value_color(p, &n.value))
                        .shrink()
                        .truncate_fade(),
                )
                .on_press(move |s: &mut State| s.active.select(id))
                .on_double_press(move |s: &mut State| s.active.show_in_tree(id))
        }
        out = out.child(cell).child(divider(p))
    }
    out
}
fn header(d: &Document, p: Palette) -> El {
    let title = match d.format {
        Format::Lines => "Line",
        _ => "Record",
    };
    let mut out = row().h(ROW).center_y().fill(p.bar).sticky_top(0.).child(
        row()
            .sticky_left(0.)
            .w(head_width(d))
            .h(ROW)
            .center_y()
            .px(12.)
            .fill(p.bar)
            .child(label(title, 12., p.dim)),
    );
    for (i, column) in d.table.columns.iter().enumerate().filter(|(_, c)| c.shown) {
        let name = if column.key.is_empty() {
            "value"
        } else {
            &column.name
        };
        out = out.child(
            row()
                .key(format!("column-head-{i}"))
                .w(column.width)
                .h(ROW)
                .center_y()
                .child(
                    row().px(10.).grow(1.).shrink().child(
                        label(name.to_owned(), 12.5, p.code[0])
                            .shrink()
                            .truncate_fade(),
                    ),
                )
                .child(
                    row()
                        .key(format!("column-size-{i}"))
                        .label(format!("Resize {name}"))
                        .w(9.)
                        .h(ROW)
                        .center_y()
                        .cursor(Cursor::ResizeColumn)
                        .hover_fill(p.line)
                        .child(space())
                        .child(el().w(1.).h(17.).fill(p.dim))
                        .on_drag(move |s: &mut State, drag, _| {
                            let d = &mut s.active;
                            let Some(width) = d.table.columns.get(i).map(|c| c.width) else {
                                return;
                            };
                            if drag.phase == Phase::Down {
                                drag.data = width
                            }
                            if drag.clicks == 2 {
                                if drag.phase == Phase::Up {
                                    d.fit(i)
                                }
                                return;
                            }
                            let to = if drag.cancelled {
                                drag.data
                            } else {
                                drag.data + drag.dx
                            };
                            d.table.columns[i].width = to.clamp(NARROW, WIDE)
                        }),
                ),
        )
    }
    out
}
fn bar(s: &State, p: Palette) -> El {
    let d = &s.active;
    let shown = d.table.columns.iter().filter(|c| c.shown).count();
    let mut out = row().w_full().h(43.).center_y().px(16.).gap(6.).child(btn(
        p,
        "columns",
        format!("Columns · {shown} of {} ▾", d.table.columns.len()),
        |s| s.active.table.choosing ^= true,
    ));
    if d.records.is_none()
        && let Some(id) = d.tree.holder
        && id > 0
    {
        out = out.child(
            label(format!("in {}", d.tree.path(id)), 12., p.dim)
                .shrink()
                .truncate_fade(),
        )
    }
    out = out.child(space());
    let Some(id) = d.selected.filter(|id| *id < d.tree.nodes.len()) else {
        return out.child(
            label("Double-click a value to open it in the tree", 12., p.dim)
                .shrink()
                .truncate_fade(),
        );
    };
    out = out.child(btn(p, "show-in-tree", "Show in tree", move |s| {
        s.active.show_in_tree(id)
    }));
    if d.can_filter_by(id) {
        out = out.child(btn(p, "filter-by", "Filter by this", move |s| {
            s.active.filter_by(id)
        }))
    }
    out.child(btn(p, "copy-path", "Copy path", State::copy_path))
        .child(btn(p, "copy-value", "Copy value", move |s| {
            let content = s.tree.content(id);
            s.copy(content)
        }))
}
fn chooser(d: &Document, p: Palette) -> El {
    let items = d
        .table
        .columns
        .iter()
        .enumerate()
        .map(|(i, c)| {
            let name = if c.key.is_empty() { "value" } else { &c.name };
            chip(p, format!("show-column-{i}"), name, c.shown, move |s| {
                if let Some(c) = s.active.table.columns.get_mut(i) {
                    c.shown ^= true
                }
            })
        })
        .collect::<Vec<_>>();
    let mut all = row().w_full().gap(6.).child(space());
    for (key, name, on) in [
        ("show-columns", "Show all", true),
        ("hide-columns", "Hide all", false),
    ] {
        all = all.child(btn(p, key, name, move |s| {
            for c in &mut s.active.table.columns {
                c.shown = on
            }
        }))
    }
    let list = chips(items);
    col()
        .key("column-chooser")
        .w_full()
        .px(16.)
        .pb(10.)
        .gap(7.)
        .child(if d.table.columns.len() > 40 {
            col()
                .key("column-choices")
                .w_full()
                .h(150.)
                .scroll(ScrollSpec {
                    stick_bottom: false,
                })
                .child(list)
        } else {
            list
        })
        .child(all)
}
pub fn view(s: &State, p: Palette) -> El {
    let d = &s.active;
    let mut out = col()
        .w_full()
        .grow(1.)
        .shrink()
        .child(bar(s, p).key("table-bar"));
    if d.table.choosing {
        out = out.child(chooser(d, p))
    }
    out = out.child(el().h(1.).w_full().fill(p.line));
    if d.table.rows.is_empty() {
        let busy = d.records.as_ref().is_some_and(Records::busy);
        return out.child(row().padding(22.).child(label(
            if busy {
                "Searching…"
            } else {
                "No matches. Try a different search or filter."
            },
            14.,
            p.dim,
        )));
    }
    let width = head_width(d)
        + d.table
            .columns
            .iter()
            .filter(|c| c.shown)
            .map(|c| c.width)
            .sum::<f32>();
    let scroll = d.scroll.clone();
    let sideways = d.table.sideways.clone();
    let generation = d.generation;
    let rows = col()
        .key("table-rows")
        .growth(rune::GrowthSpec::default())
        .w(width)
        .virtual_rows(
            d.table.rows.len(),
            ROW,
            |s: &State, i| match s.active.table.rows.get(i) {
                Some(id) => format!("row-{id}").into(),
                None => format!("gone-{i}").into(),
            },
            table_row,
        );
    out.child(
        col()
            .key(d.scroll_key())
            .w_full()
            .grow(1.)
            .shrink()
            .scroll_xy()
            .on_scroll_offset(move |v| {
                sideways.set((v.offset[0], v.max[0]));
                scroll.set(Some((generation, v.offset[1], v.max[1])))
            })
            .child(col().w_full().child(header(d, p).w_full()).child(rows)),
    )
}
