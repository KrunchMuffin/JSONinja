#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]
mod apps_feed;
mod desktop;
mod export;
mod filter;
mod filtering;
mod formats;
mod more_apps;
mod records;
mod storage;
mod table;
mod ui;
mod updates;
mod workspace;
use formats::Format;
use rune::{AppSpec, TextEdit};
use std::path::PathBuf;
use storage::Codec;
use ui::view;
use workspace::State;
mod source;
mod tree;
use records::Records;
#[cfg(test)]
mod benchmark;
#[cfg(test)]
mod filter_tests;
#[cfg(test)]
mod parity;
#[cfg(test)]
mod table_tests;

use std::path::Path;
use tree::Tree;

const DEMO: &str = r#"{
  "workspace": "JSONinja",
  "version": "3.0.0-beta.4",
  "documents": [
    {"name": "observations.json", "records": 74000000, "indexed": true},
    {"name": "settings.jsonc", "records": 1, "indexed": false}
  ],
  "preferences": {
    "theme": "Midnight",
    "showIndices": true,
    "indent": 2
  },
  "lastError": null
}"#;

type ScrollSample = std::rc::Rc<std::cell::Cell<Option<(usize, f32, f32)>>>;
struct Document {
    id: usize,
    path: Option<PathBuf>,
    modified: Option<std::time::SystemTime>,
    codec: Codec,
    format: Format,
    bytes: u64,
    editor: TextEdit,
    source_find: TextEdit,
    editing: bool,
    dirty: bool,
    warning: Option<String>,
    edit_range: Option<std::ops::Range<u64>>,
    scope: tree::Scope,
    keys: TextEdit,
    selected: Option<usize>,
    hit: usize,
    notice: String,
    validate_at: Option<std::time::Instant>,
    search_at: Option<std::time::Instant>,
    name: String,
    tree: Tree,
    field: TextEdit,
    query: String,
    error: Option<String>,
    generation: usize,
    records: Option<Records>,
    jump: TextEdit,
    scroll: ScrollSample,
    previous: Option<(usize, f32)>,
    pending_last: bool,
    panel: filtering::Panel,
    table: table::Table,
    /// The conditions in force, once complete.
    narrowed: Option<std::sync::Arc<filter::Filter>>,
}
impl Document {
    fn new() -> Self {
        Self {
            id: 0,
            source_find: TextEdit::default(),
            path: None,
            modified: None,
            codec: Codec::default(),
            format: Format::Json,
            bytes: DEMO.len() as u64,
            editor: {
                let mut e = TextEdit::default();
                e.replace_text(DEMO);
                e
            },
            editing: false,
            dirty: false,
            warning: None,
            edit_range: None,
            scope: Default::default(),
            keys: TextEdit::default(),
            selected: None,
            hit: 0,
            notice: String::new(),
            validate_at: None,
            search_at: None,
            name: "example.json".into(),
            tree: Tree::parse(DEMO, false).unwrap(),
            field: TextEdit::default(),
            query: String::new(),
            error: None,
            generation: 0,
            records: None,
            jump: TextEdit::default(),
            scroll: Default::default(),
            previous: None,
            pending_last: false,
            panel: Default::default(),
            table: Default::default(),
            narrowed: None,
        }
    }
    fn refresh(&mut self) -> bool {
        let Some(r) = self.records.as_mut() else {
            return false;
        };
        if !r.poll() {
            return false;
        }
        if r.bad() > 0 {
            self.warning = Some(format!(
                "{} unreadable records · Select a flagged row to repair it.",
                r.bad()
            ))
        }
        if let Some(error) = r.error() {
            let error = error.to_owned();
            self.pending_last = false;
            if !self.repair_mapped() {
                self.error = Some(error);
            }
        } else if self.pending_last && !r.busy() {
            self.navigate(|r| r.count().saturating_sub(1));
        } else if r.narrowed() && r.start == 0 && self.tree.records.len() < r.limit.min(r.count()) {
            // Fill the first page as matches arrive, keeping folds already set.
            match r.page(0, &self.query) {
                Ok(mut t) => {
                    for (from, to) in self.tree.nodes.iter().zip(&mut t.nodes) {
                        to.folded = from.folded
                    }
                    t.scoped(&self.query, &self.scope);
                    self.tree = t;
                    self.sync_table()
                }
                Err(e) => self.error = Some(e),
            }
        }
        true
    }
    fn poll_doc(&mut self, _: f64, tx: &mut rune::Tx) -> bool {
        let changed = self.refresh() | self.reveal(tx);
        let Some(r) = self.records.as_ref() else {
            return changed;
        };
        if r.busy() {
            tx.wake_after(std::time::Duration::from_millis(75));
        }
        let Some((generation, y, max)) = self.scroll.take() else {
            return changed;
        };
        let old_y = self
            .previous
            .replace((generation, y))
            .filter(|(g, _)| *g == generation)
            .map_or(0., |(_, v)| v);
        if generation != self.generation
            || max < 100.
            || !self.query.is_empty()
            || self.error.is_some()
        {
            return changed;
        }
        let step = r.limit / 2;
        let start = r.start;
        let forward = y > old_y && y > max - 80. && start + r.limit < r.count();
        let backward = y < old_y && y < 80. && start > 0;
        if !forward && !backward {
            return changed;
        }
        let next = if forward {
            start + step
        } else {
            start.saturating_sub(step)
        };
        let mut tree = match r.page(next, "") {
            Ok(tree) => tree,
            Err(e) => {
                self.error = Some(e);
                return true;
            }
        };
        // Carry folds across the overlap, then rebase the bounded scroll surface.
        let a = &self.tree.records;
        let b = &tree.records;
        let delta = next.abs_diff(start);
        let (old, new) = if forward { (delta, 0) } else { (0, delta) };
        if a.len() <= old || b.len() <= new {
            return changed;
        }
        let (from, to) = (a[old], b[new]);
        for (from, to) in self.tree.nodes[from..].iter().zip(&mut tree.nodes[to..]) {
            to.folded = from.folded;
        }
        tree.filter("");
        let removed = self.tree.visible.partition_point(|i| *i < from);
        let inserted = tree.visible.partition_point(|i| *i < to);
        // A table has one row for each record, however much the tree shows of it.
        let moved = if self.table.on {
            new as f32 - old as f32
        } else {
            inserted as f32 - removed as f32
        };
        let target = (y + moved * 29.).max(0.);
        self.records.as_mut().unwrap().start = next;
        self.previous = Some((generation, target));
        self.selected = None;
        self.tree = tree;
        self.sync_table();
        let x = if self.table.on { self.sideways() } else { 0. };
        tx.scroll_to_instant(self.scroll_key(), x, target);
        true
    }
    fn search(&mut self) {
        self.pending_last = false;
        self.hit = 0;
        self.selected = None;
        self.search_at = None;
        self.scope.keys = if self.scope.mode == 2 {
            self.keys
                .text
                .split(',')
                .map(|s| s.trim().to_lowercase())
                .filter(|s| !s.is_empty())
                .collect()
        } else {
            vec![]
        };
        let query = self.field.text.trim().to_owned();
        let filter = self.panel.build();
        if let Some(r) = &mut self.records {
            r.scope = self.scope.clone();
            r.filter = filter.clone();
            self.narrowed = filter;
            match r.search(&query) {
                Ok(tree) => self.tree = tree,
                Err(e) => {
                    self.error = Some(e);
                    return;
                }
            }
        } else {
            self.restrict(filter);
            self.tree.scoped(&query, &self.scope)
        }
        self.query = query;
        if self.records.is_none() {
            self.count_shown()
        }
        self.error = None;
        self.jump.replace_text("");
        self.generation += 1;
        self.sync_table()
    }
    fn navigate(&mut self, target: impl FnOnce(&Records) -> usize) {
        self.pending_last = false;
        let Some(r) = &mut self.records else { return };
        let pos = target(r).min(r.count().saturating_sub(1));
        match r.page(pos, &self.query) {
            Ok(tree) => {
                self.selected = None;
                self.hit = 0;
                self.tree = tree;
                r.start = pos;
                self.error = None;
                self.jump.replace_text("");
                self.generation += 1;
                self.sync_table()
            }
            Err(e) => self.error = Some(e),
        }
    }
    fn go(&mut self) {
        let count = self.records.as_ref().map_or(0, Records::count);
        match self.jump.text.trim().parse::<usize>() {
            Ok(i) if (1..=count).contains(&i) => self.navigate(|_| i - 1),
            _ => self.error = Some(format!("Enter a record number from 1 to {count}.")),
        }
    }
    fn fold_all(&mut self, fold: bool) {
        if !self.query.is_empty() {
            self.field.replace_text("");
            self.search();
        }
        for n in &mut self.tree.nodes {
            n.folded = fold && !n.partial && (self.records.is_some() || n.depth > 0);
        }
        self.field.replace_text("");
        self.tree.filter("");
        self.generation += 1;
    }
}
fn main() {
    desktop::launch();
}
#[test]
fn scroll_across_windows() {
    let mut s = State::new();
    let source = format!("[{}{}true]", " ".repeat(1024 * 1024), "null,".repeat(1200));
    (s.active.tree, s.active.records) = Records::open(source, false).unwrap();
    let mut rt = rune::Runtime::new(
        s,
        view,
        (960., 660.),
        rune::Env {
            system_dark: true,
            scale: 1.,
        },
    );
    rt.poll = Some(State::poll);
    rt.frame(0.);
    for direction in [-1., 1.] {
        for _ in 0..110 {
            rt.wheel(450., 360., 120. * direction);
            rt.frame(1. / 60.);
        }
        let start = rt.state.records.as_ref().unwrap().start;
        if direction < 0. {
            assert!(start >= 256, "no forward shift: {start}")
        } else {
            assert_eq!(start, 0)
        }
    }
}

