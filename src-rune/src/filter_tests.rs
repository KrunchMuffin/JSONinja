//! Filtering through the workspace, for loaded and mapped documents.
use super::*;
use crate::{export::Kind, filter::Op};
use rune::{Env, Runtime};
use serde_json::Value;
use std::fs;

fn add(s: &mut State, field: &str, op: Op, value: &str) {
    if s.active.panel.rows.is_empty() || s.active.panel.build().is_some() {
        s.active.panel.rows.push(filtering::Row::blank_row())
    }
    let row = s.active.panel.rows.last_mut().unwrap();
    row.field.replace_text(field);
    row.op = op;
    row.value.replace_text(value);
}
fn settle(s: &mut State) {
    s.search();
    while s.records.as_ref().is_some_and(Records::busy) {
        s.active.refresh();
        std::thread::yield_now()
    }
    assert!(s.error.is_none(), "{:?}", s.error);
}
fn keys(s: &State) -> Vec<String> {
    let t = &s.tree;
    let roots = if t.records.is_empty() {
        t.group.iter().filter(|id| t.visible.contains(id)).collect()
    } else {
        t.records.iter().collect::<Vec<_>>()
    };
    roots
        .into_iter()
        .map(|id| t.nodes[*id].key.clone())
        .collect()
}
fn save(s: &State, kind: Kind) -> String {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("out");
    s.active
        .save_chosen(path.clone(), kind)
        .recv()
        .unwrap()
        .unwrap();
    fs::read_to_string(path).unwrap()
}
fn typed(text: &str, name: &str) -> State {
    let mut s = State::new();
    s.name = name.into();
    s.fill(text.into(), Codec::default());
    assert!(s.error.is_none(), "{:?}", s.error);
    s
}

#[test]
fn loaded_documents_filter_and_save() {
    let mut s = typed(
        r#"{"v":1,"data":{"rows":[{"id":1.0,"r":"a"},{"id":2,"r":"\u0062"},{"id":3,"r":"b"}]}}"#,
        "a.json",
    );
    add(&mut s, "r", Op::Is, "b");
    settle(&mut s);
    assert_eq!(keys(&s), ["[1]", "[2]"]);
    assert_eq!(s.tree.hits.len(), 2);
    assert_eq!(
        save(&s, Kind::Lines),
        "{\"id\":2,\"r\":\"\\u0062\"}\n{\"id\":3,\"r\":\"b\"}\n"
    );
    add(&mut s, "id", Op::Greater, "2");
    settle(&mut s);
    assert_eq!(keys(&s), ["[2]"]);
    s.active.panel.any = true;
    settle(&mut s);
    assert_eq!(keys(&s), ["[1]", "[2]"]);
    // Find looks only at what the filter leaves, and saving follows both.
    s.field.replace_text("3");
    settle(&mut s);
    assert_eq!(
        save(&s, Kind::Csv(vec!["id".into(), "r".into()])),
        "\u{feff}id,r\r\n3,b\r\n"
    );
    s.field.replace_text("1.0");
    settle(&mut s);
    assert!(s.tree.visible.is_empty());
    s.field.replace_text("");
    s.active.clear_filter();
    assert_eq!(keys(&s).len(), 3);
    assert!(s.tree.hits.is_empty() && !s.tree.restricted());
}

#[test]
fn filter_choices_survive_edits_and_formats() {
    let mut s = typed("{\"k\":{\"on\":true},\"j\":{\"on\":false}}", "a.json");
    s.active.select(4);
    assert!(s.active.can_filter_by(4));
    s.active.filter_by(4);
    assert_eq!(keys(&s), ["\"j\""]);
    assert_eq!(save(&s, Kind::Json), "{\n  \"j\": {\"on\":false}\n}\n");
    s.edit();
    s.editor
        .replace_text("{\"k\":{\"on\":false},\"j\":{\"on\":false}}");
    s.changed();
    s.preview();
    assert_eq!(keys(&s).len(), 2);

    let mut s = typed("// note\n[{a: 1, b: 'x'}, {a: 2}]", "a.json5");
    add(&mut s, "b", Op::Missing, "");
    settle(&mut s);
    assert_eq!(save(&s, Kind::Json), "[\n  {\"a\":2}\n]\n");

    let mut s = typed("{\"a\":1}\n\nbroken\n{\"a\":\"x \"}\n", "a.jsonl");
    s.warning = None;
    add(&mut s, "a", Op::Exists, "");
    settle(&mut s);
    assert_eq!(keys(&s), ["Line 1", "Line 4"]);
    assert_eq!(save(&s, Kind::Lines), "{\"a\":1}\n{\"a\":\"x \"}\n");
    // Spaces and lookalikes are quoted so the condition means the same value.
    let id = s
        .tree
        .nodes
        .iter()
        .position(|n| n.value == "\"x \"")
        .unwrap();
    s.active.filter_by(id);
    assert_eq!(s.active.panel.rows.last().unwrap().value.text, "\"x \"");
    assert_eq!(keys(&s), ["Line 4"]);
}

