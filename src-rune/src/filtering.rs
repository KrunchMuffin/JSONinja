//! The filter panel: editing conditions, applying them and saving what is left.
use super::*;
use crate::export::{Fields, Kind, Sink};
use crate::filter::{Condition, Filter, Op, kind, operand};
use crate::ui::{Palette, btn, glyph, input, label, space};
use rune::{El, ScrollSpec, col, row};
use serde_json::value::RawValue;
use std::{collections::HashMap, sync::Arc};

pub struct Row {
    pub field: TextEdit,
    pub op: Op,
    pub value: TextEdit,
}
impl Row {
    fn new(field: &str, op: Op, value: &str) -> Self {
        let mut row = Self {
            field: TextEdit::default(),
            op,
            value: TextEdit::default(),
        };
        row.field.replace_text(field);
        row.value.replace_text(value);
        row
    }
    #[cfg(test)]
    pub fn blank_row() -> Self {
        Self::new("", Op::Is, "")
    }
    fn blank(&self) -> bool {
        self.field.text.trim().is_empty() && self.value.text.trim().is_empty()
    }
    /// A row counts once it has everything its comparison needs.
    fn condition(&self) -> Option<Condition> {
        let ready = if self.op.needs_value() {
            !self.value.text.trim().is_empty()
        } else {
            !self.field.text.trim().is_empty()
        };
        ready.then(|| Condition::new(&self.field.text, self.op, &self.value.text))
    }
}
#[derive(Clone, Copy, PartialEq)]
pub enum Menu {
    Field(usize),
    Op(usize),
    Save,
    Columns,
}
#[derive(Default)]
pub struct Panel {
    pub open: bool,
    pub any: bool,
    pub rows: Vec<Row>,
    pub menu: Option<Menu>,
    pub columns: Vec<(String, bool)>,
    suggestions: Vec<String>,
    /// Records left in a fully loaded document.
    shown: usize,
}
impl Panel {
    pub fn build(&self) -> Option<Arc<Filter>> {
        let conditions = self
            .rows
            .iter()
            .filter_map(Row::condition)
            .collect::<Vec<_>>();
        (!conditions.is_empty()).then(|| {
            Arc::new(Filter {
                any: self.any,
                conditions,
            })
        })
    }
    fn active(&self) -> usize {
        self.rows.iter().filter(|r| r.condition().is_some()).count()
    }
}
/// Text that `operand` reads back as this value.
fn spelled(json: &str) -> String {
    match serde_json::from_str::<String>(json) {
        Ok(s) if operand(&s).as_str() == Some(s.as_str()) => s,
        _ => json.to_owned(),
    }
}
impl Document {
    /// Search again only when the conditions in force change, so an unfinished row costs nothing.
    fn apply(&mut self) {
        if self.panel.build() != self.narrowed {
            self.search()
        }
    }
    fn lines(&self) -> bool {
        self.format == Format::Lines
    }
    /// Apply the panel's conditions to a fully loaded document.
    pub fn restrict(&mut self, filter: Option<Arc<Filter>>) {
        if filter != self.narrowed || (filter.is_some() && !self.tree.restricted()) {
            let lines = self.lines();
            self.tree.restrict(filter.as_deref(), lines);
        }
        self.narrowed = filter;
    }
    pub fn count_shown(&mut self) {
        self.panel.shown = if self.narrowed.is_some() || !self.query.is_empty() {
            let lines = self.lines();
            self.tree.ensure_group(lines);
            self.tree.shown(!self.query.is_empty()).count()
        } else {
            0
        }
    }
    pub fn toggle_filter(&mut self) {
        self.panel.open ^= true;
        self.panel.menu = None;
        if self.panel.open && self.panel.rows.is_empty() {
            self.panel.rows.push(Row::new("", Op::Is, ""))
        }
    }
    pub fn toggle_menu(&mut self, menu: Menu) {
        if self.panel.menu == Some(menu) {
            self.panel.menu = None;
            return;
        }
        if matches!(menu, Menu::Field(_)) {
            self.suggest()
        }
        self.panel.menu = Some(menu)
    }
    fn suggest(&mut self) {
        let lines = self.lines();
        let found = self.tree.fields(lines);
        // An over-narrow filter leaves no rows to learn from, so keep earlier names.
        for name in found {
            if !self.panel.suggestions.contains(&name) {
                self.panel.suggestions.push(name)
            }
        }
    }
    fn typed_field(&mut self, i: usize) {
        if self.panel.menu != Some(Menu::Field(i)) {
            self.suggest();
            self.panel.menu = Some(Menu::Field(i))
        }
    }
    pub fn clear_filter(&mut self) {
        self.panel.rows = vec![Row::new("", Op::Is, "")];
        self.panel.menu = None;
        self.apply()
    }
    fn remove_condition(&mut self, i: usize) {
        if i < self.panel.rows.len() {
            self.panel.rows.remove(i);
        }
        if self.panel.rows.is_empty() {
            self.panel.rows.push(Row::new("", Op::Is, ""))
        }
        self.panel.menu = None;
        self.apply()
    }
    /// Add a condition that matches the value in a row of the tree.
    pub fn filter_by(&mut self, id: usize) {
        let lines = self.lines();
        self.tree.ensure_group(lines);
        let Some(field) = self.tree.field(id) else {
            return;
        };
        let value = &self.tree.nodes[id].value;
        let row = if value.starts_with(['[', '{']) {
            Row::new(&field, Op::Exists, "")
        } else {
            Row::new(&field, Op::Is, &spelled(value))
        };
        self.panel.rows.retain(|r| !r.blank());
        self.panel.rows.push(row);
        self.panel.open = true;
        self.panel.menu = None;
        self.apply()
    }
    pub fn can_filter_by(&self, id: usize) -> bool {
        let n = &self.tree.nodes[id];
        !n.partial
            && self
                .tree
                .field(id)
                .is_some_and(|f| !f.is_empty() || !n.value.starts_with(['[', '{']))
    }
    /// Records as the source spells them, in the order of the tree's group.
    fn sources(&self) -> Option<Vec<String>> {
        let text = self.editor.text.trim_start_matches('\u{feff}');
        let group = &self.tree.group;
        let out = match self.format {
            Format::Lines => text
                .lines()
                .map(str::trim)
                .filter(|l| !l.is_empty())
                .map(str::to_owned)
                .collect::<Vec<_>>(),
            Format::Json => {
                let mut path = Vec::new();
                let mut at = self.tree.holder?;
                while let Some(parent) = self.tree.nodes[at].parent {
                    path.push(serde_json::from_str::<String>(&self.tree.nodes[at].key).ok()?);
                    at = parent
                }
                let mut raw: &RawValue = serde_json::from_str(text).ok()?;
                for key in path.iter().rev() {
                    raw = serde_json::from_str::<HashMap<String, &RawValue>>(raw.get())
                        .ok()?
                        .get(key)?
                }
                if raw.get().starts_with('[') {
                    serde_json::from_str::<Vec<&RawValue>>(raw.get())
                        .ok()?
                        .into_iter()
                        .map(|r| r.get().to_owned())
                        .collect()
                } else {
                    let map = serde_json::from_str::<HashMap<String, &RawValue>>(raw.get()).ok()?;
                    group
                        .iter()
                        .map(|id| {
                            let key = serde_json::from_str::<String>(&self.tree.nodes[*id].key);
                            Some(map.get(&key.ok()?)?.get().to_owned())
                        })
                        .collect::<Option<_>>()?
                }
            }
            _ => return None,
        };
        (out.len() == group.len()).then_some(out)
    }
    /// The chosen records of a fully loaded document, with member names where they have one.
    fn chosen(&self) -> Vec<(Option<String>, String)> {
        let sources = self.sources();
        self.tree
            .shown(!self.query.is_empty())
            .filter(|(_, id)| !self.tree.nodes[*id].key.ends_with("(unreadable)"))
            .map(|(i, id)| {
                let key = &self.tree.nodes[id].key;
                (
                    key.starts_with('"').then(|| key.clone()),
                    sources
                        .as_ref()
                        .map_or_else(|| self.tree.content(id), |s| s[i].clone()),
                )
            })
            .collect()
    }
    pub fn choose_columns(&mut self) {
        let names = if let Some(r) = &self.records {
            r.fields().to_vec()
        } else {
            let mut fields = Fields::default();
            for (_, raw) in self.chosen() {
                fields.add(&raw)
            }
            fields.new
        };
        // Columns hidden in the table start out unticked.
        let hidden = |name: &str| {
            self.table.on
                && self
                    .table
                    .columns
                    .iter()
                    .any(|c| c.name == name && !c.shown)
        };
        self.panel.columns = names
            .into_iter()
            .map(|n| {
                let on = !hidden(&n);
                (n, on)
            })
            .collect();
        self.panel.menu = Some(Menu::Columns)
    }
    pub(super) fn save_chosen(
        &self,
        path: PathBuf,
        kind: Kind,
    ) -> std::sync::mpsc::Receiver<Result<(), String>> {
        if let Some(r) = &self.records {
            return r.save(path, kind, &self.query);
        }
        let (send, receive) = std::sync::mpsc::channel();
        let chosen = self.chosen();
        std::thread::spawn(move || {
            let keyed = !chosen.is_empty() && chosen.iter().all(|(key, _)| key.is_some());
            let job = storage::atomic(&path, |out| {
                let mut sink = Sink::new(std::io::BufWriter::new(out), kind, keyed)?;
                for (key, raw) in &chosen {
                    sink.add(key.as_deref(), raw)?
                }
                sink.finish()
            });
            let _ = send.send(job.map_err(|e| e.to_string()));
        });
        receive
    }
    /// Matching records, all records and whether counting continues.
    fn tally(&self) -> (usize, usize, bool) {
        match &self.records {
            Some(r) => (r.count(), r.total(), r.busy()),
            None => (self.panel.shown, self.tree.group.len(), false),
        }
    }
}
impl State {
    fn filter_soon(&mut self) {
        if self.active.panel.build() != self.narrowed {
            self.find_soon()
        }
    }
    fn save_matches(&mut self, kind: Kind) {
        self.active.panel.menu = None;
        if self.exporting.is_some() {
            self.error = Some("Wait for the current export to finish.".into());
            return;
        }
        let stem = Path::new(&self.name)
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        let extension = kind.extension();
        let mut dialog = rfd::FileDialog::new()
            .set_title("Save matching records")
            .add_filter(extension.to_uppercase(), &[extension])
            .set_file_name(format!("{stem}-matches.{extension}"));
        if let Some(dir) = self.path.as_deref().and_then(Path::parent) {
            dialog = dialog.set_directory(dir)
        }
        let Some(path) = dialog.save_file() else {
            return;
        };
        let path = path.canonicalize().unwrap_or(path);
        if self.path.as_ref() == Some(&path)
            || self.tabs.iter().any(|d| d.path.as_ref() == Some(&path))
        {
            self.error = Some("Choose a file that is not open.".into());
            return;
        }
        self.exporting = Some(self.active.save_chosen(path, kind));
        self.error = None;
    }
}