#[test]
fn navigate_across_pages() {
    let source = format!("[{}{}true]", " ".repeat(1024 * 1024), "null,".repeat(600));
    let mut s = State::new();
    (s.active.tree, s.active.records) = Records::open(source, false).unwrap();
    let mut rt = rune::Runtime::new(
        s,
        view,
        (960., 660.),
        rune::Env {
            system_dark: true,
            scale: 1.,
        },
    );
    rt.frame(0.);
    let click = |rt: &mut rune::Runtime<State>, key: &str| {
        let (x, y) = rt.find(key).unwrap();
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(0.02);
        while rt.state.records.as_ref().is_some_and(Records::busy) {
            rt.state.refresh();
            std::thread::yield_now();
        }
        rt.frame(0.02);
        rt.state.tree.nodes[0].key.clone()
    };
    assert_eq!(click(&mut rt, "next"), "[256]");
    assert_eq!(click(&mut rt, "prev"), "[0]");
    rt.state.jump.replace_text("513");
    assert_eq!(click(&mut rt, "go"), "[512]");
    rt.state.jump.replace_text("602");
    assert_eq!(click(&mut rt, "go"), "[512]");
    assert!(rt.state.error.is_some());
    assert_eq!(click(&mut rt, "last"), "[600]");
    assert_eq!(click(&mut rt, "first"), "[0]");
    rt.state.field.replace_text("true");
    assert_eq!(click(&mut rt, "find"), "[600]");
    assert_eq!(click(&mut rt, "clear"), "[0]");
}

#[test]
fn open_and_navigate() {
    use rune::{Env, Runtime};
    let mut state = State::new();
    state.load(Path::new("../package.json"));
    assert_eq!(state.name, "package.json");
    state.load(Path::new("missing-cargo-test.json"));
    assert!(state.error.is_some());
    assert_eq!(state.name, "package.json");
    let mut rt = Runtime::new(
        state,
        view,
        (960., 660.),
        Env {
            system_dark: true,
            scale: 1.,
        },
    );
    rt.frame(0.);
    let mut click = |key: &str| {
        let (x, y) = rt.find(key).unwrap();
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(0.02);
        rt.state.tree.visible.len()
    };
    let collapsed = click("fold");
    assert!(click("expand") > collapsed);
    rt.state.field.replace_text("tauri");
    let (x, y) = rt.find("find").unwrap();
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    rt.frame(0.02);
    assert_eq!(rt.state.query, "tauri");
    assert!(!rt.state.tree.visible.is_empty());
    assert!(rt.state.tree.visible.len() < rt.state.tree.nodes.len());
}
