//! The "More from DAB Worx" list. It comes from a public GitHub repository, so
//! it can change without a new build. Everything in it is checked here: it can
//! only supply plain text, small PNG icons and https links.
use base64::{engine::general_purpose::STANDARD, Engine};
use serde::{Deserialize, Serialize};

pub const FEED: &str = "https://raw.githubusercontent.com/KrunchMuffin/dabworx-apps/main/";
const LIST_LIMIT: u64 = 64 << 10;
const ICON_LIMIT: u64 = 256 << 10;
const MAX_APPS: usize = 6;
pub const DAY: u64 = 24 * 60 * 60;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MoreApp {
    pub id: String,
    pub name: String,
    pub description: String,
    pub url: String,
    /// A file name in the feed, then the PNG itself in base64 once loaded
    pub icon: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AppList {
    version: u32,
    pub title: String,
    pub apps: Vec<MoreApp>,
}

fn plain(text: &str, max: usize) -> bool {
    !text.trim().is_empty() && text.chars().count() <= max && !text.chars().any(char::is_control)
}

fn slug(text: &str) -> bool {
    !text.is_empty()
        && text.len() <= 40
        && text
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

/// Only characters an ordinary web address needs, so nothing is left for a
/// shell or a browser to read differently, after a complete host name
fn link(url: &str) -> bool {
    let Some(rest) = url.strip_prefix("https://") else {
        return false;
    };
    let host = rest.split(['/', '?']).next().unwrap_or_default();
    url.len() <= 200
        && host.contains('.')
        && host.split('.').all(|part| {
            !part.is_empty()
                && !part.starts_with('-')
                && !part.ends_with('-')
                && part.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
        })
        && rest
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-._~/?=&%".contains(&b))
}

/// A complete PNG of up to 512 pixels a side: every part is there, through to
/// the end marker
fn png(bytes: &[u8]) -> bool {
    let number = |at: usize| {
        bytes
            .get(at..at + 4)
            .map_or(0, |b| u32::from_be_bytes(b.try_into().unwrap()))
    };
    if !bytes.starts_with(b"\x89PNG\r\n\x1a\n")
        || bytes.get(12..16) != Some(b"IHDR")
        || !(1..=512).contains(&number(16))
        || !(1..=512).contains(&number(20))
    {
        return false;
    }
    let (mut at, mut pixels) = (8, false);
    while let Some(kind) = bytes.get(at + 4..at + 8) {
        // Length, name and checksum surround each part's data
        let next = at + 12 + number(at) as usize;
        if kind == b"IEND" {
            return pixels && next == bytes.len();
        }
        pixels |= kind == b"IDAT";
        at = next;
    }
    false
}

impl AppList {
    fn parse(json: &[u8]) -> Result<Self, String> {
        let list: Self = serde_json::from_slice(json).map_err(|e| e.to_string())?;
        if list.version != 1 || !plain(&list.title, 40) || list.apps.len() > MAX_APPS {
            return Err("Unsupported app list".into());
        }
        for (i, app) in list.apps.iter().enumerate() {
            if !slug(&app.id)
                || list.apps[..i].iter().any(|other| other.id == app.id)
                || !plain(&app.name, 40)
                || !plain(&app.description, 120)
                || !link(&app.url)
                || !app.icon.strip_suffix(".png").is_some_and(slug)
            {
                return Err(format!("Invalid entry in the app list: {}", app.id));
            }
        }
        Ok(list)
    }

    /// Loads the list and its icons through `get`, which takes a file name and
    /// a size limit. All of it has to be good, or none of it is used.
    pub fn load(get: impl Fn(&str, u64) -> Result<Vec<u8>, String>) -> Result<Self, String> {
        let mut list = Self::parse(&get("apps.json", LIST_LIMIT)?)?;
        for app in &mut list.apps {
            let bytes = get(&format!("icons/{}", app.icon), ICON_LIMIT)?;
            if bytes.len() as u64 > ICON_LIMIT || !png(&bytes) {
                return Err(format!("Invalid icon for {}", app.id));
            }
            app.icon = STANDARD.encode(bytes);
        }
        Ok(list)
    }

    /// The copy shown until a newer list has been downloaded
    pub fn built_in() -> Self {
        Self::load(|name, _| {
            Ok(match name {
                "apps.json" => include_bytes!("../more-apps/apps.json").to_vec(),
                "icons/bucketworx.png" => include_bytes!("../more-apps/bucketworx.png").to_vec(),
                "icons/captureworx.png" => include_bytes!("../more-apps/captureworx.png").to_vec(),
                "icons/commitworx.png" => include_bytes!("../more-apps/commitworx.png").to_vec(),
                _ => return Err(format!("Missing {name}")),
            })
        })
        .expect("the built-in app list is valid")
    }
}

/// What is kept on disk between runs
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Saved {
    /// When GitHub was last asked, in seconds since 1970, whether or not it answered
    pub checked: u64,
    pub list: Option<AppList>,
}

impl Saved {
    pub fn due(&self, now: u64) -> bool {
        // A clock that was once set ahead must not stop checks for good
        now < self.checked || now - self.checked >= DAY
    }

    /// The apps to show in the app called `own`
    pub fn shown(&self, own: &str) -> AppList {
        let mut list = self.list.clone().unwrap_or_else(AppList::built_in);
        list.apps.retain(|app| app.id != own && link(&app.url));
        list
    }
}

/// The app's address, tagged with the app the click came from
pub fn tagged(app: &MoreApp, own: &str) -> String {
    let join = if app.url.contains('?') { '&' } else { '?' };
    format!(
        "{}{join}utm_source={own}&utm_medium=app&utm_campaign=more-apps",
        app.url
    )
}

pub fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |t| t.as_secs())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn with(field: &str, value: &str) -> Result<AppList, String> {
        let mut json: serde_json::Value =
            serde_json::from_slice(include_bytes!("../more-apps/apps.json")).unwrap();
        json["apps"][0][field] = value.into();
        AppList::parse(json.to_string().as_bytes())
    }

    #[test]
    fn built_in_list_is_valid_and_leaves_out_its_own_app() {
        let saved = Saved::default();
        let names: Vec<_> = saved.shown("x").apps.into_iter().map(|a| a.name).collect();
        assert_eq!(names, ["BucketWorx", "CaptureWorx", "CommitWorx"]);
        assert_eq!(saved.shown("commitworx").apps.len(), 2);
    }

    #[test]
    fn unsafe_entries_are_refused() {
        assert!(with("url", "https://example.com/a?b=c").is_ok());
        for url in [
            "http://example.com",
            "file:///C:/Windows",
            "https://",
            "https://good.com@bad.com/",
            "https://example%.com/",
            "https://example.com%/",
            "https://example..com/",
            "https://localhost/",
            "https://example.com/\" & calc",
            "https://example.com/a b",
            "ms-settings:about",
        ] {
            assert!(with("url", url).is_err(), "{url}");
        }
        for icon in [
            "../secret.png",
            "a/b.png",
            "x.svg",
            ".png",
            "https://a.com/x.png",
        ] {
            assert!(with("icon", icon).is_err(), "{icon}");
        }
        assert!(with("id", "commitworx").is_err(), "shared id");
        assert!(with("name", "").is_err());
        assert!(with("name", "two\nlines").is_err());
        assert!(with("description", &"x".repeat(121)).is_err());
        assert!(AppList::parse(br#"{"version":2,"title":"New","apps":[]}"#).is_err());
        assert!(AppList::parse(br#"{"version":1,"title":"None","apps":[]}"#).is_ok());
    }

    #[test]
    fn a_bad_icon_or_failed_download_rejects_the_whole_list() {
        let json = include_bytes!("../more-apps/apps.json");
        let serve = |icon: Result<Vec<u8>, String>| {
            AppList::load(|name, _| {
                if name == "apps.json" {
                    Ok(json.to_vec())
                } else {
                    icon.clone()
                }
            })
        };
        let good = include_bytes!("../more-apps/bucketworx.png").to_vec();
        assert!(serve(Ok(good.clone())).is_ok());
        assert!(serve(Ok(b"<svg/>".to_vec())).is_err());
        for end in [12, 24, 40, good.len() / 2, good.len() - 1] {
            assert!(serve(Ok(good[..end].to_vec())).is_err(), "cut at {end}");
        }
        assert!(serve(Err("404".into())).is_err());
        let mut huge = good;
        huge[16..20].copy_from_slice(&60_000u32.to_be_bytes());
        assert!(serve(Ok(huge)).is_err());
    }

    #[test]
    fn checks_once_a_day() {
        let saved = Saved {
            checked: 1_000_000,
            list: None,
        };
        assert!(!saved.due(1_000_000 + DAY - 1));
        assert!(saved.due(1_000_000 + DAY));
        assert!(saved.due(5));
    }

    #[test]
    fn links_say_which_app_they_came_from() {
        let mut app = AppList::built_in().apps.remove(0);
        assert_eq!(
            tagged(&app, "jsoninja"),
            "https://bucketworx.com/?utm_source=jsoninja&utm_medium=app&utm_campaign=more-apps"
        );
        app.url = "https://example.com/?a=1".into();
        assert!(tagged(&app, "jsoninja").contains("?a=1&utm_source="));
    }
}