/// Lay out small buttons in lines that fit the narrowest window.
pub fn chips(items: Vec<(usize, El)>) -> El {
    let mut all = col().w_full().gap(5.);
    let mut line = row().gap(5.);
    let mut used = 0;
    for (letters, item) in items {
        let width = letters * 7 + 27;
        if used > 0 && used + width > 610 {
            all = all.child(std::mem::replace(&mut line, row().gap(5.)));
            used = 0;
        }
        line = line.child(item);
        used += width;
    }
    all.child(line)
}
pub fn chip(
    p: Palette,
    key: String,
    name: &str,
    on: bool,
    f: impl Fn(&mut State) + 'static,
) -> (usize, El) {
    let name = if name.chars().count() > 60 {
        name.chars().take(59).chain(['…']).collect()
    } else {
        name.to_owned()
    };
    (
        name.chars().count(),
        row()
            .key(key)
            .role("button")
            .label(name.clone())
            .focusable(true)
            .h(27.)
            .center()
            .px(9.)
            .radius(5.)
            .fill(if on { p.active } else { p.well })
            .hover_fill(p.line)
            .child(label(name, 12., if on { p.accent } else { p.ink }))
            .on_press(f),
    )
}
fn number(n: usize) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',')
        }
        out.push(c)
    }
    out
}
pub fn button(s: &State, p: Palette) -> El {
    let n = s.active.panel.active();
    let name = if n > 0 {
        format!("Filter · {n}")
    } else {
        "Filter".into()
    };
    let b = btn(p, "filter", name, |s| s.active.toggle_filter());
    if n > 0 || s.active.panel.open {
        b.border(1., p.accent)
    } else {
        b
    }
}
fn condition(s: &State, p: Palette, i: usize, r: &Row) -> El {
    let menu = s.active.panel.menu;
    let mut line = row()
        .w_full()
        .center_y()
        .gap(6.)
        .child(
            input(p, &r.field, format!("filter-field-{i}"), "Field")
                .w(190.)
                .on_edit_opt(move |s: &mut State| {
                    s.active.panel.rows.get_mut(i).map(|r| &mut r.field)
                })
                .on_input_change(move |s: &mut State, _| {
                    s.active.typed_field(i);
                    s.filter_soon()
                })
                .on_submit(|s: &mut State, _| {
                    s.active.panel.menu = None;
                    s.search()
                }),
        )
        .child(
            row()
                .key(format!("filter-fields-{i}"))
                .role("button")
                .label("Choose a field")
                .focusable(true)
                .size(27., 31.)
                .center()
                .radius(6.)
                .fill(p.well)
                .hover_fill(p.line)
                .child(glyph("down", p.dim))
                .on_press(move |s: &mut State| s.active.toggle_menu(Menu::Field(i))),
        )
        .child(btn(
            p,
            format!("filter-op-{i}"),
            format!("{} ▾", r.op.name()),
            move |s| s.active.toggle_menu(Menu::Op(i)),
        ));
    if r.op.needs_value() {
        line = line.child(
            input(p, &r.value, format!("filter-value-{i}"), "Value")
                .grow(1.)
                .shrink()
                .on_edit_opt(move |s: &mut State| {
                    s.active.panel.rows.get_mut(i).map(|r| &mut r.value)
                })
                .on_input_change(|s: &mut State, _| {
                    s.active.panel.menu = None;
                    s.filter_soon()
                })
                .on_submit(|s: &mut State, _| {
                    s.active.panel.menu = None;
                    s.search()
                }),
        );
        if !r.value.text.trim().is_empty() && r.op != Op::Contains {
            line = line.child(label(kind(&operand(&r.value.text)), 11., p.dim))
        }
    } else {
        line = line.child(space())
    }
    line = line.child(
        row()
            .key(format!("filter-remove-{i}"))
            .role("button")
            .label("Remove condition")
            .focusable(true)
            .size(27., 27.)
            .center()
            .radius(5.)
            .hover_fill(p.line)
            .child(glyph("close", p.dim))
            .on_press(move |s: &mut State| s.active.remove_condition(i)),
    );
    let mut all = col().w_full().gap(6.).child(line);
    if menu == Some(Menu::Op(i)) {
        all = all.child(chips(
            Op::ALL
                .into_iter()
                .enumerate()
                .map(|(n, op)| {
                    chip(
                        p,
                        format!("filter-op-{i}-{n}"),
                        op.name(),
                        op == r.op,
                        move |s| {
                            if let Some(r) = s.active.panel.rows.get_mut(i) {
                                r.op = op
                            }
                            s.active.panel.menu = None;
                            s.active.apply()
                        },
                    )
                })
                .collect(),
        ))
    }
    if menu == Some(Menu::Field(i)) {
        let typed = r.field.text.trim().to_lowercase();
        let items = s
            .active
            .panel
            .suggestions
            .iter()
            .enumerate()
            .filter(|(_, name)| name.to_lowercase().contains(&typed))
            .take(24)
            .map(|(n, name)| {
                let pick = name.clone();
                chip(
                    p,
                    format!("filter-field-{i}-{n}"),
                    name,
                    *name == r.field.text,
                    move |s| {
                        if let Some(r) = s.active.panel.rows.get_mut(i) {
                            r.field.replace_text(pick.clone())
                        }
                        s.active.panel.menu = None;
                        s.active.apply()
                    },
                )
            })
            .collect::<Vec<_>>();
        if !items.is_empty() {
            all = all.child(chips(items))
        }
    }
    all
}
pub fn view(s: &State, p: Palette) -> El {
    let d = &s.active;
    let panel = &d.panel;
    let mut body = col().w_full().px(18.).pt(2.).pb(12.).gap(8.);
    let mut head =
        row()
            .w_full()
            .center_y()
            .gap(6.)
            .child(label("Show records matching", 13., p.ink));
    for (name, any) in [("all", false), ("any", true)] {
        head = head.child(
            chip(
                p,
                format!("filter-{name}"),
                name,
                panel.any == any,
                move |s| {
                    s.active.panel.any = any;
                    s.active.apply()
                },
            )
            .1,
        )
    }
    if let Some(id) = d.tree.holder.filter(|_| d.records.is_none())
        && id > 0
    {
        head = head.child(
            label(format!("in {}", d.tree.path(id)), 12., p.dim)
                .shrink()
                .truncate_fade(),
        )
    }
    body = body.child(head);
    for (i, r) in panel.rows.iter().enumerate() {
        body = body.child(condition(s, p, i, r))
    }
    let narrowed = d.narrowed.is_some() || !d.query.is_empty();
    let (shown, total, busy) = d.tally();
    let mut foot = row()
        .w_full()
        .center_y()
        .gap(7.)
        .child(btn(p, "filter-add", "+ Add condition", |s| {
            s.active.panel.rows.push(Row::new("", Op::Is, ""));
            s.active.panel.menu = None
        }))
        .child(btn(p, "filter-clear", "Clear filter", |s| {
            s.active.clear_filter()
        }))
        .child(space());
    if narrowed {
        foot = foot.child(
            label(
                if busy {
                    format!("{} found so far…", number(shown))
                } else {
                    format!("{} of {} records", number(shown), number(total))
                },
                13.,
                p.code[1],
            )
            .key("filter-count"),
        );
        if !busy && shown > 0 && s.exporting.is_none() {
            foot = foot.child(btn(p, "filter-save", "Save matches ▾", |s| {
                s.active.toggle_menu(Menu::Save)
            }))
        }
    }
    body = body.child(foot);
    if narrowed && !busy && shown > 0 {
        match panel.menu {
            Some(Menu::Save) => {
                body = body.child(
                    row()
                        .w_full()
                        .gap(6.)
                        .child(space())
                        .child(btn(p, "save-json", "JSON", |s| s.save_matches(Kind::Json)))
                        .child(btn(p, "save-lines", "JSON Lines", |s| {
                            s.save_matches(Kind::Lines)
                        }))
                        .child(btn(p, "save-csv", "CSV…", |s| s.active.choose_columns())),
                )
            }
            Some(Menu::Columns) => body = body.child(columns(p, &panel.columns)),
            _ => (),
        }
    }
    body
}
fn columns(p: Palette, columns: &[(String, bool)]) -> El {
    let on = columns.iter().filter(|c| c.1).count();
    let items = columns
        .iter()
        .enumerate()
        .map(|(i, (name, on))| {
            let name = if name.is_empty() { "value" } else { name };
            chip(p, format!("column-{i}"), name, *on, move |s| {
                if let Some(c) = s.active.panel.columns.get_mut(i) {
                    c.1 ^= true
                }
            })
        })
        .collect::<Vec<_>>();
    let mut head = row().w_full().center_y().gap(6.).child(
        label(
            format!("CSV columns · {on} of {}", columns.len()),
            13.,
            p.ink,
        )
        .grow(1.)
        .shrink(),
    );
    for (key, name, want) in [
        ("columns-all", "All", true),
        ("columns-none", "None", false),
    ] {
        head = head.child(btn(p, key, name, move |s| {
            for c in &mut s.active.panel.columns {
                c.1 = want
            }
        }))
    }
    if on > 0 {
        head = head.child(btn(p, "save-active", "Save CSV", |s| {
            let fields = s
                .active
                .panel
                .columns
                .iter()
                .filter(|c| c.1)
                .map(|c| c.0.clone())
                .collect();
            s.save_matches(Kind::Csv(fields))
        }))
    }
    let list = chips(items);
    col()
        .w_full()
        .gap(7.)
        .child(head)
        .child(if columns.len() > 40 {
            col()
                .key("column-list")
                .w_full()
                .h(150.)
                .scroll(ScrollSpec {
                    stick_bottom: false,
                })
                .child(list)
        } else {
            list
        })
}
