use super::*;
use rune::{App, CloseResponse, Key, KeyEvent, MenuItem, QuitResponse, Tx};
const ID: &str = "com.dabworx.jsoninja.rune";
fn keys(s: &mut State, ev: &KeyEvent, tx: &mut Tx) -> bool {
    match ev.key {
        Key::Command('t' | 'n') => s.new_tab(),
        Key::Command('o') => s.open(),
        Key::Command('s') => {
            s.save(ev.mods.shift, false);
        }
        Key::Command('q') => tx.request_quit(),
        Key::Command('w') => s.close(s.id),
        Key::Command('e') => s.fold_all(ev.mods.shift),
        Key::Command(',') => s.toggle("Settings"),
        Key::Command('f') if ev.mods.shift => {
            s.panel = "";
            if !s.editing {
                s.active.toggle_filter()
            }
        }
        Key::Command('f') => {
            s.panel = "";
            let id = if s.editing { "source-find" } else { "query" };
            tx.focus(id, true);
            tx.select_all_text(id)
        }
        Key::Function(11) => tx.toggle_full_screen(),
        Key::Function(3) => s.move_hit(ev.mods.shift, tx),
        Key::Escape => {
            if !s.panel.is_empty() {
                s.panel = ""
            } else if s.active.panel.menu.is_some() {
                s.active.panel.menu = None
            } else if !s.query.is_empty() {
                s.field.replace_text("");
                s.search()
            } else if s.edit_range.is_some() {
                s.cancel_record()
            } else if s.editing {
                s.preview()
            } else {
                tx.set_full_screen(false)
            }
        }
        _ => return false,
    }
    true
}
fn init() -> State {
    let mut s = State::new();
    if !rune::is_headless() {
        s.persistent = true;
        s.prefs = storage::Preferences::read();
        if s.prefs.auto_update {
            s.updates.check(false)
        }
        s.more = more_apps::MoreApps::read();
        s.refresh_more_apps();
        for p in std::env::args_os()
            .skip(1)
            .map(PathBuf::from)
            .filter(|p| p.is_file())
        {
            s.load(&p)
        }
    }
    if let Some(p) = std::env::var_os("JSONINJA_FILE") {
        s.load(Path::new(&p))
    }
    s
}
fn sample_filter(s: &mut State) {
    s.fill(
        r#"[{"id":1,"region":"sector-12","active":false,"at":{"city":"Kanata"}},{"id":2,"region":"sector-07","active":true},{"id":3,"region":"sector-12","active":true}]"#.into(),
        Codec::default(),
    );
    s.active.filter_by(3)
}
pub fn launch() {
    #[cfg(windows)]
    if std::env::args_os()
        .skip(1)
        .eq([std::ffi::OsStr::new("--unregister-rune")])
    {
        std::process::exit(i32::from(register(false).is_err()));
    }
    rune::set_app_id(ID);
    let _ = rune::set_app_icon(include_bytes!("../../src-tauri/icons/128x128@2x.png").to_vec());
    if !rune::is_headless() && !rune::single_instance(ID) {
        return;
    }
    // Setup moves a locked previous version here.
    #[cfg(windows)]
    if !rune::is_headless()
        && let Ok(exe) = std::env::current_exe()
        && exe.file_name().is_some_and(|n| n == "jsoninja-rune.exe")
    {
        let _ = std::fs::remove_file(exe.with_extension("old"));
    }
    let mut spec = AppSpec::new("JSONinja", (1180., 790.), init, view);
    spec.min_size = Some((900., 540.));
    spec.scenes = &[
        ("editor", |s| s.edit()),
        ("record", |s| {
            s.select(6);
        }),
        ("github", |s| s.prefs.theme = 2),
        ("monokai", |s| s.prefs.theme = 3),
        ("invalid", |s| {
            s.fill(
                "{\n  \"region\": \"Ontario\",\n  \"id\": ,\n  \"active\": true\n}".into(),
                Codec::default(),
            )
        }),
        ("settings", |s| s.toggle("Settings")),
        ("more-apps", |s| s.toggle(workspace::MORE_APPS)),
        ("search", |s| {
            s.field.replace_text("name");
            s.search()
        }),
        #[cfg(not(target_os = "macos"))]
        ("menu", |s| {
            s.menubar.set_open_menu(Some("app-bar-menu-File"))
        }),
        ("table", |s| {
            sample_filter(s);
            s.active.show_table(true);
            s.active.select(3)
        }),
        ("filter", sample_filter),
        ("filter-csv", |s| {
            sample_filter(s);
            s.active.choose_columns()
        }),
        ("filter-compare", |s| {
            sample_filter(s);
            s.active.select(3);
            s.active.toggle_menu(filtering::Menu::Op(0))
        }),
        ("light", |s| s.prefs.theme = 1),
        ("tabs", |s| {
            s.id = 99;
            s.new_tab();
            s.fill("{\"name\":\"JSONinja\"}".into(), Codec::default());
            s.dirty = true;
            s.activate(99)
        }),
    ];
    spec.poll = Some(State::poll);
    spec.on_key = Some(keys);
    let app = App::new(spec)
        .on_open_files(|s, paths, _| {
            for path in paths {
                s.load(path)
            }
        })
        .on_open_args(|s, args, _| {
            let cwd = args.cwd.unwrap_or_default();
            for path in args.args {
                let path = cwd.join(path);
                if path.is_file() {
                    s.load(&path)
                }
            }
        })
        .on_close_request(|s, _| {
            if s.allow_exit() {
                s.release_files();
                CloseResponse::Close
            } else {
                CloseResponse::Defer
            }
        })
        .on_quit_request(|s, _| {
            if s.allow_exit() {
                s.release_files();
                QuitResponse::Quit
            } else {
                QuitResponse::Defer
            }
        });
    #[cfg(target_os = "macos")]
    let app = menu_items(None)
        .into_iter()
        .fold(app, |a, i| a.menu_item(i));
    app.run()
}
pub fn menu_items(state: Option<&State>) -> Vec<MenuItem<State>> {
    let mut items = Vec::new();
    macro_rules! entry {
        ($menu:literal,$label:literal,$key:literal,$shortcut:literal) => {
            items.push(
                MenuItem::new($label, |s: &mut State, tx: &mut Tx| {
                    keys(
                        s,
                        &KeyEvent {
                            key: Key::Command($key),
                            mods: Default::default(),
                        },
                        tx,
                    );
                })
                .menu($menu)
                .menu_access_key($menu.chars().next().unwrap().to_ascii_lowercase())
                .access_key($key)
                .key_equivalent($shortcut.parse().unwrap()),
            );
        };
    }

    entry!("File", "New tab", 't', "mod+t");
    entry!("File", "Open…", 'o', "mod+o");
    entry!("File", "Save", 's', "mod+s");
    items.push(
        MenuItem::new("Save as…", |s: &mut State, _| {
            s.save(true, false);
        })
        .menu("File")
        .key_equivalent("mod+shift+s".parse().unwrap()),
    );
    if let Some(s) = state {
        let recent = s
            .prefs
            .recent
            .iter()
            .enumerate()
            .map(|(i, path)| {
                let path = path.clone();
                let name = path
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .to_string();
                MenuItem::with_action(name, move |s: &mut State, _| s.load(&path))
                    .id(format!("recent-{i}"))
            })
            .chain(std::iter::once(MenuItem::new(
                "Manage recent files…",
                |s: &mut State, _| s.toggle("Recent"),
            )));
        items.push(MenuItem::submenu("Recent files", recent).menu("File"));
    } else {
        items.push(
            MenuItem::new("Recent files…", |s: &mut State, _| s.toggle("Recent")).menu("File"),
        );
    }
    items.push(MenuItem::separator().menu("File"));
    entry!("File", "Close tab", 'w', "mod+w");
    entry!("File", "Settings", ',', "mod+,");
    #[cfg(windows)]
    items.push(
        MenuItem::submenu(
            "System integration",
            [
                MenuItem::new("Register in Default apps…", |s: &mut State, _| {
                    integration(s, true)
                }),
                MenuItem::new("Remove integration…", |s: &mut State, _| {
                    integration(s, false)
                }),
            ],
        )
        .menu("File"),
    );
    items.push(MenuItem::separator().menu("File"));
    entry!("File", "Quit", 'q', "mod+q");
    entry!("Edit", "Find", 'f', "mod+f");
    entry!("View", "Expand all", 'e', "mod+e");
    macro_rules! editor_item {
        ($name:literal,$k:literal) => {
            items.push(
                MenuItem::new($name, |_: &mut State, tx: &mut Tx| {
                    tx.send_key(KeyEvent {
                        key: Key::Command($k),
                        mods: rune::Mods {
                            cmd: true,
                            ..Default::default()
                        },
                    })
                })
                .menu("Edit"),
            );
        };
    }
    editor_item!("Undo", 'z');
    editor_item!("Redo", 'y');
    editor_item!("Cut", 'x');
    editor_item!("Copy", 'c');
    editor_item!("Paste", 'v');
    editor_item!("Select all", 'a');
    items.push(MenuItem::new("Paste JSON", |s: &mut State, _| s.paste()).menu("Edit"));
    items.push(
        MenuItem::new("Filter records", |s: &mut State, _| {
            s.panel = "";
            if !s.editing {
                s.active.toggle_filter()
            }
        })
        .menu("Edit")
        .key_equivalent("mod+shift+f".parse().unwrap()),
    );
    items.push(
        MenuItem::new("Collapse all", |s: &mut State, _| s.fold_all(true))
            .menu("View")
            .key_equivalent("mod+shift+e".parse().unwrap()),
    );
    items
        .push(MenuItem::new("Full screen", |_: &mut State, t| t.toggle_full_screen()).menu("View"));
    items.push(
        MenuItem::new("Check for updates", |s: &mut State, _| {
            s.panel = "Settings";
            s.updates.check(true)
        })
        .menu("Help")
        .menu_access_key('h'),
    );
    let automatic = MenuItem::new("Check automatically", |s: &mut State, _| {
        s.prefs.auto_update = !s.prefs.auto_update;
        s.persist()
    })
    .id("auto-update")
    .menu("Help");
    items.push(if let Some(s) = state {
        automatic.checked(s.prefs.auto_update)
    } else {
        automatic
    });
    let more = MenuItem::new("Show more DAB Worx apps", |s: &mut State, _| {
        s.toggle_more_apps()
    })
    .id("more-apps")
    .menu("Help");
    items.push(if let Some(s) = state {
        more.checked(s.prefs.more_apps)
    } else {
        more
    });
    items.push(MenuItem::separator().menu("Help"));
    items.push(
        MenuItem::new("About JSONinja", |s: &mut State, _| s.panel = "About")
            .id("about")
            .menu("Help")
            .menu_access_key('h'),
    );
    items
}
#[cfg(windows)]
pub fn integration(s: &mut State, add: bool) {
    let message = if add {
        "Register this Rune build in Windows Default apps and the Open with menu?"
    } else {
        "Remove this Rune build’s Windows file registration?"
    };
    if workspace::confirm(message) {
        match register(add) {
            Ok(()) => s.notice = if add { "Registered" } else { "Removed" }.into(),
            Err(e) => s.error = Some(e.to_string()),
        }
    }
}
#[cfg(windows)]
fn register(add: bool) -> std::io::Result<()> {
    use winreg::{RegKey, enums::HKEY_CURRENT_USER};
    let root = RegKey::predef(HKEY_CURRENT_USER);
    register_in(&root, &std::env::current_exe()?, add)?;
    if add {
        open::that("ms-settings:defaultapps")?;
    }
    Ok(())
}
#[cfg(windows)]
fn register_in(root: &winreg::RegKey, exe: &Path, add: bool) -> std::io::Result<()> {
    let command = format!("\"{}\" \"%1\"", exe.display());
    let cap = r"Software\JSONinjaRune\Capabilities";
    let (apps, _) = root.create_subkey(r"Software\RegisteredApplications")?;
    let name = "JSONinja Rune";
    let set = |k: &str, v: &str, text: &str| root.create_subkey(k)?.0.set_value(v, &text);
    for ext in ["json", "jsonc", "json5", "jsonl", "ndjson"] {
        let prog = format!("JSONinjaRune.{ext}");
        let kind = format!(r"Software\Classes\{prog}");
        let menu = format!(
            r"Software\Classes\SystemFileAssociations\.{ext}\shell\Open with JSONinja Rune"
        );
        if add {
            set(&kind, "", "JSON document")?;
            set(&format!(r"{kind}\shell\open\command"), "", &command)?;
            set(&format!(r"{menu}\command"), "", &command)?;
            set(&menu, "Icon", &format!("\"{}\",0", exe.display()))?;
            set(
                &format!(r"{cap}\FileAssociations"),
                &format!(".{ext}"),
                &prog,
            )?;
        } else {
            for (key, suffix) in [(&kind, r"\shell\open\command"), (&menu, r"\command")] {
                if let Ok(k) = root.open_subkey(format!("{key}{suffix}"))
                    && k.get_value::<String, _>("")
                        .unwrap_or_default()
                        .eq_ignore_ascii_case(&command)
                {
                    root.delete_subkey_all(key)?;
                }
            }
        }
    }
    if add {
        set(cap, "ApplicationName", name)?;
        set(
            cap,
            "ApplicationDescription",
            "JSONinja document viewer and editor",
        )?;
        set(cap, "Executable", &exe.to_string_lossy())?;
        apps.set_value(name, &cap)?;
    } else if let Ok(k) = root.open_subkey(cap)
        && k.get_value::<String, _>("Executable")
            .unwrap_or_default()
            .eq_ignore_ascii_case(&exe.to_string_lossy())
    {
        if apps
            .get_value::<String, _>(name)
            .is_ok_and(|v| v.eq_ignore_ascii_case(cap))
        {
            apps.delete_value(name)?;
        }
        root.delete_subkey_all(cap)?;
    }
    Ok(())
}

