//! Shows our other apps on the start screen and behind a link in the status
//! bar. The list is refreshed from GitHub at most once a day, and only while
//! automatic update checks are on, so that switch still stops every connection.

use std::fs;
use std::io::Read;
use std::sync::Mutex;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_opener::OpenerExt;

use crate::apps_feed::{now, tagged, AppList, Saved, FEED};
use crate::{files, show_error, updates};

/// Leaves JSONinja out of its own list, and tags the links
const OWN_ID: &str = "jsoninja";

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
struct Stored {
    show: bool,
    #[serde(flatten)]
    saved: Saved,
}

impl Default for Stored {
    fn default() -> Self {
        Self {
            show: true,
            saved: Saved::default(),
        }
    }
}

/// Held while the file is read and rewritten, so turning the list off during a
/// download isn't undone when the download finishes
#[derive(Default)]
pub struct Lock(Mutex<()>);

fn read(app: &AppHandle) -> Stored {
    files::data_dir(app)
        .ok()
        .and_then(|dir| fs::read_to_string(dir.join("more-apps.json")).ok())
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default()
}

fn change(app: &AppHandle, edit: impl FnOnce(&mut Stored)) {
    let lock = app.state::<Lock>();
    let _held = lock.0.lock().unwrap();
    let mut stored = read(app);
    edit(&mut stored);
    let written = files::data_dir(app).and_then(|dir| {
        let text = serde_json::to_string(&stored).map_err(|e| e.to_string())?;
        files::write_atomic(&dir.join("more-apps.json"), &text)
    });
    if let Err(e) = written {
        eprintln!("Failed to save the app list: {e}");
    }
}

pub fn is_shown(app: &AppHandle) -> bool {
    read(app).show
}

/// The list for the page, or None when it's turned off or empty
pub fn list(app: &AppHandle) -> Option<AppList> {
    let stored = read(app);
    let list = stored.saved.shown(OWN_ID);
    (stored.show && !list.apps.is_empty()).then_some(list)
}

pub fn toggle(app: &AppHandle) {
    change(app, |stored| stored.show = !stored.show);
    let _ = app.emit("more-apps", list(app));
    refresh(app);
}

/// The page names an app; the address always comes from our own checked list
pub fn open(app: &AppHandle, id: &str) {
    let Some(entry) = list(app).and_then(|l| l.apps.into_iter().find(|a| a.id == id)) else {
        return;
    };
    if let Err(e) = app.opener().open_url(tagged(&entry, OWN_ID), None::<&str>) {
        show_error(app, format!("Couldn't open {}: {e}", entry.name));
    }
}

/// Debug builds can read the list from a test server instead
fn feed() -> String {
    #[cfg(debug_assertions)]
    if let Ok(url) = std::env::var("DABWORX_APPS_URL") {
        return url;
    }
    FEED.into()
}

fn wanted(app: &AppHandle) -> bool {
    is_shown(app) && updates::load_settings(app).auto_check
}

fn download(app: &AppHandle) -> Result<AppList, String> {
    // The updater does the same before its own first request
    #[allow(deprecated)]
    let provider = rustls::crypto::ring::default_provider();
    let _ = provider.install_default();
    let client = reqwest::blocking::Client::builder()
        .user_agent("JSONinja")
        .timeout(Duration::from_secs(20))
        .redirect(reqwest::redirect::Policy::none())
        .https_only(!cfg!(debug_assertions))
        .build()
        .map_err(|e| e.to_string())?;
    let feed = feed();
    AppList::load(|name, limit| {
        // Either switch may have been turned off since the last request
        if !wanted(app) {
            return Err("turned off".into());
        }
        let response = client
            .get(format!("{feed}{name}"))
            .send()
            .map_err(|e| e.to_string())?;
        if response.status() != reqwest::StatusCode::OK {
            return Err(format!("{name}: {}", response.status()));
        }
        let mut bytes = Vec::new();
        response
            .take(limit + 1)
            .read_to_end(&mut bytes)
            .map_err(|e| e.to_string())?;
        if bytes.len() as u64 > limit {
            return Err(format!("{name} is too large"));
        }
        Ok(bytes)
    })
}

/// Fetches a newer list in the background if one is due. Failures stay quiet:
/// the last good list, or the built-in one, stays in place.
pub fn refresh(app: &AppHandle) {
    if !wanted(app) || !read(app).saved.due(now()) {
        return;
    }
    change(app, |stored| stored.saved.checked = now());
    let app = app.clone();
    std::thread::spawn(move || match download(&app) {
        Ok(_) if !wanted(&app) => {}
        Ok(new) => {
            change(&app, |stored| stored.saved.list = Some(new));
            let _ = app.emit("more-apps", list(&app));
        }
        Err(e) => eprintln!("App list check failed: {e}"),
    });
}
