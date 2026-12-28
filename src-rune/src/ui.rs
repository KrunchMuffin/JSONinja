use super::*;
use crate::storage::{ENCODINGS, Preferences};
use rune::{
    Color, Cx, El, LineCap, ScrollSpec, Shape, TextStyle, Tx, canvas, col, el, hex, row, text,
    text_input,
};
const FONTS: [&str; 5] = [
    "Cascadia Code",
    "Fira Code",
    "JetBrains Mono",
    "Source Code Pro",
    "Monaco",
];
const THEMES: [&str; 4] = ["Midnight", "Light", "GitHub", "Monokai"];
const TOKENS: [&str; 8] = [
    "Keys", "Strings", "Numbers", "Booleans", "Null", "Brackets", "Objects", "Arrays",
];
#[derive(Clone, Copy)]
pub(super) struct Palette {
    pub bg: Color,
    pub bar: Color,
    pub well: Color,
    pub line: Color,
    pub ink: Color,
    pub dim: Color,
    pub accent: Color,
    pub active: Color,
    pub code: [Color; 8],
}
fn c(s: &str) -> Color {
    hex(s).unwrap()
}
impl Palette {
    pub fn new(p: &Preferences) -> Self {
        let base = match p.theme {
            1 => [
                "#fafaf8", "#f0f1ed", "#ffffff", "#d6dcd9", "#242e30", "#586566", "#995000",
                "#ffe5ad",
            ],
            2 => [
                "#ffffff", "#f6f8fa", "#ffffff", "#d0d7de", "#1f2328", "#59636e", "#0969da",
                "#d8edff",
            ],
            3 => [
                "#272822", "#20211c", "#33342c", "#45463e", "#f8f8f2", "#babaa9", "#e6db74",
                "#49483e",
            ],
            _ => [
                "#111723", "#181f2d", "#222b3d", "#2d394e", "#edf2fb", "#a0b0c8", "#ffcb61",
                "#363b44",
            ],
        };
        let [bg, bar, well, line, ink, dim, accent, active] = base.map(c);
        let mut code = match p.theme {
            1 => [
                "#005685", "#297142", "#9f4700", "#7841ad", "#aa3458", "#516461", "#995000",
                "#007678",
            ],
            2 => [
                "#0550ae", "#0a3069", "#953800", "#8250df", "#cf222e", "#59636e", "#6639ba",
                "#116329",
            ],
            3 => [
                "#66d9ef", "#e6db74", "#ae81ff", "#f92672", "#fd971f", "#f8f8f2", "#a6e22e",
                "#66d9ef",
            ],
            _ => [
                "#96caff", "#90dbba", "#ffcb79", "#c6a5ff", "#ff91a2", "#a5b6d3", "#efb981",
                "#76d8db",
            ],
        }
        .map(c);
        for (dst, src) in code.iter_mut().zip(&p.colors) {
            if let Some(x) = hex(src) {
                *dst = x
            }
        }
        Self {
            bg,
            bar,
            well,
            line,
            ink,
            dim,
            accent,
            active,
            code,
        }
    }
}
pub(super) fn label(s: impl Into<String>, size: f32, color: Color) -> El {
    text(s.into()).font(TextStyle::new(size, 510.)).color(color)
}
pub(super) fn mono(p: &Preferences) -> TextStyle {
    let mut f = TextStyle::new(p.size as f32, 450.).mono();
    f.family = rune::Family::Named(FONTS[p.font]);
    f
}
pub(super) fn space() -> El {
    el().grow(1.)
}
fn line(p: Palette) -> El {
    el().h(1.).w_full().fill(p.line)
}
pub(super) fn glyph(name: &str, t: Color) -> El {
    let path = match name {
        "open" => "M2 17V4H9L11 7H21V10 M2 18L5 10H23L20 19H2Z",
        "paste" => "M8 6H4V21H20V6H16 M8 3H16V8H8Z M8 12H16 M8 16H14",
        "new" => "M5 12H19 M12 5V19",
        "save" => "M4 3H16L21 8V21H4Z M8 3V10H16V3 M8 20V14H17V20",
        "edit" => "M4 15L16 3L21 8L9 20L3 21Z M14 5L19 10",
        "validate" => "M3 12L9 18L21 5",
        "format" => "M3 5H20 M8 10H19 M8 15H16 M3 20H19",
        "minify" => "M3 9H21 M3 15H21 M9 2L12 5L15 2 M9 22L12 19L15 22",
        "find" => "M18 10A8 8 0 1 1 2 10A8 8 0 1 1 18 10 M16 16L22 22",
        "settings" => "M3 6H8 M12 6H21 M3 17H13 M17 17H21 M8 3V9H12V3Z M13 14V20H17V14Z",
        "recent" => "M3 10A9 9 0 1 1 5 18 M2 4V10H8 M12 7V13L16 15",
        "copy" => "M8 8H20V21H8Z M4 15V3H16",
        "full" => "M3 9V3H9 M15 3H21V9 M21 15V21H15 M9 21H3V15",
        "close" => "M6 6L18 18 M6 18L18 6",
        "right" => "M9 5L16 12L9 19",
        "down" => "M5 9L12 16L19 9",
        "left" => "M16 5L9 12L16 19",
        _ => "M8 3H5V21H8 M16 3H19V21H16",
    };
    canvas(
        Shape::new()
            .view_box(24., 24.)
            .stroke_svg(path, 1.8, LineCap::Round, t),
    )
    .size(16., 16.)
}
pub(super) fn btn(
    p: Palette,
    key: impl Into<String>,
    name: impl Into<String>,
    f: impl Fn(&mut State) + 'static,
) -> El {
    let name = name.into();
    let key = key.into();
    let primary = matches!(key.as_str(), "open" | "save-active" | "apply" | "install");
    row()
        .key(key)
        .role("button")
        .label(name.clone())
        .focusable(true)
        .h(31.)
        .center()
        .px(10.)
        .radius(6.)
        .fill(if primary { p.accent } else { p.well })
        .hover_fill(if primary {
            p.accent.brightness(1.1)
        } else {
            p.line
        })
        .child(label(name, 13., if primary { p.bg } else { p.ink }))
        .on_press(f)
}
fn action(
    p: Palette,
    key: &'static str,
    name: &'static str,
    hint: &'static str,
    f: impl Fn(&mut State) + 'static,
) -> El {
    row()
        .key(key)
        .label(name)
        .role("button")
        .focusable(true)
        .w_full()
        .center_y()
        .h(35.)
        .radius(6.)
        .px(10.)
        .gap(11.)
        .hover_fill(p.well)
        .child(glyph(key, p.dim))
        .child(label(name, 13., p.ink))
        .child(space())
        .child(label(hint, 11., p.dim))
        .on_press(f)
}
pub(super) fn input(
    p: Palette,
    edit: &TextEdit,
    key: impl Into<String>,
    placeholder: &'static str,
) -> El {
    text_input(edit, TextStyle::new(13., 450.))
        .key(key.into())
        .label(placeholder)
        .color(p.ink)
        .placeholder(placeholder, p.dim)
        .fill(p.bg)
        .border(1., p.line)
        .focus_border(p.accent)
        .px(10.)
        .py(7.)
        .single_line()
        .h(33.)
        .radius(6.)
}
fn bytes(n: u64) -> String {
    if n >= 1_000_000_000 {
        format!("{:.2} GB", n as f64 / 1e9)
    } else if n >= 1_000_000 {
        format!("{:.1} MB", n as f64 / 1e6)
    } else if n >= 1000 {
        format!("{:.1} KB", n as f64 / 1e3)
    } else {
        format!("{n} B")
    }
}
fn logo() -> El {
    thread_local! {
        static LOGO:rune::Pixels={
            let mut png=png::Decoder::new(std::io::Cursor::new(include_bytes!("../../src-tauri/icons/128x128.png"))).read_info().unwrap();
            let mut pixels=vec![0;128*128*4];
            png.next_frame(&mut pixels).unwrap();
            rune::Pixels::from_rgba(128,128,pixels)
        };
    }
    LOGO.with(|pixels| {
        el().size(34., 34.)
            .pixels_fit(pixels, rune::SurfaceFit::Fit)
    })
}
fn rail(s: &State, p: Palette) -> El {
    let mut top = col()
        .w_full()
        .gap(2.)
        .child(
            row().center_y().h(45.).gap(9.).px(10.).child(logo()).child(
                text("JSONinja")
                    .font(TextStyle::new(20., 720.))
                    .color(p.ink),
            ),
        )
        .child(el().h(8.))
        .child(btn(p, "open", "Open file", State::open).w_full())
        .child(el().h(6.))
        .child(action(p, "new", "New tab", "Ctrl T", State::new_tab))
        .child(action(p, "paste", "Paste JSON", "", State::paste))
        .child(action(p, "recent", "Recent files", "", |s| {
            s.toggle("Recent")
        }))
        .child(el().h(8.))
        .child(line(p))
        .child(el().h(8.))
        .child(action(p, "save", "Save", "Ctrl S", |s| {
            s.save(false, false);
        }))
        .child(action(p, "copy", "Save as…", "", |s| {
            s.save(true, false);
        }))
        .child(action(p, "validate", "Validate", "", |s| s.validate()))
        .child(action(p, "format", "Format", "", |s| {
            s.export_or_format(true)
        }))
        .child(action(p, "minify", "Minify", "", |s| {
            s.export_or_format(false)
        }));
    if s.records.is_none() {
        top = top.child(action(p, "encoding", "Encoding", "", |s| {
            s.toggle("Encoding")
        }));
    } else if !s.editing {
        top = top.child(
            label(
                "Format and Minify export the whole document to a separate file.",
                12.,
                p.dim,
            )
            .wrap()
            .padding(10.),
        );
    }
    let bottom = col()
        .w_full()
        .child(
            row()
                .key("full")
                .role("button")
                .label("Full screen")
                .w_full()
                .center_y()
                .h(35.)
                .px(10.)
                .gap(11.)
                .radius(6.)
                .hover_fill(p.well)
                .child(glyph("full", p.dim))
                .child(label("Full screen", 13., p.ink))
                .child(space())
                .child(label("F11", 11., p.dim))
                .on_press(|_: &mut State, t: &mut Tx| t.toggle_full_screen()),
        )
        .child(action(p, "settings", "Settings", "Ctrl ,", |s| {
            s.toggle("Settings")
        }));
    col()
        .w(196.)
        .h_full()
        .fill(p.bar)
        .padding(12.)
        .gap(8.)
        .child(
            col()
                .key("rail-scroll")
                .w_full()
                .grow(1.)
                .shrink()
                .scroll(ScrollSpec {
                    stick_bottom: false,
                })
                .child(top),
        )
        .child(bottom)
}