#[cfg(all(test, windows))]
#[test]
fn isolated_registration() -> std::io::Result<()> {
    use winreg::{
        RegKey,
        enums::{HKEY_CURRENT_USER, REG_CREATED_NEW_KEY},
    };
    struct Scratch(RegKey, String);
    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = self.0.delete_subkey_all(&self.1);
        }
    }
    let parent = RegKey::predef(HKEY_CURRENT_USER);
    let name = format!(r"Software\JSONinjaRuneTest-{}", std::process::id());
    let (root, disposition) = parent.create_subkey(&name)?;
    assert_eq!(disposition, REG_CREATED_NEW_KEY);
    let _cleanup = Scratch(parent, name);
    let exe = Path::new(r"C:\Test Folder\jsoninja-rune.exe");
    register_in(&root, exe, true)?;
    let get = |k: &str, v: &str| root.open_subkey(k)?.get_value::<String, _>(v);
    let apps = r"Software\RegisteredApplications";
    for ext in ["json", "jsonc", "json5", "jsonl", "ndjson"] {
        let prog = format!("JSONinjaRune.{ext}");
        assert_eq!(
            get(
                r"Software\JSONinjaRune\Capabilities\FileAssociations",
                &format!(".{ext}")
            )?,
            prog
        );
        for k in [
            format!(r"Software\Classes\{prog}\shell\open\command"),
            format!(
                r"Software\Classes\SystemFileAssociations\.{ext}\shell\Open with JSONinja Rune\command"
            ),
        ] {
            assert_eq!(get(&k, "")?, r#""C:\Test Folder\jsoninja-rune.exe" "%1""#);
        }
    }
    register_in(&root, Path::new("another.exe"), false)?;
    assert_eq!(
        get(apps, "JSONinja Rune")?,
        r"Software\JSONinjaRune\Capabilities"
    );
    register_in(&root, exe, false)?;
    assert!(get(apps, "JSONinja Rune").is_err());
    assert!(
        root.open_subkey(r"Software\Classes\JSONinjaRune.json")
            .is_err()
    );
    assert!(
        root.open_subkey(
            r"Software\Classes\SystemFileAssociations\.jsonl\shell\Open with JSONinja Rune"
        )
        .is_err()
    );
    Ok(())
}
