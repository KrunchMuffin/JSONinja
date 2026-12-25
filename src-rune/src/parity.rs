use super::*;
use rune::{Env, Runtime};
use std::fs;

#[test]
fn repair_preserves_dirty_tab_and_original_encoding() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("broken.json");
    fs::write(&path, b"\xef\xbb\xbf{\r\n\"n\":,\r\n\"ok\":false}").unwrap();
    let mut s = State::new();
    s.load(&path);
    let id = s.id;
    assert!(s.editing);
    assert_eq!(s.problem_range(), Some(6..7));
    s.editor
        .replace_text("{\n\"n\":9007199254740993,\n\"ok\":false}");
    s.changed();
    s.preview();
    assert!(s.dirty);
    assert!(!s.editing);
    s.new_tab();
    s.editor.replace_text("true");
    s.changed();
    s.activate(id);
    assert!(s.dirty);
    assert_eq!(s.tree.nodes[1].value, "9007199254740993");
    assert!(s.save(false, false));
    assert_eq!(
        fs::read(&path).unwrap(),
        b"\xef\xbb\xbf{\r\n\"n\":9007199254740993,\r\n\"ok\":false}"
    );
    assert!(!s.dirty);
    assert!(s.tabs[0].dirty);
}
#[test]
fn json_paths_and_search_scopes() {
    let mut state = State::new();
    state.fill(
        r#"{"device.name":{"email":["sam","tom"],"name":"sam","other":"sam"},"sam":0}"#.into(),
        Codec::default(),
    );
    state.scope.mode = 2;
    state.keys.replace_text(" email, NAME");
    state.field.replace_text("Sam");
    state.search();
    assert_eq!(state.tree.hits.len(), 2);
    assert_eq!(
        state.tree.path(state.tree.hits[0]),
        r#"$["device.name"].email[0]"#
    );
    state.scope.mode = 1;
    state.search();
    assert_eq!(state.tree.hits.len(), 1);
    assert_eq!(state.tree.path(state.tree.hits[0]), "$.sam");
    assert_eq!(state.tree.content(0), state.editor.text);
}
#[test]
fn streamed_edit_changes_exactly_one_record() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("items.json");
    let copy = dir.path().join("copy.json");
    let raw = format!(
        "[{}{}  {{\"name\":\"needle\"}}  ,true]",
        " ".repeat(1 << 20),
        "{\"other\":\"needle\"},".repeat(1500)
    );
    fs::write(&path, &raw).unwrap();
    let mut s = State::new();
    s.load(&path);
    s.records.as_mut().unwrap().wait().unwrap();
    s.field.replace_text("needle");
    s.scope.mode = 2;
    s.keys.replace_text("name");
    s.search();
    while s.records.as_ref().unwrap().busy() {
        s.refresh();
        std::thread::yield_now()
    }
    assert_eq!(s.tree.nodes[0].key, "[1500]");
    s.edit();
    assert_eq!(s.editor.text, r#"{"name":"needle"}"#);
    s.editor.replace_text(r#"{"name":"fixed"}"#);
    s.changed();
    s.write(&copy, false).unwrap();
    assert_eq!(fs::read_to_string(&path).unwrap(), raw);
    assert_eq!(
        fs::read_to_string(&copy).unwrap(),
        raw.replace(r#""name":"needle""#, r#""name":"fixed""#)
    );
}
#[test]
fn large_objects_edit_and_export_by_member() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("map.json");
    let copy = dir.path().join("copy.json");
    let raw = format!(
        "{{{}{}\"tail\" : {{\"n\":1e400}} }}\n",
        " ".repeat(1 << 20),
        "\"k\\u0031\":[1.10],".repeat(1500)
    );
    fs::write(&path, &raw).unwrap();
    let mut s = State::new();
    s.load(&path);
    s.records.as_mut().unwrap().wait().unwrap();
    for pretty in [true, false] {
        let r = s.records.as_ref().unwrap();
        r.export(copy.clone(), pretty).recv().unwrap().unwrap();
        assert_eq!(
            fs::read_to_string(&copy).unwrap(),
            formats::reflow(&raw, Format::Json, pretty).unwrap()
        );
    }
    s.navigate(|r| r.count() - 1);
    s.edit();
    assert_eq!(s.editor.text, r#"{"n":1e400}"#);
    s.editor.replace_text("[2]");
    s.changed();
    s.write(&copy, false).unwrap();
    assert_eq!(fs::read_to_string(&path).unwrap(), raw);
    assert_eq!(
        fs::read_to_string(&copy).unwrap(),
        raw.replace(r#"{"n":1e400}"#, "[2]")
    );
}
#[test]
fn wrapped_arrays_scroll_edit_and_export() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("wrapped.json");
    let copy = dir.path().join("copy.json");
    let items = (0..15000)
        .map(|i| format!("{{\"n\":{i}.0,\"pad\":\"{}\"}}", "p".repeat(60)))
        .collect::<Vec<_>>()
        .join(", ");
    let raw =
        format!("{{ \"a\":1, \"list\":[{items}], \"blank\":[], \"data\":{{\"rows\":[{items}]}} }}");
    fs::write(&path, &raw).unwrap();
    let mut s = State::new();
    s.load(&path);
    s.records.as_mut().unwrap().wait().unwrap();
    for pretty in [true, false] {
        let r = s.records.as_ref().unwrap();
        r.export(copy.clone(), pretty).recv().unwrap().unwrap();
        assert!(
            fs::read_to_string(&copy).unwrap()
                == formats::reflow(&raw, Format::Json, pretty).unwrap(),
            "pretty {pretty}"
        );
    }
    let mut rt = Runtime::new(
        s,
        view,
        (960., 660.),
        Env {
            scale: 1.,
            system_dark: true,
        },
    );
    // Folded records keep the scroll distance short.
    rt.state.fold_all(true);
    rt.poll = Some(State::poll);
    rt.frame(0.);
    for direction in [-1., 1.] {
        for _ in 0..90 {
            rt.wheel(450., 360., 120. * direction);
            rt.frame(1. / 60.);
        }
        let start = rt.state.records.as_ref().unwrap().start;
        assert!(
            if direction < 0. {
                start >= 128
            } else {
                start == 0
            },
            "{start}"
        );
    }
    let s = &mut rt.state;
    s.fold_all(true);
    assert_eq!(
        s.tree.visible.len(),
        257,
        "records fold, their container stays open"
    );
    s.fold_all(false);
    s.navigate(|r| r.count() - 1);
    assert_eq!(s.tree.path(0), "$.data");
    assert_eq!(s.tree.path(2), "$.data.rows[14999]");
    // A container row edits the first record inside it.
    for id in [0, 2, 3] {
        s.selected = Some(id);
        s.edit();
        assert!(s.editor.text.starts_with("{\"n\":14999.0"));
        s.cancel_record();
    }
    s.edit();
    s.editor.replace_text("true");
    s.changed();
    s.write(&copy, false).unwrap();
    let saved = fs::read_to_string(&copy).unwrap();
    assert!(saved.ends_with("}, true]} }"));
    assert_eq!(fs::read_to_string(&path).unwrap(), raw);
}
#[test]
fn a_shorter_tree_survives_rows_of_the_previous_one() {
    let mut rt = workspace_runtime();
    let long = format!("[{}0]", "0,".repeat(5000));
    rt.state.fill(long, Codec::default());
    rt.frame(0.02);
    rt.wheel(450., 360., -600.);
    // Change the state without telling the runtime, as a late row request would find it.
    rt.state.tree = crate::tree::Tree::parse("true", false).unwrap();
    rt.frame(0.02);
    rt.wheel(450., 360., -600.);
    rt.frame(0.02);
}
#[test]
fn late_errors_in_mapped_files_open_for_repair() {
    let dir = tempfile::tempdir().unwrap();
    for (name, open, item, close) in [
        ("a.json", "[", "1,", "2 3]"),
        ("o.json", "{", "\"a\":1,", "\"b\" 2}"),
    ] {
        let path = dir.path().join(name);
        let raw = format!("{open}{}{}{close}", " ".repeat(1 << 20), item.repeat(1500));
        fs::write(&path, &raw).unwrap();
        let mut s = State::new();
        s.load(&path);
        assert!(s.records.is_some());
        while s.records.as_ref().is_some_and(Records::busy) {
            s.refresh();
            std::thread::yield_now();
        }
        assert!(s.records.is_none() && s.editing && !s.dirty, "{name}");
        assert!(s.error.is_some());
        assert_eq!(s.editor.text, raw);
        assert_eq!(s.path, Some(path.canonicalize().unwrap()));
    }
}
#[test]
fn editor_and_settings_navigation() {
    let mut rt = Runtime::new(
        State::new(),
        view,
        (960., 660.),
        Env {
            scale: 1.,
            system_dark: true,
        },
    );
    rt.frame(0.);
    let click = |rt: &mut Runtime<State>, key: &str| {
        let (x, y) = rt.find(key).unwrap_or_else(|| panic!("Missing {key}"));
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(0.02);
    };
    click(&mut rt, "apply");
    assert!(rt.state.editing);
    click(&mut rt, "preview");
    assert!(!rt.state.editing);
    click(&mut rt, "settings");
    assert_eq!(rt.state.panel, "Settings");
    click(&mut rt, "theme-1");
    assert_eq!(rt.state.prefs.theme, 1);
    click(&mut rt, "done");
    click(&mut rt, "mode-2");
    assert!(rt.find("keys").is_some());
}
#[test]
fn malformed_lines_and_comment_roundtrip() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("settings.jsonc");
    let src = "{\n // notes\n \"x\": 1,\n}";
    fs::write(&path, src).unwrap();
    let mut s = State::new();
    s.load(&path);
    assert_eq!(s.format, Format::Comments);
    s.edit();
    s.editor.replace_text(src.replace('1', "2"));
    s.changed();
    assert!(s.save(false, false));
    assert_eq!(fs::read_to_string(&path).unwrap(), src.replace('1', "2"));
    s.name = "a.ndjson".into();
    s.fill("{}\ninvalid\ntrue".into(), Codec::default());
    assert!(s.tree.nodes[1].key.contains("unreadable"));
    assert_eq!(s.tree.nodes[2].key, "Line 3");
}

#[test]
fn paste_reuses_an_empty_tab_but_never_a_dirty_one() {
    let mut s = State::new();
    s.new_tab();
    let id = s.id;
    s.paste_text("true".into());
    assert_eq!(s.id, id);
    s.paste_text("false".into());
    assert_ne!(s.id, id);
    s.activate(id);
    assert!(s.dirty);
    assert_eq!(s.editor.text, "true");
}
#[test]
fn tauri_conversion_fixtures() {
    let json = |s: &str| formats::reflow(s, Format::Five, false).unwrap();
    assert_eq!(
        json("{a: 0x1F, b: 'x', c: [.5, 5., +1, -.5e3,],}"),
        r#"{"a":31,"b":"x","c":[0.5,5,1,-0.5e3]}"#
    );
    assert_eq!(
        json("[9007199254740993, 1e400, -0.0, 0x20000000000001]"),
        "[9007199254740993,1e400,-0.0,9007199254740993]"
    );
    assert_eq!(json("{b: 1, a: 1, a: 2}"), r#"{"b":1,"a":1,"a":2}"#);
    for c in ['\r', '\u{2028}', '\u{2029}'] {
        assert_eq!(
            json(&format!("{{// note{c} a: 9007199254740993 /* 1e400 */}}")),
            r#"{"a":9007199254740993}"#
        );
    }
}

#[test]
fn full_export_preserves_every_record_and_numeric_token() {
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path().join("export.json");
    let record = r#"{"n":0.1000000000000000001,"n":9007199254740993}"#;
    let input = format!(
        "[{}{}true]",
        " ".repeat(1 << 20),
        format!("{record},").repeat(1024)
    );
    let (_, r) = Records::open(input, false).unwrap();
    let r = r.unwrap();
    for pretty in [true, false] {
        r.export(out.clone(), pretty).recv().unwrap().unwrap();
        let text = fs::read_to_string(&out).unwrap();
        assert_eq!(
            formats::reflow(&text, Format::Json, false).unwrap(),
            format!("[{}true]", format!("{record},").repeat(1024))
        );
    }
}

fn workspace_runtime() -> Runtime<State> {
    let mut rt = Runtime::new(
        State::new(),
        view,
        (960., 660.),
        Env {
            scale: 1.,
            system_dark: true,
        },
    );
    rt.frame(0.);
    rt
}
#[cfg(not(target_os = "macos"))]
#[test]
fn themed_menu_routes_actions_and_escape() {
    let mut rt = workspace_runtime();
    let click = |rt: &mut Runtime<State>, key: &str| {
        let (x, y) = rt.find(key).unwrap_or_else(|| panic!("Missing {key}"));
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(0.02);
        rt.settle_all();
        rt.frame(0.02);
    };
    click(&mut rt, "app-bar-menu-File-trigger");
    assert!(rt.state.menubar.is_open());
    click(&mut rt, "app-bar-item-Settings");
    assert_eq!(rt.state.panel, "Settings");
    assert!(!rt.state.menubar.is_open());
    rt.key(rune::KeyEvent {
        key: rune::Key::Text("e".into()),
        mods: rune::Mods {
            alt: true,
            ..Default::default()
        },
    });
    rt.frame(0.03);
    assert_eq!(rt.state.menubar.open_menu(), Some("app-bar-menu-Edit"));
    rt.key(rune::KeyEvent {
        key: rune::Key::Escape,
        mods: Default::default(),
    });
    rt.frame(0.04);
    assert!(!rt.state.menubar.is_open());
    assert_eq!(rt.state.panel, "Settings");
    click(&mut rt, "app-bar-menu-Help-trigger");
    click(&mut rt, "app-bar-item-auto-update");
    assert!(!rt.state.prefs.auto_update);
    click(&mut rt, "app-bar-menu-Help-trigger");
    click(&mut rt, "app-bar-item-about");
    assert_eq!(rt.state.panel, "About");
}
#[test]
fn dropped_text_and_files_preserve_unsaved_tabs() {
    let mut rt = workspace_runtime();
    let dir = tempfile::tempdir().unwrap();
    let a = dir.path().join("first.json");
    let b = dir.path().join("other file.jsonl");
    fs::write(&a, "[true]").unwrap();
    fs::write(&b, "1\n2\n").unwrap();
    rt.drop_text("[42]", Some((510., 340.)));
    rt.frame(0.02);
    assert!(rt.state.dirty);
    let id = rt.state.id;
    rt.drop_files(vec![a.clone(), b.clone()], Some((510., 340.)));
    rt.frame(0.04);
    assert_eq!(rt.state.path, Some(b.canonicalize().unwrap()));
    rt.drop_files(vec![a.clone()], Some((510., 340.)));
    rt.frame(0.06);
    assert_eq!(rt.state.path, Some(a.canonicalize().unwrap()));
    rt.state.activate(id);
    assert_eq!(rt.state.editor.text, "[42]");
    assert!(rt.state.dirty);
}

#[cfg(windows)]
#[test]
#[ignore = "uses the OS clipboard on an isolated CI runner"]
fn windows_clipboard_round_trip() {
    assert_eq!(std::env::var("GITHUB_ACTIONS").as_deref(), Ok("true"));
    let mut s = State::new();
    s.copy(r#"{"test":"✓"}"#.into());
    assert_eq!(s.notice, "Copied");
    s.paste();
    assert_eq!(s.editor.text, r#"{"test":"✓"}"#);
    assert!(s.dirty);
}

#[test]
fn shift_enter_navigates_backwards_in_search() {
    let mut rt = workspace_runtime();
    rt.state.fill(
        r#"[{"name":1},{"name":2},{"name":3}]"#.into(),
        Codec::default(),
    );
    rt.state.field.replace_text("name");
    rt.state.search();
    rt.frame(0.02);
    assert_eq!(rt.state.tree.hits.len(), 3);
    let (x, y) = rt.find("query").unwrap();
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    for (shift, index) in [(false, 0), (true, 2), (false, 0)] {
        rt.key(rune::KeyEvent {
            key: rune::Key::Enter,
            mods: rune::Mods {
                shift,
                ..Default::default()
            },
        });
        rt.frame(0.02);
        assert_eq!(rt.state.selected, Some(rt.state.tree.hits[index]));
    }
}