#[test]
fn mapped_documents_filter_edit_and_save() {
    let dir = tempfile::tempdir().unwrap();
    let record = |i: usize| {
        format!(
            "{{\"n\":{i}.0,\"even\":{},\"at\":{{\"zone\":\"z{}\"}},\"pad\":\"{}\"}}",
            i.is_multiple_of(2),
            i % 10,
            "p".repeat(500)
        )
    };
    let list = (0..3000).map(record).collect::<Vec<_>>();
    let keyed = (0..3000)
        .map(|i| format!("\"k{i}\":{}", record(i)))
        .collect::<Vec<_>>();
    for (name, text, key) in [
        ("a.json", format!("[{}]", list.join(",")), "[2998]"),
        (
            "w.json",
            format!("{{\"v\":1,\"items\":[{}],\"t\":2}}", list.join(",\n")),
            "[2998]",
        ),
        ("o.json", format!("{{{}}}", keyed.join(",")), "\"k2998\""),
        ("l.jsonl", list.join("\n"), "Line 2999"),
    ] {
        let path = dir.path().join(name);
        fs::write(&path, &text).unwrap();
        let mut s = State::new();
        s.load(&path);
        s.records.as_mut().unwrap().wait().unwrap();
        add(&mut s, "at.zone", Op::Is, "z8");
        add(&mut s, "even", Op::Is, "true");
        add(&mut s, "n", Op::Greater, "1500");
        settle(&mut s);
        assert_eq!(s.records.as_ref().unwrap().count(), 150, "{name}");
        assert_eq!(s.tree.records.len(), 150, "{name}");
        assert_eq!(s.tree.hits.len(), 450, "{name}");
        assert_eq!(keys(&s).last().unwrap(), key);

        let json = serde_json::from_str::<Value>(&save(&s, Kind::Json)).unwrap();
        if name == "o.json" {
            assert_eq!(json.as_object().unwrap().len(), 150);
            assert_eq!(json["k2998"]["n"].to_string(), "2998.0");
        } else {
            assert_eq!(json.as_array().unwrap().len(), 150);
            assert_eq!(json[149]["n"].to_string(), "2998.0");
        }
        assert_eq!(save(&s, Kind::Lines).lines().count(), 150);
        let fields = s.records.as_ref().unwrap().fields().to_vec();
        assert_eq!(fields, ["n", "even", "at", "pad"]);
        let csv = save(&s, Kind::Csv(vec!["n".into(), "at.zone".into()]));
        assert_eq!(csv.lines().count(), 151);
        assert!(csv.ends_with("2998.0,z8\r\n"));

        // Editing a filtered record changes that record and keeps the filter.
        s.navigate(|r| r.count() - 1);
        s.edit();
        assert!(s.editor.text.starts_with("{\"n\":2998.0"));
        s.editor.replace_text("{\"n\":0}");
        s.changed();
        let copy = dir.path().join(format!("copy-{name}"));
        s.write(&copy, false).unwrap();
        settle(&mut s);
        assert_eq!(s.records.as_ref().unwrap().count(), 149);
        assert_eq!(
            fs::read_to_string(&copy).unwrap(),
            text.replace(&record(2998), "{\"n\":0}")
        );
    }
}

