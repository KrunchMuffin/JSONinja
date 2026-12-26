//! The table over loaded and mapped documents.
use super::*;
use rune::{Env, Runtime};
use std::fs;

fn typed(text: &str, name: &str) -> State {
    let mut s = State::new();
    s.name = name.into();
    s.fill(text.into(), Codec::default());
    assert!(s.error.is_none(), "{:?}", s.error);
    s
}
fn runtime(s: State) -> Runtime<State> {
    let mut rt = Runtime::new(
        s,
        view,
        (960., 660.),
        Env {
            scale: 1.,
            system_dark: true,
        },
    );
    rt.poll = Some(State::poll);
    rt.frame(0.);
    rt
}
fn click(rt: &mut Runtime<State>, key: &str) {
    let (x, y) = rt.find(key).unwrap_or_else(|| panic!("Missing {key}"));
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    rt.frame(0.02);
    rt.settle_all();
    rt.frame(0.02);
}
fn names(s: &State) -> Vec<&str> {
    let columns = &s.active.table.columns;
    columns.iter().map(|c| c.name.as_str()).collect()
}
fn labels(s: &State) -> Vec<&str> {
    let rows = &s.active.table.rows;
    rows.iter()
        .map(|id| s.tree.nodes[*id].key.as_str())
        .collect()
}

#[test]
fn loaded_records_become_rows() {
    let mut s = typed(
        r#"{"v":1,"rows":[{"a":1,"b":"x"},{"b":"y","c":{"d":[1,2]}},7]}"#,
        "a.json",
    );
    s.active.show_table(true);
    assert_eq!(labels(&s), ["[0]", "[1]", "[2]"]);
    assert_eq!(names(&s), ["a", "b", "c", ""]);
    // Filters and Find narrow the rows but not the columns.
    let id = s
        .tree
        .nodes
        .iter()
        .position(|n| n.value == "\"y\"")
        .unwrap();
    s.active.filter_by(id);
    assert_eq!(labels(&s), ["[1]"]);
    assert_eq!(s.active.table.columns.len(), 4);
    s.active.clear_filter();
    s.field.replace_text("x");
    s.search();
    assert_eq!(labels(&s), ["[0]"]);
    // Editing the source follows through, and hidden columns stay hidden.
    s.active.table.columns[1].shown = false;
    s.edit();
    s.editor.replace_text(r#"{"rows":[{"b":1,"z":2},{"b":3}]}"#);
    s.changed();
    s.preview();
    assert_eq!(names(&s), ["b", "z"]);
    assert!(!s.active.table.columns[0].shown);

    let mut s = typed("{\"a\":1}\nbroken\n{\"a\":2}", "a.jsonl");
    s.active.show_table(true);
    assert_eq!(labels(&s), ["Line 1", "Line 2 (unreadable)", "Line 3"]);
    let mut s = typed("true", "a.json");
    s.active.show_table(true);
    assert_eq!((labels(&s), names(&s)), (vec!["$"], vec![""]));
    let mut s = typed("[]", "a.json");
    s.active.show_table(true);
    assert!(s.active.table.rows.is_empty());
}

#[test]
fn wide_records_start_with_some_columns() {
    let fields = (0..700)
        .map(|i| format!("\"f{i}\":{i}"))
        .collect::<Vec<_>>();
    let mut s = typed(&format!("[{{{}}}]", fields.join(",")), "a.json");
    s.active.show_table(true);
    assert_eq!(s.active.table.columns.len(), 500);
    assert_eq!(
        s.active.table.columns.iter().filter(|c| c.shown).count(),
        30
    );
    let mut rt = runtime(s);
    click(&mut rt, "columns");
    click(&mut rt, "hide-columns");
    click(&mut rt, "show-column-3");
    let shown = rt.state.active.table.columns.iter().filter(|c| c.shown);
    assert_eq!(shown.map(|c| c.name.as_str()).collect::<Vec<_>>(), ["f3"]);
}

#[test]
fn clicks_select_resize_and_return_to_the_tree() {
    let rows = (0..200)
        .map(|i| format!("{{\"id\":{i},\"at\":{{\"zone\":{{\"deep\":[{i}]}}}}}}"))
        .collect::<Vec<_>>();
    let mut rt = runtime(typed(&format!("[{}]", rows.join(",")), "a.json"));
    click(&mut rt, "view-table");
    assert_eq!(rt.state.active.table.rows.len(), 200);
    let id = rt.state.active.table.rows[4] + 1;
    click(&mut rt, &format!("cell-{id}"));
    assert_eq!(rt.state.selected, Some(id));
    assert_eq!(rt.state.tree.path(id), "$[4].id");

    let before = rt.state.active.table.columns[0].width;
    let (x, y) = rt.find("column-size-0").unwrap();
    rt.pointer_down(x, y);
    rt.pointer_move(x + 60., y);
    rt.frame(0.02);
    rt.pointer_up(x + 60., y);
    rt.frame(0.02);
    let after = rt.state.active.table.columns[0].width;
    assert!((after - before - 60.).abs() < 2., "{before} {after}");

    // A value far down the list opens in the tree, unfolded and on screen.
    let record = rt.state.active.table.rows[150];
    for _ in 0..34 {
        rt.wheel(500., 400., -120.);
        rt.frame(1. / 60.);
        rt.settle_all();
    }
    rt.frame(0.02);
    click(&mut rt, &format!("cell-{}", record + 2));
    click(&mut rt, "show-in-tree");
    for _ in 0..6 {
        rt.frame(0.05);
    }
    assert!(!rt.state.active.table.on);
    assert_eq!(rt.state.selected, Some(record + 2));
    let (_, y) = rt.find(&format!("node-{}", record + 2)).unwrap();
    assert!((150. ..620.).contains(&y), "{y}");
}

#[test]
fn mapped_windows_scroll_by_record() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("a.json");
    let rows = (0..4000)
        .map(|i| {
            let extra = if i > 2000 { ",\"late\":true" } else { "" };
            format!(
                "{{\"n\":{i},\"odd\":{},\"pad\":\"{}\"{extra}}}",
                i % 2,
                "p".repeat(300)
            )
        })
        .collect::<Vec<_>>();
    fs::write(&path, format!("{{\"items\":[{}]}}", rows.join(","))).unwrap();
    let mut s = State::new();
    s.load(&path);
    s.records.as_mut().unwrap().wait().unwrap();
    s.active.show_table(true);
    assert_eq!(names(&s), ["n", "odd", "pad"]);
    let mut rt = runtime(s);
    let top = |rt: &Runtime<State>| {
        let s = &rt.state;
        let y = rt.scroll_offset_f64(&s.active.scroll_key()).unwrap().1;
        s.records.as_ref().unwrap().start as f64 + y / 29.
    };
    // The record on screen moves steadily, even as the window behind it shifts.
    let mut last = top(&rt);
    let mut shifted = false;
    for _ in 0..90 {
        rt.wheel(500., 400., -120.);
        rt.frame(1. / 60.);
        rt.settle_all();
        rt.frame(1. / 60.);
        let now = top(&rt);
        assert!(now >= last && now - last < 12., "{last} {now}");
        shifted |= rt.state.records.as_ref().unwrap().start > 0;
        last = now;
    }
    assert!(shifted);
    click(&mut rt, "last");
    assert_eq!(labels(&rt.state), ["[3999]"]);
    assert_eq!(names(&rt.state), ["n", "odd", "pad", "late"]);
    let record = rt.state.active.table.rows[0];
    rt.state.active.selected = Some(record + 1);
    rt.state.edit();
    assert!(rt.state.editor.text.starts_with("{\"n\":3999"));
}

