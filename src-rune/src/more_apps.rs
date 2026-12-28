//! Lists our other apps behind a link in the status bar. The list is refreshed from GitHub at most once a day, and only
//! while automatic update checks are on, so that switch still stops every
//! connection.
use crate::apps_feed::{AppList, FEED, MoreApp, Saved, now, tagged};
use base64::{Engine, engine::general_purpose::STANDARD};
use std::{
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver},
    },
    time::Duration,
};

/// Leaves JSONinja out of its own list, and tags the links
const OWN_ID: &str = "jsoninja";

pub struct Entry {
    pub app: MoreApp,
    pub icon: Option<rune::Pixels>,
}
pub struct MoreApps {
    pub title: String,
    pub entries: Vec<Entry>,
    saved: Saved,
    task: Option<Receiver<Result<AppList, String>>>,
    stop: Arc<AtomicBool>,
}
impl Default for MoreApps {
    fn default() -> Self {
        Self::showing(Saved::default())
    }
}
fn pixels(app: &MoreApp) -> Option<rune::Pixels> {
    let bytes = STANDARD.decode(&app.icon).ok()?;
    let mut decoder = png::Decoder::new(std::io::Cursor::new(bytes));
    decoder.set_transformations(png::Transformations::normalize_to_color8());
    let mut reader = decoder.read_info().ok()?;
    let mut data = vec![0; reader.output_buffer_size()?];
    let info = reader.next_frame(&mut data).ok()?;
    data.truncate(info.buffer_size());
    let rgba = match info.color_type {
        png::ColorType::Rgba => data,
        png::ColorType::Rgb => data
            .as_chunks::<3>()
            .0
            .iter()
            .flat_map(|c| [c[0], c[1], c[2], 255])
            .collect(),
        png::ColorType::GrayscaleAlpha => data
            .as_chunks::<2>()
            .0
            .iter()
            .flat_map(|c| [c[0], c[0], c[0], c[1]])
            .collect(),
        png::ColorType::Grayscale => data.iter().flat_map(|&c| [c, c, c, 255]).collect(),
        png::ColorType::Indexed => return None,
    };
    Some(rune::Pixels::from_rgba(info.width, info.height, rgba))
}
fn file() -> Option<PathBuf> {
    Some(
        dirs::cache_dir()?
            .join("jsoninja-rune")
            .join("more-apps.json"),
    )
}
/// Debug builds can read the list from a test server instead
fn feed() -> String {
    #[cfg(debug_assertions)]
    if let Ok(url) = std::env::var("DABWORX_APPS_URL") {
        return url;
    }
    FEED.into()
}
fn download(stop: &AtomicBool) -> Result<AppList, String> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(20)))
        .max_redirects(0)
        .https_only(!cfg!(debug_assertions))
        .user_agent("JSONinja")
        .build()
        .into();
    let feed = feed();
    AppList::load(|name, limit| {
        if stop.load(Ordering::Relaxed) {
            return Err("turned off".into());
        }
        let mut response = agent
            .get(format!("{feed}{name}"))
            .call()
            .map_err(|e| e.to_string())?;
        if response.status() != 200 {
            return Err(format!("{name}: {}", response.status()));
        }
        response
            .body_mut()
            .with_config()
            .limit(limit)
            .read_to_vec()
            .map_err(|e| e.to_string())
    })
}
impl MoreApps {
    fn showing(saved: Saved) -> Self {
        let list = saved.shown(OWN_ID);
        Self {
            title: list.title,
            entries: list
                .apps
                .into_iter()
                .map(|app| Entry {
                    icon: pixels(&app),
                    app,
                })
                .collect(),
            saved,
            task: None,
            stop: Default::default(),
        }
    }
    pub fn read() -> Self {
        Self::showing(
            file()
                .and_then(|f| std::fs::read(f).ok())
                .and_then(|s| serde_json::from_slice(&s).ok())
                .unwrap_or_default(),
        )
    }
    /// A failed save only means the next launch asks GitHub again.
    fn store(&self) {
        if let Some(path) = file()
            && std::fs::create_dir_all(path.parent().unwrap()).is_ok()
        {
            let _ = crate::storage::atomic(&path, |f| Ok(serde_json::to_writer(f, &self.saved)?));
        }
    }
    pub fn busy(&self) -> bool {
        self.task.is_some()
    }
    /// Fetches a newer list in the background if one is due.
    pub fn refresh(&mut self) {
        if self.busy() || !self.saved.due(now()) {
            return;
        }
        self.saved.checked = now();
        self.store();
        let (tx, rx) = mpsc::channel();
        self.task = Some(rx);
        self.stop = Default::default();
        let stop = self.stop.clone();
        std::thread::spawn(move || {
            let _ = tx.send(download(&stop));
        });
    }
    /// Makes no further requests, and drops whatever has arrived
    pub fn cancel(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        self.task = None
    }
    /// Failures stay quiet: the last good list, or the built-in one, stays.
    pub fn poll(&mut self) -> bool {
        let Some(rx) = &self.task else { return false };
        match rx.try_recv() {
            Err(mpsc::TryRecvError::Empty) => return false,
            Ok(Ok(list)) => {
                let saved = Saved {
                    list: Some(list),
                    ..self.saved
                };
                *self = Self::showing(saved);
                self.store();
                return true;
            }
            Ok(Err(e)) => eprintln!("App list check failed: {e}"),
            Err(_) => {}
        }
        self.task = None;
        false
    }
}
pub fn open(app: &MoreApp) -> Result<(), String> {
    open::that(tagged(app, OWN_ID)).map_err(|e| format!("Couldn't open {}: {e}", app.name))
}
#[test]
fn built_in_icons_decode() {
    let more = MoreApps::default();
    assert_eq!(more.entries.len(), 3);
    assert!(more.entries.iter().all(|e| e.icon.is_some()));
}

#[test]
fn opens_from_the_status_bar_and_can_be_turned_off() {
    use crate::{ui::view, workspace::State};
    let start = |change: fn(&mut State)| {
        let mut s = State::new();
        change(&mut s);
        let env = rune::Env {
            system_dark: true,
            scale: 1.,
        };
        let mut rt = rune::Runtime::new(s, view, (1180., 790.), env);
        rt.frame(0.);
        rt
    };
    let mut rt = start(|_| {});
    assert!(rt.find("app-commitworx").is_none());
    let (x, y) = rt.find("more-apps").unwrap();
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    rt.frame(0.02);
    assert!(rt.find("app-commitworx").is_some());

    let rt = start(|s| s.load(std::path::Path::new("../package.json")));
    assert!(rt.find("more-apps").is_some());

    let rt = start(State::toggle_more_apps);
    assert!(rt.find("more-apps").is_none());
}

#[test]
fn turning_it_off_stops_a_download() {
    let mut more = MoreApps::default();
    let (tx, rx) = mpsc::channel();
    more.task = Some(rx);
    let stop = more.stop.clone();
    more.cancel();
    assert!(!more.busy());
    assert!(tx.send(Ok(AppList::built_in())).is_err());
    assert_eq!(download(&stop).unwrap_err(), "turned off");
}
