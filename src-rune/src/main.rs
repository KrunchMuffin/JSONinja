#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]
mod tree;
use rune::{
    AppSpec, Cx, El, ScrollSpec, TextEdit, TextStyle, col, oklch, row, text, text_input, tok,
};
use std::path::Path;
use tree::Tree;

const DEMO: &str = r#"{
  "project":"JSONinja",
  "runtime":"Rune",
  "readOnly":true,
  "documents":[
    {"name":"settings.json","bytes":812},
    {"name":"events.jsonl","bytes":1048576}
  ],
  "preferences":{"theme":"Midnight","showIndices":true,"indent":2},
  "lastError":null
}"#;

struct State {
    name: String,
    tree: Tree,
    field: TextEdit,
    query: String,
    error: Option<String>,
    generation: usize,
}
impl State {
    fn new() -> Self {
        Self {
            name: "example.json".into(),
            tree: Tree::parse(DEMO, false).unwrap(),
            field: TextEdit::default(),
            query: String::new(),
            error: None,
            generation: 0,
        }
    }
    fn load(&mut self, path: &Path) {
        let name = path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        let ext = path
            .extension()
            .unwrap_or_default()
            .to_string_lossy()
            .to_ascii_lowercase();
        match std::fs::read_to_string(path)
            .map_err(|e| e.to_string())
            .and_then(|src| Tree::parse(&src, matches!(ext.as_str(), "jsonl" | "ndjson")))
        {
            Ok(tree) => {
                self.tree = tree;
                self.name = name;
                self.error = None;
                self.field.replace_text("");
                self.search();
            }
            Err(e) => self.error = Some(format!("{name} — {e}")),
        }
    }
    fn search(&mut self) {
        self.query = self.field.text.trim().to_owned();
        self.tree.filter(&self.query);
        self.generation += 1;
    }
    fn fold_all(&mut self, fold: bool) {
        for n in &mut self.tree.nodes {
            n.folded = fold && n.depth > 0;
        }
        self.field.replace_text("");
        self.search();
    }
}
fn button(key: &'static str, label: &'static str, action: fn(&mut State)) -> El {
    let t = tok::theme(true);
    let primary = key == "open";
    row()
        .key(key)
        .role("button")
        .label(label)
        .focusable(true)
        .center()
        .h(34.)
        .px(14.)
        .radius(7.)
        .fill(if primary {
            oklch(0.81, 0.14, 169.)
        } else {
            t.card
        })
        .hover_fill(if primary {
            oklch(0.9, 0.12, 169.)
        } else {
            t.hover
        })
        .child(
            text(label)
                .font(TextStyle::new(13., 600.))
                .color(if primary { t.bg } else { t.text }),
        )
        .on_press(action)
}
// Give Rune break opportunities inside long URLs and hashes. Keep the
// original strings intact for matching.
fn display_text(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for (i, c) in raw.chars().enumerate() {
        if i > 0 && i % 24 == 0 {
            out.push('\u{200b}');
        }
        out.push(c);
    }
    out
}
fn tree_row(s: &State, i: usize) -> El {
    let t = tok::theme(true);
    let id = s.tree.visible[i];
    let n = &s.tree.nodes[id];
    let branch = n.end > id + 1;
    let mark = if !branch {
        ""
    } else if n.folded && s.query.is_empty() {
        "+"
    } else {
        "−"
    };
    let font = TextStyle::new(14., 450.).mono();
    let hue = match n.value.as_bytes()[0] {
        b'"' => 162.,
        b't' | b'f' => 303.,
        b'n' => 15.,
        b'[' | b'{' => 245.,
        _ => 78.,
    };
    let mut line = row()
        .w_full()
        .min_h(29.)
        .center_y()
        .gap(9.)
        .px(18.)
        .hover_fill(t.hover)
        .child(
            text((id + 1).to_string())
                .font(font)
                .w(54.)
                .color(t.text_secondary),
        )
        .child(
            text(mark)
                .font(font)
                .w(15. + n.depth as f32 * 18.)
                .color(t.text)
                .pl(n.depth as f32 * 18.),
        )
        .child(
            text(format!("{}:", display_text(&n.key)))
                .shrink()
                .wrap()
                .font(font)
                .color(oklch(0.81, 0.10, 240.)),
        )
        .child(
            text(display_text(&n.value))
                .shrink()
                .wrap()
                .font(font)
                .color(oklch(0.84, 0.12, hue)),
        );
    if branch && s.query.is_empty() {
        line = line.on_press(move |s: &mut State| {
            s.tree.nodes[id].folded ^= true;
            s.tree.filter("");
        });
    }
    line
}
fn view(s: &State, _: &mut Cx<State>) -> El {
    let t = tok::theme(true);
    let mint = oklch(0.81, 0.14, 169.);
    let top = row()
        .w_full()
        .center_y()
        .padding(16.)
        .gap(12.)
        .fill(t.card)
        .child(text("JSONinja").font(tok::type_::TITLE).color(mint))
        .child(text(s.name.clone()).color(t.text).grow(1.).shrink())
        .child(
            text("READ ONLY")
                .font(TextStyle::new(11., 600.))
                .color(t.text_secondary),
        )
        .child(button("open", "Open file", |s| {
            if let Some(path) = rfd::FileDialog::new()
                .add_filter("JSON", &["json", "jsonl", "ndjson"])
                .pick_file()
            {
                s.load(&path)
            }
        }));
    let tools = row()
        .w_full()
        .padding(14.)
        .gap(8.)
        .center_y()
        .child(
            text_input(&s.field, tok::type_::BODY)
                .key("query")
                .label("Find keys or values")
                .placeholder("Find keys or values", t.text_secondary)
                .color(t.text)
                .grow(1.)
                .shrink()
                .h(34.)
                .px(10.)
                .radius(7.)
                .fill(t.card)
                .focus_border(mint)
                .on_edit(|s: &mut State| &mut s.field)
                .on_submit(|s: &mut State, _| s.search()),
        )
        .child(button("find", "Find", State::search))
        .child(button("clear", "Clear", |s| {
            s.field.replace_text("");
            s.search()
        }))
        .child(button("fold", "Collapse", |s| s.fold_all(true)))
        .child(button("expand", "Expand", |s| s.fold_all(false)));
    let mut root = col().w_full().h_full().fill(t.bg).child(top).child(tools);
    if let Some(e) = &s.error {
        root = root.child(
            text(e.clone())
                .wrap()
                .color(oklch(0.8, 0.15, 25.))
                .padding(12.),
        );
    }
    let list = col()
        .key("nodes")
        .growth(rune::GrowthSpec::default())
        .w_full()
        .virtual_rows(
            s.tree.visible.len(),
            29.,
            |s: &State, i| format!("node-{}", s.tree.visible[i]).into(),
            tree_row,
        );
    let body = col()
        .key(format!("scroll-{}", s.generation))
        .w_full()
        .grow(1.)
        .shrink()
        .scroll(ScrollSpec {
            stick_bottom: false,
        })
        .child(if s.tree.visible.is_empty() {
            text("No matches").padding(18.).color(t.text_secondary)
        } else {
            list
        });
    let status = if s.query.is_empty() {
        "Tree".into()
    } else {
        format!("Matches and parents for “{}”", s.query)
    };
    root.child(body).child(
        row()
            .w_full()
            .fill(t.card)
            .padding(12.)
            .gap(16.)
            .child(
                text(format!(
                    "{} of {} nodes",
                    s.tree.visible.len(),
                    s.tree.nodes.len()
                ))
                .color(mint),
            )
            .child(text(status).color(t.text_secondary)),
    )
}
fn main() {
    rune::run(AppSpec::new(
        "JSONinja · Rune",
        (960., 660.),
        || {
            let mut s = State::new();
            if let Some(path) = std::env::var_os("JSONINJA_FILE") {
                s.load(Path::new(&path));
            }
            s
        },
        view,
    ));
}

#[test]
fn open_and_navigate() {
    use rune::{Env, Runtime};
    let mut state = State::new();
    state.load(Path::new("../package.json"));
    assert_eq!(state.name, "package.json");
    state.load(Path::new("Cargo.toml"));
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