fn tabs(s: &State, p: Palette) -> El {
    let mut items = Vec::from_iter(s.tabs.iter().chain([&s.active]));
    items.sort_by_key(|d| d.id);
    let mut bar = row().w_full().h(49.).center_y().px(12.).gap(6.).fill(p.bar);
    for d in items {
        let id = d.id;
        let active = id == s.id;
        let name = if d.dirty {
            format!("● {}", d.name)
        } else {
            d.name.clone()
        };
        let tab = row()
            .h(35.)
            .shrink()
            .px(10.)
            .gap(9.)
            .radius(6.)
            .center_y()
            .fill(if active { p.bg } else { p.bar })
            .hover_fill(p.well)
            .child(
                row()
                    .key(format!("tab-{id}"))
                    .role("button")
                    .label(d.name.clone())
                    .focusable(true)
                    .center_y()
                    .gap(9.)
                    .shrink()
                    .child(glyph("json", if active { p.accent } else { p.dim }))
                    .child(
                        label(name, 13., if active { p.ink } else { p.dim })
                            .shrink()
                            .truncate_fade(),
                    )
                    .on_press(move |s: &mut State| s.activate(id)),
            )
            .child(
                row()
                    .key(format!("close-{id}"))
                    .role("button")
                    .label("Close tab")
                    .focusable(true)
                    .center()
                    .size(20., 20.)
                    .radius(4.)
                    .hover_fill(p.line)
                    .child(glyph("close", p.dim))
                    .on_press(move |s: &mut State| s.close(id)),
            );
        bar = bar.child(tab);
    }
    bar.child(
        row()
            .key("plus")
            .center()
            .size(30., 30.)
            .radius(5.)
            .hover_fill(p.well)
            .child(glyph("new", p.dim))
            .on_press(State::new_tab),
    )
    .child(space())
    .child(if s.editing || !s.panel.is_empty() {
        el()
    } else {
        table::switch(s, p)
    })
}
fn mode(s: &State, p: Palette, i: usize, title: &str) -> El {
    let active = s.scope.mode == i;
    row()
        .key(format!("mode-{i}"))
        .label(title)
        .role("button")
        .focusable(true)
        .h(27.)
        .px(7.)
        .center()
        .radius(4.)
        .fill(if active { p.line } else { p.well })
        .hover_fill(p.line)
        .child(label(
            title.to_owned(),
            12.,
            if active { p.accent } else { p.dim },
        ))
        .on_press(move |s: &mut State| {
            s.scope.mode = i;
            s.search()
        })
}
fn search_bar(s: &State, p: Palette) -> El {
    let mut controls = row()
        .w_full()
        .center_y()
        .gap(7.)
        .child(glyph("find", p.dim))
        .child(
            input(p, &s.field, "query", "Find in document")
                .grow(1.)
                .shrink()
                .on_edit(|s: &mut State| &mut s.active.field)
                .on_input_change(|s: &mut State, _| s.find_soon())
                .on_input_key(previous_on_shift_enter)
                .on_submit(|s: &mut State, t| {
                    if s.query != s.field.text.trim() {
                        s.search()
                    }
                    s.move_hit(false, t)
                }),
        )
        .child(
            row()
                .gap(2.)
                .radius(6.)
                .fill(p.well)
                .padding(2.)
                .child(mode(s, p, 0, "All"))
                .child(mode(s, p, 1, "Keys"))
                .child(mode(s, p, 2, "Values")),
        )
        .child(btn(p, "find", "Find", |s| s.search()))
        .child(filtering::button(s, p));
    // The smallest window needs the room when there is nothing to clear.
    if !s.field.text.is_empty() || !s.query.is_empty() {
        controls = controls.child(btn(p, "clear", "Clear", |s| {
            s.field.replace_text("");
            s.search()
        }))
    }
    controls = controls.child(space().grow(0.).w(3.));
    if !s.active.table.on {
        controls = controls
            .child(btn(p, "fold", "Collapse", |s| s.fold_all(true)))
            .child(btn(p, "expand", "Expand", |s| s.fold_all(false)));
    }
    if s.edit_range.is_none() {
        controls = controls.child(btn(
            p,
            "apply",
            if s.records.is_some() {
                "Edit record"
            } else {
                "Edit JSON"
            },
            |s| s.edit(),
        ))
    }
    let mut bar = col().w_full().px(18.).py(12.).gap(8.).child(controls);
    if s.scope.mode == 2 || !s.query.is_empty() {
        let mut second = row().w_full().center_y().gap(7.);
        if s.scope.mode == 2 {
            second = second.child(
                input(p, &s.keys, "keys", "Within keys, e.g. name, email")
                    .grow(1.)
                    .on_edit(|s: &mut State| &mut s.active.keys)
                    .on_input_change(|s: &mut State, _| s.find_soon())
                    .on_submit(|s: &mut State, _| s.search()),
            )
        }
        let count = s.tree.hits.len();
        second = second.child(label(
            format!(
                "{} / {} matches{}",
                if count == 0 {
                    0
                } else {
                    s.hit.min(count - 1) + 1
                },
                count,
                if s.records.is_some() { " in view" } else { "" }
            ),
            12.,
            p.dim,
        ));
        for (key, rev) in [("left", true), ("right", false)] {
            second = second.child(
                row()
                    .key(key)
                    .label(if rev { "Previous match" } else { "Next match" })
                    .role("button")
                    .focusable(true)
                    .size(30., 28.)
                    .radius(5.)
                    .center()
                    .fill(p.well)
                    .hover_fill(p.line)
                    .child(glyph(key, p.ink))
                    .on_press(move |s: &mut State, tx: &mut Tx| s.move_hit(rev, tx)),
            )
        }
        bar = bar.child(second)
    }
    let mut all = col().key("search-bar").w_full().child(bar.key("search"));
    if s.active.panel.open {
        all = all.child(filtering::view(s, p).key("filter-panel"))
    }
    all
}
fn tree_row(s: &State, i: usize) -> El {
    let p = Palette::new(&s.prefs);
    let d = &s.active;
    let a = &s.prefs;
    let Some(&id) = d.tree.visible.get(i) else {
        return el();
    };
    let n = &d.tree.nodes[id];
    let branch = n.end > id + 1;
    let f = mono(a);
    let is_hit = d.tree.hits.binary_search(&id).is_ok();
    let token = match n.value.as_bytes()[0] {
        b'"' => 1,
        b't' | b'f' => 3,
        b'n' => 4,
        b'{' => 6,
        b'[' => 7,
        _ => 2,
    };
    let value_color = if a.rainbow && token >= 6 {
        p.code[[6, 7, 3, 1, 2, 5, 4, 0][n.depth % 8]]
    } else {
        p.code[token]
    };
    let current = s.selected == Some(id);
    let mut r = row()
        .center_y()
        .gap(7.)
        .px(16.)
        .w_full()
        .min_h((a.size as f32 + 10.).max(29.))
        .fill(if current {
            p.active
        } else if a.highlight && is_hit {
            p.accent.alpha(0.13)
        } else {
            p.bg
        })
        .hover_fill(p.well);
    if a.lines {
        r = r.child(
            text((id + 1).to_string())
                .font(TextStyle::new(11.5, 460.).mono())
                .color(if current { p.accent } else { p.dim })
                .w(45.),
        )
    }
    for depth in 0..n.depth.min(14) {
        r = r.child(
            row()
                .w(13.)
                .center()
                .child(el().w(1.).h(29.).fill(if a.rainbow {
                    p.code[[6, 7, 3, 1, 2, 5, 4, 0][depth % 8]].alpha(0.32)
                } else {
                    p.line
                })),
        )
    }
    let mut arrow = row().w(19.).h(25.).center();
    if branch {
        arrow = arrow.child(glyph(
            if n.folded && d.query.is_empty() {
                "right"
            } else {
                "down"
            },
            value_color,
        ));
        if d.query.is_empty() {
            arrow = arrow
                .key(format!("fold-{id}"))
                .role("button")
                .label("Toggle branch")
                .on_press(move |s: &mut State| {
                    s.tree.nodes[id].folded ^= true;
                    s.tree.filter("")
                })
        }
    }
    r = r.child(arrow);
    let key = if a.indices || !n.key.starts_with('[') {
        format!("{}:", n.key)
    } else {
        String::new()
    };
    let mut val = n.value.clone();
    if a.whitespace && token == 1 {
        val = val.replace(' ', "·").replace("\\t", "⇥")
    }
    let mut v = text(val).font(f).color(value_color).shrink();
    let mut k = text(key)
        .font(f)
        .color(if n.key.starts_with('[') {
            p.dim
        } else {
            p.code[0]
        })
        .shrink();
    if a.wrap {
        v = v.wrap_anywhere();
        k = k.wrap_anywhere()
    } else {
        v = v.truncate_fade();
        k = k.truncate_fade()
    }
    let mut data = row()
        .grow(1.)
        .shrink()
        .center_y()
        .gap(7.)
        .min_h(28.)
        .child(k)
        .child(v);
    if a.types {
        data = data.child(label(
            [
                "key", "string", "number", "bool", "null", "bracket", "object", "array",
            ][token],
            11.,
            p.dim,
        ))
    }
    if a.lengths
        && token == 1
        && let Ok(txt) = serde_json::from_str::<String>(&n.value)
    {
        let length = txt.chars().count();
        if length >= a.threshold as usize {
            data = data.child(
                label(format!("{length} chars"), 11., p.dim)
                    .px(6.)
                    .py(2.)
                    .fill(p.well)
                    .radius(4.),
            )
        }
    }
    r = r.child(data.on_press(move |s: &mut State| s.select(id)));
    if current {
        if d.can_filter_by(id) {
            r = r.child(btn(p, "filter-by", "Filter by this", move |s| {
                s.active.filter_by(id)
            }))
        }
        r = r.child(btn(p, "copy-path", "Copy path", State::copy_path));
        // Only part of a mapped container is loaded, so its value cannot be copied whole.
        if !n.partial {
            r = r.child(btn(p, "copy-value", "Copy value", move |s| {
                let content = s.tree.content(id);
                s.copy(content)
            }))
        }
    }
    r
}
fn viewer(s: &State, p: Palette) -> El {
    let mut root = col()
        .w_full()
        .grow(1.)
        .shrink()
        .child(search_bar(s, p))
        .child(line(p));
    if let Some(r) = &s.records
        && r.count() > 0
        && (!r.narrowed() || !r.busy() || !s.tree.records.is_empty())
    {
        let range = if r.busy() {
            format!(
                "{} {}",
                r.count(),
                if r.narrowed() { "so far" } else { "indexed" }
            )
        } else {
            format!(
                "{}–{} of {}",
                r.start + 1,
                (r.start + r.limit).min(r.count()),
                r.count()
            )
        };
        root = root.child(
            row()
                .center_y()
                .w_full()
                .px(16.)
                .py(7.)
                .gap(6.)
                .child(
                    label(
                        format!(
                            "{} {range}",
                            if !r.narrowed() { "Records" } else { "Matches" }
                        ),
                        13.,
                        p.code[1],
                    )
                    .grow(1.)
                    .shrink(),
                )
                .child(btn(p, "first", "First", |s| s.navigate(|_| 0)))
                .child(btn(p, "prev", "Previous", |s| {
                    s.navigate(|r| r.start.saturating_sub(r.limit))
                }))
                .child(btn(p, "next", "Next", |s| {
                    s.navigate(|r| {
                        if r.start + r.limit < r.count() {
                            r.start + r.limit
                        } else {
                            r.start
                        }
                    })
                }))
                .child(btn(p, "last", "Last", |s| {
                    if s.records.as_ref().is_some_and(Records::busy) {
                        s.pending_last = true
                    } else {
                        s.navigate(|r| r.count() - 1)
                    }
                }))
                .child(
                    input(p, &s.jump, "record", "Record #")
                        .w(103.)
                        .on_edit(|s: &mut State| &mut s.active.jump)
                        .on_submit(|s: &mut State, _| s.go()),
                )
                .child(btn(p, "go", "Go", |s| s.go())),
        );
    }
    if s.active.table.on {
        if s.records.is_some() {
            root = root.child(line(p))
        }
        return root.child(table::view(s, p));
    }
    let scroll = s.scroll.clone();
    let generation = s.generation;
    let list = col()
        .key("nodes")
        .growth(rune::GrowthSpec::default())
        .w_full()
        .virtual_rows(
            s.tree.visible.len(),
            29.,
            // Rune may ask about rows of the previous tree before the view is rebuilt.
            |s: &State, i| match s.tree.visible.get(i) {
                Some(id) => format!("node-{id}").into(),
                None => format!("gone-{i}").into(),
            },
            tree_row,
        );
    root.child(
        col()
            .key(format!("scroll-{generation}"))
            .w_full()
            .grow(1.)
            .shrink()
            .scroll(ScrollSpec {
                stick_bottom: false,
            })
            .on_scroll_offset(move |v| scroll.set(Some((generation, v.offset[1], v.max[1]))))
            .child(if s.tree.visible.is_empty() {
                label(
                    if s.records.as_ref().is_some_and(Records::busy) {
                        "Searching…"
                    } else {
                        "No matches. Try a different search or filter."
                    },
                    14.,
                    p.dim,
                )
                .padding(22.)
            } else {
                list
            }),
    )
}
fn editor(s: &State, p: Palette) -> El {
    let mut tools = row()
        .px(16.)
        .h(53.)
        .center_y()
        .gap(9.)
        .child(glyph("edit", p.accent))
        .child(label(
            if s.edit_range.is_some() {
                "Edit record"
            } else {
                "Source editor"
            },
            14.,
            p.ink,
        ))
        .child(space());
    tools = tools.child(
        input(p, &s.source_find, "source-find", "Find in source")
            .w(168.)
            .on_edit(|s: &mut State| &mut s.active.source_find)
            .on_input_key(previous_on_shift_enter)
            .on_submit(|s: &mut State, t| s.find_source(false, t)),
    );
    for (key, reverse) in [("left", true), ("right", false)] {
        tools = tools.child(
            row()
                .key(key)
                .role("button")
                .label(if reverse { "Previous" } else { "Next" })
                .center()
                .size(28., 28.)
                .radius(5.)
                .fill(p.well)
                .hover_fill(p.line)
                .child(glyph(key, p.ink))
                .on_press(move |s: &mut State, t: &mut Tx| s.find_source(reverse, t)),
        )
    }
    if s.edit_range.is_some() {
        tools = tools.child(btn(p, "cancel", "Cancel", |s| s.cancel_record()))
    } else {
        tools = tools.child(btn(p, "preview", "View tree", |s| s.preview()))
    }
    tools = tools.child(btn(
        p,
        "save-active",
        if s.edit_range.is_some() {
            "Save copy"
        } else {
            "Save"
        },
        |s| {
            s.save(false, false);
        },
    ));
    let mut area = text_input(&s.editor, mono(&s.prefs).lh(s.prefs.size as f32 * 1.6))
        .key(format!("editor-{}", s.id))
        .label("Document source")
        .placeholder("Type or paste JSON here…", p.dim)
        .return_inserts_newline(true)
        .color(p.ink)
        .padding(17.)
        .w_full()
        .grow(1.)
        .shrink()
        .fill(p.bg)
        .on_edit(|s: &mut State| &mut s.active.editor)
        .on_input_change(|s: &mut State, _| s.changed());
    let src = &s.editor.text;
    if src.len() < 200_000 {
        area = area.spans(formats::colors(src, &p.code));
    }
    if let Some(range) = s.problem_range() {
        area = area
            .text_highlight(rune::TextHighlight::new(
                range.clone(),
                p.code[4].alpha(0.42),
            ))
            .span_ring(range.start, range.end, p.code[4], 1.);
    }
    col()
        .grow(1.)
        .shrink()
        .w_full()
        .child(tools)
        .child(line(p))
        .child(area)
}
fn options(s: &State, p: Palette) -> El {
    let mut page = col().w_full().gap(9.).padding(20.);
    match s.panel {
        "About" => {
            page = page
                .child(
                    row().gap(12.).center_y().child(logo()).child(
                        text("JSONinja")
                            .font(TextStyle::new(24., 680.))
                            .color(p.ink),
                    ),
                )
                .child(label(
                    format!(
                        "{}  ·  Rune  ·  {} {}",
                        env!("CARGO_PKG_VERSION"),
                        std::env::consts::OS,
                        std::env::consts::ARCH
                    ),
                    14.,
                    p.accent,
                ))
                .child(label(
                    "View and edit JSON, JSON Lines, JSONC and JSON5.",
                    15.,
                    p.ink,
                ))
                .child(line(p))
                .child(label("DAB Worx Inc.   ·   MIT License", 13., p.dim))
                .child(label("JSON5 parsing by json5", 13., p.dim))
                .child(
                    row()
                        .gap(8.)
                        .child(btn(p, "releases", "Release notes", |s| {
                            if let Err(e) = open::that(updates::RELEASES) {
                                s.error = Some(e.to_string())
                            }
                        }))
                        .child(btn(p, "about-update", "Check for updates", |s| {
                            s.updates.check(true)
                        })),
                );
        }
        workspace::MORE_APPS => {
            for entry in &s.more.entries {
                page = page.child(row().w_full().child(more_app(entry, p)))
            }
        }
        "Recent" => {
            if s.prefs.recent.is_empty() {
                page = page.child(label("Open a document to add it here.", 14., p.dim))
            }
            for (i, path) in s.prefs.recent.iter().enumerate() {
                let path = path.clone();
                page = page.child(btn(
                    p,
                    format!("file-{i}"),
                    path.display().to_string(),
                    move |s| s.load(&path),
                ))
            }
            page = page.child(btn(p, "forget", "Clear recent files", |s| {
                s.prefs.recent.clear();
                s.persist()
            }));
        }
        "Encoding" => {
            page = page.child(label("Reload source using", 14., p.dim));
            for (i, encoding) in ENCODINGS.iter().enumerate() {
                page = page.child(btn(p, format!("encoding-{i}"), *encoding, move |s| {
                    s.reload(i)
                }))
            }
            page = page.child(btn(p, "utf8", "Save as UTF-8…", |s| {
                s.save(true, true);
            }));
        }
        _ => {
            let prefs = &s.prefs;
            let mut themes = row().w_full().gap(7.);
            for (i, theme) in THEMES.iter().enumerate() {
                themes = themes.child(btn(
                    p,
                    format!("theme-{i}"),
                    format!("{}{}", if prefs.theme == i { "✓ " } else { "" }, theme),
                    move |s| {
                        s.prefs.theme = i;
                        s.persist()
                    },
                ))
            }
            page = page
                .child(label("Appearance", 16., p.ink))
                .child(themes)
                .child(
                    row()
                        .center_y()
                        .gap(10.)
                        .child(label("Font", 13., p.dim))
                        .child(btn(p, "font", FONTS[prefs.font], |s| {
                            s.prefs.font = (s.prefs.font + 1) % 5;
                            s.persist()
                        }))
                        .child(btn(p, "smaller", "−", |s| {
                            s.prefs.size = (s.prefs.size - 1).max(10);
                            s.persist()
                        }))
                        .child(label(format!("{} px", prefs.size), 13., p.ink))
                        .child(btn(p, "bigger", "+", |s| {
                            s.prefs.size = (s.prefs.size + 1).min(24);
                            s.persist()
                        })),
                );
            let mut grid = col().gap(6.);
            macro_rules! flag {
                ($name:ident,$title:expr) => {
                    btn(
                        p,
                        stringify!($name),
                        format!("{}  {}", if prefs.$name { "✓" } else { "○" }, $title),
                        |s| {
                            s.prefs.$name = !s.prefs.$name;
                            s.persist()
                        },
                    )
                    .grow(1.)
                };
            }
            grid = grid
                .child(
                    row()
                        .gap(7.)
                        .child(flag!(lines, "Line numbers"))
                        .child(flag!(wrap, "Word wrap"))
                        .child(flag!(rainbow, "Rainbow brackets")),
                )
                .child(
                    row()
                        .gap(7.)
                        .child(flag!(indices, "Array indices"))
                        .child(flag!(types, "Data types"))
                        .child(flag!(lengths, "String lengths")),
                )
                .child(
                    row()
                        .gap(7.)
                        .child(flag!(whitespace, "Whitespace"))
                        .child(flag!(highlight, "Highlight matches"))
                        .child(flag!(expand, "Auto-expand")),
                )
                .child(
                    row()
                        .gap(7.)
                        .child(flag!(stats, "Statistics"))
                        .child(flag!(path, "Path display"))
                        .child(flag!(auto_update, "Automatic updates")),
                );
            page = page
                .child(grid)
                .child(
                    row()
                        .center_y()
                        .gap(9.)
                        .child(label("String length threshold", 13., p.dim))
                        .child(btn(p, "shorter", "−", |s| {
                            s.prefs.threshold = (s.prefs.threshold - 1).max(10);
                            s.persist()
                        }))
                        .child(label(format!("{}", prefs.threshold), 13., p.ink))
                        .child(btn(p, "longer", "+", |s| {
                            s.prefs.threshold = (s.prefs.threshold + 1).min(100);
                            s.persist()
                        })),
                )
                .child(line(p))
                .child(label("Syntax colors", 16., p.ink))
                .child(
                    row()
                        .center_y()
                        .gap(8.)
                        .child(el().size(19., 19.).radius(5.).fill(p.code[s.token]))
                        .child(btn(p, "token", TOKENS[s.token], |s| {
                            s.token = (s.token + 1) % 8;
                            s.color.replace_text(s.prefs.colors[s.token].clone())
                        }))
                        .child(
                            input(p, &s.color, "hex", "#RRGGBB")
                                .w(112.)
                                .on_edit(|s: &mut State| &mut s.color),
                        )
                        .child(btn(p, "apply", "Apply", |s| {
                            let v = s.color.text.trim();
                            if hex(v).is_some() || v.is_empty() {
                                s.prefs.colors[s.token] = v.into();
                                s.persist();
                                s.error = None
                            } else {
                                s.error = Some("Enter a valid hex color.".into())
                            }
                        }))
                        .child(btn(p, "reset", "Reset settings", |s| {
                            s.prefs = Preferences {
                                recent: s.prefs.recent.clone(),
                                ..Default::default()
                            };
                            s.color.replace_text("");
                            s.persist()
                        })),
                )
                .child(line(p))
                .child(label(
                    format!("JSONinja {} · Rune", env!("CARGO_PKG_VERSION")),
                    15.,
                    p.ink,
                ))
                .child(
                    row()
                        .gap(7.)
                        .child(btn(p, "update", "Check for updates", |s| {
                            s.updates.check(true)
                        }))
                        .child(btn(p, "notes", "Release notes", |s| {
                            if let Err(e) = open::that(updates::RELEASES) {
                                s.error = Some(e.to_string())
                            }
                        })),
                );
            #[cfg(windows)]
            {
                page = page.child(
                    row()
                        .gap(7.)
                        .child(btn(p, "associate", "Register in Default apps…", |s| {
                            desktop::integration(s, true)
                        }))
                        .child(btn(p, "remove", "Remove integration", |s| {
                            desktop::integration(s, false)
                        })),
                );
            }
        }
    }
    col()
        .grow(1.)
        .shrink()
        .w_full()
        .child(
            row()
                .center_y()
                .h(52.)
                .px(20.)
                .child(
                    text(if s.panel == workspace::MORE_APPS {
                        s.more.title.clone()
                    } else {
                        s.panel.to_owned()
                    })
                    .font(TextStyle::new(19., 660.))
                    .color(p.ink),
                )
                .child(space())
                .child(btn(p, "done", "Done", |s| s.panel = "")),
        )
        .child(line(p))
        .child(
            col()
                .key(format!("options-scroll-{}", s.panel))
                .grow(1.)
                .shrink()
                .w_full()
                .scroll(ScrollSpec {
                    stick_bottom: false,
                })
                .child(page),
        )
}
/// One of our other apps, with room for its description to wrap
fn more_app(entry: &more_apps::Entry, p: Palette) -> El {
    let app = entry.app.clone();
    let mut icon = el().size(32., 32.);
    if let Some(pixels) = &entry.icon {
        icon = icon.pixels_fit(pixels, rune::SurfaceFit::Fit)
    }
    row()
        .key(format!("app-{}", app.id))
        .role("button")
        .label(app.name.clone())
        .focusable(true)
        .w(0.)
        .grow(1.)
        .gap(10.)
        .padding(8.)
        .radius(6.)
        .hover_fill(p.well)
        .child(icon)
        .child(
            col()
                .grow(1.)
                .shrink()
                .gap(2.)
                .child(label(app.name.clone(), 13., p.ink))
                .child(label(app.description.clone(), 12., p.dim).wrap()),
        )
        .on_press(move |s: &mut State| {
            if let Err(e) = more_apps::open(&app) {
                s.error = Some(e)
            }
        })
}
fn status(s: &State, p: Palette) -> El {
    let mut bar = row()
        .w_full()
        .h(33.)
        .px(14.)
        .gap(12.)
        .center_y()
        .fill(p.bar)
        .child(label(s.format.label(), 12., p.accent))
        .child(label(bytes(s.bytes), 12., p.dim));
    if s.prefs.stats {
        let t = &s.tree;
        bar = bar.child(
            label(
                if s.editing {
                    format!(
                        "Line {}   ·   {} bytes",
                        s.editor.line_of_byte(s.editor.focus) + 1,
                        s.editor.text.len()
                    )
                } else {
                    if s.selected.is_some() || !s.notice.is_empty() {
                        format!("{} nodes", t.nodes.len())
                    } else {
                        t.summary(s.records.is_some())
                    }
                },
                12.,
                p.dim,
            )
            .shrink()
            .truncate_fade(),
        );
    }
    if !s.notice.is_empty() {
        bar = bar.child(label(s.notice.clone(), 12., p.code[1]).shrink())
    }
    if s.exporting.is_some() {
        bar = bar.child(label("Exporting…", 12., p.accent))
    }
    if s.pending_last {
        bar = bar.child(label("Indexing before jump…", 12., p.accent))
    } else if s.records.as_ref().is_some_and(Records::busy) {
        bar = bar.child(label(
            if !s.records.as_ref().is_some_and(Records::narrowed) {
                "Indexing…"
            } else {
                "Searching…"
            },
            12.,
            p.accent,
        ))
    }
    bar = bar.child(space());
    if s.prefs.path && !s.editing {
        bar = bar.child(
            label(
                s.selected
                    .map(|id| s.tree.path(id))
                    .unwrap_or_else(|| "$".into()),
                12.,
                p.ink,
            )
            .shrink()
            .truncate_fade()
            .key("path")
            .on_press(State::copy_path),
        )
    }
    bar.child(
        label(ENCODINGS[s.codec.encoding], 12., p.dim)
            .key("status-encoding")
            .on_press(|s: &mut State| s.toggle("Encoding")),
    )
    .child(label(if s.codec.crlf { "CRLF" } else { "LF" }, 12., p.dim))
    .children(s.shows_more_apps().then(|| {
        label("More apps", 12., p.dim)
            .key("more-apps")
            .role("button")
            .focusable(true)
            .on_press(|s: &mut State| s.toggle(workspace::MORE_APPS))
    }))
}
pub fn view(s: &State, _: &mut Cx<State>) -> El {
    let p = Palette::new(&s.prefs);
    let mut main = col()
        .grow(1.)
        .shrink()
        .h_full()
        .fill(p.bg)
        .child(tabs(s, p));
    if !s.updates.message.is_empty() {
        let mut update = row().px(16.).py(6.).center_y().gap(8.).fill(p.well).child(
            label(s.updates.message.clone(), 13., p.ink)
                .grow(1.)
                .shrink(),
        );
        if !s.updates.version.is_empty() && !s.updates.busy() {
            update = update.child(btn(
                p,
                "install",
                if s.updates.ready.is_some() {
                    "Install and quit"
                } else {
                    "Download"
                },
                |s| {
                    if s.updates.ready.is_some() {
                        if s.allow_exit() {
                            match s.updates.install() {
                                Ok(()) => s.installing = true,
                                Err(e) => s.error = Some(e),
                            }
                        }
                    } else {
                        s.updates.download()
                    }
                },
            ))
        }
        main = main.child(update.child(btn(p, "dismiss", "Dismiss", |s| {
            s.prefs.dismissed = s.updates.version.clone();
            s.updates.message.clear();
            s.persist()
        })))
    }
    if let Some(msg) = s.error.as_ref().or(s.warning.as_ref()) {
        let mut error = row()
            .center_y()
            .px(15.)
            .py(6.)
            .gap(9.)
            .fill(p.code[4].alpha(0.12))
            .child(label(msg.clone(), 13., p.code[4]).wrap().grow(1.).shrink());
        if s.editing {
            error = error.child(
                row()
                    .key("locate")
                    .center()
                    .px(9.)
                    .h(27.)
                    .fill(p.well)
                    .child(label("Go to error", 12., p.ink))
                    .on_press(|s: &mut State, t: &mut Tx| {
                        s.locate_error();
                        t.focus(format!("editor-{}", s.id), true)
                    }),
            )
        }
        main = main.child(error.child(btn(p, "dismiss-error", "×", |s| {
            s.error = None;
            s.warning = None
        })))
    }
    main = main
        .child(if !s.panel.is_empty() {
            options(s, p)
        } else if s.editing {
            editor(s, p)
        } else {
            viewer(s, p)
        })
        .child(line(p))
        .child(status(s, p));
    let workspace = row()
        .w_full()
        .grow(1.)
        .shrink()
        .fill(p.bg)
        .child(rail(s, p))
        .child(el().w(1.).h_full().fill(p.line))
        .child(main)
        .on_drop_files(|s: &mut State, paths, _| {
            for path in paths {
                s.load(path)
            }
        })
        .on_drop_text(|s: &mut State, t, _| s.paste_text(t.to_owned()));
    #[cfg(target_os = "macos")]
    return workspace.h_full();
    #[cfg(not(target_os = "macos"))]
    {
        let mut kit = rune_kit::Kit::neutral(matches!(s.prefs.theme, 0 | 3));
        let colors = &mut kit.c;
        colors.bg_base = p.bg;
        colors.layer_01 = p.bar;
        colors.layer_02 = p.well;
        colors.std_border = p.line;
        colors.text_base = p.ink;
        colors.text_muted = p.dim;
        colors.text_accent = p.accent;
        colors.hover = p.active;
        colors.pressed = p.active;
        let mut layer = Vec::new();
        let menu = rune_kit::Menubar::from_menu_items(
            "app-bar",
            &desktop::menu_items(Some(s)),
            &s.menubar,
            |s: &mut State| &mut s.menubar,
        )
        .alt_activation(true)
        .build(&kit, &mut layer);
        let bar = row()
            .fill(p.bar)
            .w_full()
            .px(6.)
            .py(2.)
            .center_y()
            .child(menu);
        rune_kit::root(
            col()
                .w_full()
                .h_full()
                .child(bar)
                .child(line(p))
                .child(workspace),
            layer,
        )
    }
}

fn previous_on_shift_enter(s: &mut State, ev: &rune::KeyEvent, tx: &mut Tx) -> bool {
    if ev.mods.shift && matches!(ev.key, rune::Key::Enter) {
        s.move_hit(true, tx);
        return true;
    }
    false
}
