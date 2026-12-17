//! Only Rune channel artifacts may be offered to this experimental build.
use base64::{Engine, engine::general_purpose::STANDARD};
use minisign_verify::{PublicKey, Signature};
use serde::Deserialize;
use std::{
    path::PathBuf,
    sync::mpsc::{self, Receiver},
    time::Duration,
};
pub const RELEASES: &str = "https://github.com/KrunchMuffin/JSONinja/releases";
const FEED: &str =
    "https://github.com/KrunchMuffin/JSONinja/releases/latest/download/rune-latest.json";
#[derive(Deserialize, Clone)]
pub struct Asset {
    pub url: String,
    pub signature: String,
}
#[derive(Deserialize)]
struct Feed {
    version: String,
    platforms: std::collections::HashMap<String, Asset>,
}
enum ResultKind {
    Found(String, Asset),
    Ready(PathBuf),
    Current,
}
type Job = Result<ResultKind, String>;
#[derive(Default)]
pub struct Updates {
    pub message: String,
    pub version: String,
    asset: Option<Asset>,
    pub ready: Option<PathBuf>,
    task: Option<Receiver<Job>>,
    manual: bool,
}
fn get(url: &str, max: u64) -> Result<Vec<u8>, String> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(90)))
        .build()
        .into();
    agent
        .get(url)
        .call()
        .map_err(|e| e.to_string())?
        .body_mut()
        .with_config()
        .limit(max)
        .read_to_vec()
        .map_err(|e| e.to_string())
}
fn check() -> Job {
    let mut feed: Feed = serde_json::from_slice(&get(FEED, 1 << 20)?).map_err(|e| e.to_string())?;
    let version =
        semver::Version::parse(feed.version.trim_start_matches('v')).map_err(|e| e.to_string())?;
    if version <= semver::Version::parse(env!("CARGO_PKG_VERSION")).unwrap() {
        return Ok(ResultKind::Current);
    }
    let platform = format!("{}-{}", std::env::consts::OS, std::env::consts::ARCH);
    let asset = feed
        .platforms
        .remove(&platform)
        .ok_or("No Rune update for this platform")?;
    if !asset
        .url
        .starts_with("https://github.com/KrunchMuffin/JSONinja/releases/download/")
        || !asset
            .url
            .rsplit('/')
            .next()
            .unwrap_or("")
            .starts_with("JSONinja-Rune-")
    {
        return Err("Unexpected update location".into());
    }
    Ok(ResultKind::Found(version.to_string(), asset))
}
fn verify(data: &[u8], signature: &str) -> Result<(), String> {
    let cfg: serde_json::Value =
        serde_json::from_str(include_str!("../../src-tauri/tauri.conf.json"))
            .map_err(|e| e.to_string())?;
    let decode = |s: &str| {
        String::from_utf8(STANDARD.decode(s.trim()).map_err(|e| e.to_string())?)
            .map_err(|e| e.to_string())
    };
    let key = PublicKey::decode(&decode(
        cfg["plugins"]["updater"]["pubkey"]
            .as_str()
            .ok_or("Missing update key")?,
    )?)
    .map_err(|e| e.to_string())?;
    let sig = Signature::decode(&decode(signature)?).map_err(|e| e.to_string())?;
    key.verify(data, &sig, false).map_err(|e| e.to_string())
}
fn download(asset: Asset) -> Job {
    let bytes = get(&asset.url, 512 << 20)?;
    verify(&bytes, &asset.signature)?;
    let dir = dirs::cache_dir()
        .ok_or("Missing cache directory")?
        .join("jsoninja-rune");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let file = dir.join(if cfg!(windows) {
        "setup.exe"
    } else if cfg!(target_os = "macos") {
        "JSONinja-Rune.dmg"
    } else {
        "JSONinja-Rune.AppImage"
    });
    crate::storage::atomic(&file, |f| std::io::Write::write_all(f, &bytes))
        .map_err(|e| e.to_string())?;
    Ok(ResultKind::Ready(file))
}
impl Updates {
    pub fn busy(&self) -> bool {
        self.task.is_some()
    }
    fn run(&mut self, job: impl FnOnce() -> Job + Send + 'static) {
        let (tx, rx) = mpsc::channel();
        self.task = Some(rx);
        std::thread::spawn(move || {
            let _ = tx.send(job());
        });
    }
    pub fn check(&mut self, manual: bool) {
        if self.busy() {
            return;
        }
        self.manual = manual;
        self.version.clear();
        self.ready = None;
        self.asset = None;
        self.message = if manual {
            "Checking for updates…".into()
        } else {
            String::new()
        };
        self.run(check)
    }
    pub fn download(&mut self) {
        if self.busy() {
            return;
        }
        if let Some(a) = self.asset.clone() {
            self.manual = true;
            self.message = "Downloading and verifying…".into();
            self.run(move || download(a))
        }
    }
    pub fn install(&self) -> Result<(), String> {
        let path = self.ready.as_ref().ok_or("No verified installer")?;
        let asset = self.asset.as_ref().ok_or("No release")?;
        verify(
            &std::fs::read(path).map_err(|e| e.to_string())?,
            &asset.signature,
        )?;
        #[cfg(target_os = "linux")]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o700))
                .map_err(|e| e.to_string())?;
            std::process::Command::new(path)
                .spawn()
                .map_err(|e| e.to_string())?;
            Ok(())
        }
        #[cfg(not(target_os = "linux"))]
        open::that(path).map_err(|e| e.to_string())
    }
    pub fn poll(&mut self, dismissed: &str) -> bool {
        let Some(rx) = &self.task else { return false };
        let value = match rx.try_recv() {
            Ok(r) => r,
            Err(mpsc::TryRecvError::Empty) => return false,
            Err(_) => Err("Update check interrupted".into()),
        };
        self.task = None;
        self.message = match value {
            Ok(ResultKind::Found(v, a)) if self.manual || v != dismissed => {
                self.asset = Some(a);
                self.version = v.clone();
                format!("Rune {v} available")
            }
            Ok(ResultKind::Ready(path)) => {
                self.ready = Some(path);
                "Verified update ready".into()
            }
            Ok(ResultKind::Current) if self.manual => "Up to date".into(),
            Err(e) if self.manual => format!("Rune feed unavailable · {e}"),
            _ => String::new(),
        };
        true
    }
}
#[test]
fn no_unsigned_updates() {
    assert!(verify(b"fixture", "dW5zaWduZWQ=").is_err())
}