#[test]
fn matches_scroll_across_windows_and_arrive_early() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("a.json");
    let text = (0..60000)
        .map(|i| format!("{{\"n\":{i},\"odd\":{}}}", i % 2 == 1))
        .collect::<Vec<_>>()
        .join(",");
    fs::write(&path, format!("[{text}]")).unwrap();
    let mut s = State::new();
    s.load(&path);
    add(&mut s, "odd", Op::Is, "true");
    s.search();
    let mut early = false;
    while s.records.as_ref().unwrap().busy() {
        s.active.refresh();
        early |= s.records.as_ref().unwrap().busy() && !s.tree.records.is_empty();
        std::thread::yield_now()
    }
    assert!(early, "no matches appeared before the scan finished");
    assert_eq!(s.tree.records.len(), 256);
    s.fold_all(true);
    let mut rt = runtime(s);
    for _ in 0..90 {
        rt.wheel(450., 400., -120.);
        rt.frame(1. / 60.);
    }
    let start = rt.state.records.as_ref().unwrap().start;
    assert!(start >= 128, "{start}");
    assert_eq!(rt.state.tree.nodes[0].key, format!("[{}]", start * 2 + 1));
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
#[test]
fn panel_builds_a_filter_from_clicks() {
    let mut rt = runtime(typed(
        r#"[{"id":1,"where":{"city":"Kanata"}},{"id":2,"where":{"city":"Ottawa"}}]"#,
        "a.json",
    ));
    let click = |rt: &mut Runtime<State>, key: &str| {
        let (x, y) = rt.find(key).unwrap_or_else(|| panic!("Missing {key}"));
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(0.02);
        rt.settle_all();
        rt.frame(0.02);
    };
    click(&mut rt, "filter");
    click(&mut rt, "filter-fields-0");
    // Suggestions list the nearest fields first.
    click(&mut rt, "filter-field-0-2");
    assert_eq!(rt.state.active.panel.rows[0].field.text, "where.city");
    // An unfinished condition must not start a search.
    let generation = rt.state.generation;
    click(&mut rt, "filter-op-0");
    click(&mut rt, "filter-op-0-2");
    assert_eq!(rt.state.generation, generation);
    assert_eq!(rt.state.active.panel.rows[0].op, Op::Contains);
    rt.state.active.panel.rows[0].value.replace_text("kan");
    click(&mut rt, "find");
    assert_eq!(keys(&rt.state), ["[0]"]);
    click(&mut rt, "filter-save");
    click(&mut rt, "save-csv");
    assert_eq!(
        rt.state.active.panel.columns,
        [("id".into(), true), ("where".into(), true)]
    );
    click(&mut rt, "column-1");
    assert!(!rt.state.active.panel.columns[1].1);
    click(&mut rt, "columns-none");
    assert!(rt.find("save-active").is_none());
    click(&mut rt, "filter-add");
    click(&mut rt, "filter-remove-1");
    click(&mut rt, "filter-remove-0");
    assert_eq!(keys(&rt.state).len(), 2);
    assert_eq!(rt.state.active.panel.rows.len(), 1);
    click(&mut rt, "filter");
    assert!(rt.find("filter-add").is_none());
}

#[test]
fn closing_releases_mapped_files() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = State::new();
    for name in ["a.json", "b.json"] {
        let path = dir.path().join(name);
        fs::write(&path, format!("[{}1]", "1,".repeat(1 << 20))).unwrap();
        s.load(&path);
        s.search();
    }
    #[cfg(windows)]
    let claimed = {
        let id = format!("jsoninja-rune-test-{}", std::process::id());
        assert!(rune::single_instance(&id));
        move || {
            fs::read_dir(r"\\.\pipe\")
                .unwrap()
                .flatten()
                .any(|p| p.file_name().to_string_lossy().contains(&id))
        }
    };
    #[cfg(windows)]
    assert!(claimed());
    assert!(s.allow_exit());
    s.release_files();
    #[cfg(windows)]
    assert!(!claimed(), "a closing app still answers new launches");
    for name in ["a.json", "b.json"] {
        // Workers notice the closed channel at their next batch.
        let path = dir.path().join(name);
        let start = std::time::Instant::now();
        while fs::write(&path, "[]").is_err() {
            assert!(start.elapsed().as_secs() < 20, "{name} stayed locked");
            std::thread::sleep(std::time::Duration::from_millis(20))
        }
    }
}