#[test]
fn matches_in_far_columns_come_into_view() {
    let record = |i: usize| {
        let fields = (0..14)
            .map(|f| format!("\"field{f}\":\"value {f} of {i}\""))
            .collect::<Vec<_>>();
        format!("{{{}}}", fields.join(","))
    };
    let rows = (0..80).map(record).collect::<Vec<_>>();
    let mut rt = runtime(typed(&format!("[{}]", rows.join(",")), "a.json"));
    click(&mut rt, "view-table");
    let label = |rt: &Runtime<State>, row: usize| {
        let id = rt.state.active.table.rows[row];
        rt.find(&format!("record-{id}")).unwrap().0
    };
    let left = label(&rt, 0);
    let look = |rt: &mut Runtime<State>, text: &str| {
        rt.state.field.replace_text(text);
        click(rt, "find");
        click(rt, "right");
        let id = rt.state.selected.unwrap();
        let (x, y) = rt.find(&format!("cell-{id}")).unwrap();
        assert!(
            (left..960.).contains(&x) && (100. ..640.).contains(&y),
            "{x} {y}"
        );
        rt.state.active.sideways()
    };
    assert!(look(&mut rt, "value 13 of 60") > 400.);
    // The record labels stay put while the columns move.
    assert!((label(&rt, 0) - left).abs() < 1.);
    assert!(look(&mut rt, "value 0 of 70") < 50.);
}
