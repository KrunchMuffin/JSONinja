//! Only Rune channel artifacts may be offered to this beta.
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
    "https://github.com/KrunchMuffin/JSONinja/releases/download/rune-beta/rune-latest.json";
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
    let feed: Feed = serde_json::from_slice(&get(FEED, 1 << 20)?).map_err(|e| e.to_string())?;
    select(feed, std::env::consts::OS, std::env::consts::ARCH)
}
fn select(mut feed: Feed, os: &str, arch: &str) -> Job {
    let version =
        semver::Version::parse(feed.version.trim_start_matches('v')).map_err(|e| e.to_string())?;
    if version <= semver::Version::parse(env!("CARGO_PKG_VERSION")).unwrap() {
        return Ok(ResultKind::Current);
    }
    let platform = format!("{os}-{arch}");
    let asset = feed
        .platforms
        .remove(&platform)
        .ok_or("No Rune update for this platform")?;
    let suffix = match os {
        "windows" => "-setup.exe",
        "linux" => ".AppImage",
        "macos" => ".dmg",
        _ => return Err("Unsupported platform".into()),
    };
    let target = if os == "macos" {
        "macos-universal"
    } else {
        &platform
    };
    let filename = format!("JSONinja-Rune-{version}-{target}{suffix}");
    if asset.url != format!("{RELEASES}/download/rune-beta/{filename}")
        || asset.signature.trim().is_empty()
    {
        return Err("Expected a signed Rune beta installer for this platform".into());
    }
    Ok(ResultKind::Found(version.to_string(), asset))
}
fn verify(data: &[u8], signature: &str, filename: &str, version: &str) -> Result<(), String> {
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
    key.verify(data, &sig, false).map_err(|e| e.to_string())?;
    if !sig
        .trusted_comment()
        .ends_with(&format!("\tfile:{filename}\tversion:{version}"))
    {
        return Err("Signature does not match the requested release and filename".into());
    }
    Ok(())
}
fn download(asset: Asset, version: String) -> Job {
    let bytes = get(&asset.url, 512 << 20)?;
    verify(
        &bytes,
        &asset.signature,
        asset.url.rsplit('/').next().unwrap_or_default(),
        &version,
    )?;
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
            let version = self.version.clone();
            self.run(move || download(a, version))
        }
    }
    pub fn install(&self) -> Result<(), String> {
        let path = self.ready.as_ref().ok_or("No verified installer")?;
        let asset = self.asset.as_ref().ok_or("No release")?;
        verify(
            &std::fs::read(path).map_err(|e| e.to_string())?,
            &asset.signature,
            asset.url.rsplit('/').next().unwrap_or_default(),
            &self.version,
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
    assert!(verify(b"fixture", "dW5zaWduZWQ=", "fixture", "1").is_err())
}

#[test]
#[ignore = "requires release artifacts in JSONINJA_RELEASE_DIR"]
fn verify_release_assets() {
    let dir = PathBuf::from(std::env::var_os("JSONINJA_RELEASE_DIR").unwrap());
    let version = env!("CARGO_PKG_VERSION");
    let mut count = 0;
    for entry in std::fs::read_dir(&dir).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_none_or(|s| s != "sig") {
            continue;
        }
        let file = path.file_stem().unwrap().to_str().unwrap();
        let data = std::fs::read(dir.join(file)).unwrap();
        let sig = std::fs::read_to_string(&path).unwrap();
        verify(&data, &sig, file, version).unwrap();
        assert!(verify(&data, &sig, file, "0.0.0").is_err());
        assert!(verify(&data, &sig, "other", version).is_err());
        println!("Verified {file}");
        count += 1;
    }
    assert!(count > 0);
}

#[test]
fn beta_only_offers_the_expected_installer() {
    let make = |version: &str, file: &str, sig: &str| Feed {
        version: version.into(),
        platforms: [(
            "windows-x86_64".into(),
            Asset {
                url: format!("{RELEASES}/download/rune-beta/{file}"),
                signature: sig.into(),
            },
        )]
        .into(),
    };
    let newer = "3.0.0-beta.99";
    let file = "JSONinja-Rune-3.0.0-beta.99-windows-x86_64-setup.exe";
    let win = |feed| select(feed, "windows", "x86_64");
    assert!(matches!(
        win(make(newer, file, "sig")),
        Ok(ResultKind::Found(..))
    ));
    assert!(matches!(
        win(make("2.5.6", file, "sig")),
        Ok(ResultKind::Current)
    ));
    assert!(win(make(newer, file, "")).is_err());
    assert!(win(make(newer, "../other.exe", "sig")).is_err());
    assert!(select(make(newer, file, "sig"), "macos", "aarch64").is_err());
    let mut updates = Updates::default();
    let (tx, rx) = mpsc::channel();
    updates.task = Some(rx);
    tx.send(win(make(newer, file, "sig"))).unwrap();
    assert!(updates.poll(newer));
    assert!(updates.message.is_empty() && updates.asset.is_none());
}
