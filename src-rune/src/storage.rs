use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
};
pub const ENCODINGS: [&str; 3] = ["UTF-8", "Latin-1", "Windows-1252"];
#[derive(Default, Clone, Copy)]
pub struct Codec {
    pub encoding: usize,
    pub bom: bool,
    pub crlf: bool,
}
pub fn read(path: &Path, force: Option<usize>) -> Result<(String, Codec), String> {
    let bytes = fs::read(path).map_err(|e| e.to_string())?;
    let bom = bytes.starts_with(&[239, 187, 191]);
    let raw = if bom { &bytes[3..] } else { &bytes };
    let encoding = force.unwrap_or_else(|| usize::from(std::str::from_utf8(raw).is_err()));
    let text = match encoding {
        1 => raw.iter().map(|&b| char::from(b)).collect(),
        2 => encoding_rs::WINDOWS_1252
            .decode_without_bom_handling(raw)
            .0
            .into_owned(),
        _ => std::str::from_utf8(raw)
            .map_err(
                |_| "Invalid UTF-8. Choose Latin-1 or Windows-1252 to avoid losing characters.",
            )?
            .to_owned(),
    };
    let crlf = text.contains("\r\n");
    Ok((
        if crlf {
            text.replace("\r\n", "\n")
        } else {
            text
        },
        Codec {
            encoding,
            bom,
            crlf,
        },
    ))
}
pub fn atomic(path: &Path, write: impl FnOnce(&mut fs::File) -> io::Result<()>) -> io::Result<()> {
    let mut f = tempfile::NamedTempFile::new_in(path.parent().unwrap_or(Path::new(".")))?;
    write(f.as_file_mut())?;
    if let Ok(m) = path.metadata() {
        if m.permissions().readonly() {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "Read-only file",
            ));
        }
        f.as_file().set_permissions(m.permissions())?;
    }
    f.as_file().sync_all()?;
    f.persist(path).map_err(|e| e.error)?;
    Ok(())
}
pub fn save(path: &Path, source: &str, c: Codec) -> Result<(), String> {
    let converted;
    let mut text = source;
    if c.crlf {
        converted = source.replace("\r\n", "\n").replace('\n', "\r\n");
        text = &converted
    }
    let mut bytes = Vec::new();
    if c.bom {
        bytes.extend([239, 187, 191])
    }
    match c.encoding {
        1 => {
            for ch in text.chars() {
                bytes.push(
                    u8::try_from(ch as u32)
                        .map_err(|_| "Character outside Latin-1. Use Save as UTF-8.")?,
                )
            }
        }
        2 => {
            let (encoded, _, bad) = encoding_rs::WINDOWS_1252.encode(text);
            if bad {
                return Err("Character outside Windows-1252. Use Save as UTF-8.".into());
            }
            bytes.extend_from_slice(&encoded)
        }
        _ => bytes.extend_from_slice(text.as_bytes()),
    }
    atomic(path, |file| file.write_all(&bytes)).map_err(|e| e.to_string())
}
#[derive(Serialize, Deserialize, Clone)]
#[serde(default)]
pub struct Preferences {
    pub theme: usize,
    pub font: usize,
    pub size: u8,
    pub lines: bool,
    pub wrap: bool,
    pub whitespace: bool,
    pub rainbow: bool,
    pub indices: bool,
    pub types: bool,
    pub lengths: bool,
    pub threshold: u8,
    pub expand: bool,
    pub highlight: bool,
    pub stats: bool,
    pub path: bool,
    pub colors: [String; 8],
    pub recent: Vec<PathBuf>,
    pub auto_update: bool,
    pub dismissed: String,
    pub more_apps: bool,
}
impl Default for Preferences {
    fn default() -> Self {
        Self {
            theme: 0,
            font: 0,
            size: 14,
            lines: true,
            wrap: true,
            whitespace: false,
            rainbow: true,
            indices: true,
            types: false,
            lengths: true,
            threshold: 40,
            expand: false,
            highlight: true,
            stats: true,
            path: true,
            colors: Default::default(),
            recent: vec![],
            auto_update: true,
            dismissed: String::new(),
            more_apps: true,
        }
    }
}
impl Preferences {
    fn file() -> Option<PathBuf> {
        Some(
            dirs::config_dir()?
                .join("jsoninja-rune")
                .join("settings.json"),
        )
    }
    pub fn read() -> Self {
        let mut p: Self = Self::file()
            .and_then(|f| fs::read(f).ok())
            .and_then(|s| serde_json::from_slice(&s).ok())
            .unwrap_or_default();
        p.theme %= 4;
        p.font %= 5;
        p.size = p.size.clamp(10, 24);
        p.threshold = p.threshold.clamp(10, 100);
        p.recent.truncate(10);
        p
    }
    pub fn store(&self) -> Result<(), String> {
        let path = Self::file().ok_or("No configuration directory")?;
        fs::create_dir_all(path.parent().unwrap()).map_err(|e| e.to_string())?;
        atomic(&path, |f| Ok(serde_json::to_writer_pretty(f, self)?)).map_err(|e| e.to_string())
    }
    pub fn remember(&mut self, p: PathBuf) {
        self.recent.retain(|old| old != &p);
        self.recent.insert(0, p);
        self.recent.truncate(10)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn roundtrip() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("a.json");
        for bytes in [&b"\xef\xbb\xbf{\r\n}\r\n"[..], b"\"caf\xe9\""] {
            fs::write(&p, bytes).unwrap();
            let (text, c) = read(&p, None).unwrap();
            save(&p, &text, c).unwrap();
            assert_eq!(fs::read(&p).unwrap(), bytes);
        }
        assert!(
            save(
                &p,
                "€",
                Codec {
                    encoding: 1,
                    ..Default::default()
                }
            )
            .is_err()
        );
        assert_eq!(fs::read(p).unwrap(), b"\"caf\xe9\"");
    }
}
