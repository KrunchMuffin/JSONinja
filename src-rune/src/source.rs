//! Read short, disposable views. Never map the whole file into the working set.
use serde::Deserialize;
use serde_json::value::RawValue;
use std::{fs::File, io, ops::Deref, path::Path, sync::Arc};

pub struct Source {
    file: File,
    len: u64,
    pub lines: bool,
}
#[derive(Clone, Copy, Default)]
pub struct Position {
    pub offset: u64,
    pub record: usize,
    pub line: usize,
}

enum Window {
    #[cfg(windows)]
    Map(memmap2::Mmap),
    Bytes(Vec<u8>),
}
impl Deref for Window {
    type Target = [u8];
    fn deref(&self) -> &[u8] {
        match self {
            #[cfg(windows)]
            Self::Map(m) => m,
            Self::Bytes(b) => b,
        }
    }
}
impl Source {
    pub fn copy_with_edit(
        &self,
        out: &mut File,
        range: std::ops::Range<u64>,
        replacement: &str,
    ) -> io::Result<()> {
        use std::io::{Read, Seek, SeekFrom, Write};
        let mut input = self.file.try_clone()?;
        input.seek(SeekFrom::Start(0))?;
        if io::copy(&mut Read::by_ref(&mut input).take(range.start), out)? != range.start {
            return Err(io::Error::from(io::ErrorKind::UnexpectedEof));
        }
        out.write_all(replacement.as_bytes())?;
        input.seek(SeekFrom::Start(range.end))?;
        io::copy(&mut input, out)?;
        Ok(())
    }
    pub fn open(path: &Path, lines: bool) -> io::Result<Arc<Self>> {
        let mut opts = File::options();
        opts.read(true);
        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt;
            // Deny concurrent writers and replacements for the mapping lifetime.
            opts.share_mode(1);
        }
        let file = opts.open(path)?;
        let len = file.metadata()?.len();
        Ok(Arc::new(Self { file, len, lines }))
    }
    fn view(&self, at: u64, limit: usize) -> io::Result<Window> {
        let len = self.len.saturating_sub(at).min(limit as u64) as usize;
        if len == 0 {
            return Ok(Window::Bytes(Vec::new()));
        }
        #[cfg(windows)]
        {
            // SAFETY: the Windows handle is held read-only with FILE_SHARE_READ.
            // No writable file handles are shared. Bounds come from this same handle.
            let map = unsafe {
                memmap2::MmapOptions::new()
                    .offset(at)
                    .len(len)
                    .map(&self.file)
            }?;
            Ok(Window::Map(map))
        }
        #[cfg(not(windows))]
        {
            use std::os::unix::fs::FileExt;
            let mut bytes = vec![0; len];
            self.file.read_exact_at(&mut bytes, at)?;
            Ok(Window::Bytes(bytes))
        }
    }
    pub fn start(self: &Arc<Self>) -> Result<Option<Position>, String> {
        let mut c = Cursor::new(
            self.clone(),
            Position {
                line: 1,
                ..Default::default()
            },
        );
        c.refill(65536)?;
        if c.buf.starts_with(&[239, 187, 191]) {
            c.pos.offset = 3
        }
        if !self.lines {
            c.whitespace()?;
            if c.peek() != Some(b'[') {
                return Ok(None);
            }
            c.pos.offset += 1;
        }
        Ok(Some(c.pos))
    }
}

pub struct Cursor {
    source: Arc<Source>,
    buf: Window,
    base: u64,
    pub pos: Position,
}
impl Cursor {
    pub fn new(source: Arc<Source>, pos: Position) -> Self {
        Self {
            source,
            buf: Window::Bytes(vec![]),
            base: pos.offset,
            pos,
        }
    }
    fn refill(&mut self, size: usize) -> Result<(), String> {
        self.base = self.pos.offset;
        self.buf = self
            .source
            .view(self.base, size)
            .map_err(|e| e.to_string())?;
        Ok(())
    }
    fn local(&self) -> usize {
        (self.pos.offset - self.base) as usize
    }
    fn peek(&self) -> Option<u8> {
        self.buf.get(self.local()).copied()
    }
    fn whitespace(&mut self) -> Result<(), String> {
        loop {
            if self.peek().is_none() && self.pos.offset < self.source.len {
                self.refill(4 << 20)?;
            }
            match self.peek() {
                Some(b'\n') => self.pos.line += 1,
                Some(b' ' | b'\r' | b'\t') => (),
                _ => return Ok(()),
            }
            self.pos.offset += 1;
        }
    }
    /// A checkpoint precedes the separator, so resuming enforces the same syntax.
    pub fn next(&mut self) -> Result<Option<(Position, &str)>, String> {
        let checkpoint = self.pos;
        self.whitespace()?;
        let lines = self.source.lines;
        if lines {
            if self.peek().is_none() {
                return Ok(None);
            }
            // A malformed line is still one navigable, repairable record.
            let mut limit = 4 << 20;
            let len = loop {
                let remaining = &self.buf[self.local()..];
                if let Some(n) = remaining.iter().position(|b| *b == b'\n') {
                    break n;
                }
                if self.base + self.buf.len() as u64 >= self.source.len {
                    break remaining.len();
                }
                if limit > 64 << 20 {
                    return Err("Individual line exceeds the 64 MiB read window".into());
                }
                self.refill(limit)?;
                limit *= 2;
            };
            let i = self.local();
            let raw = std::str::from_utf8(&self.buf[i..i + len])
                .map_err(|e| e.to_string())?
                .trim_end_matches(['\r', ' ', '\t']);
            let pos = self.pos;
            self.pos.record += 1;
            self.pos.offset += len as u64;
            return Ok(Some((pos, raw)));
        } else if self.peek() == Some(b']') {
            self.pos.offset += 1;
            self.whitespace()?;
            if self.peek().is_some() {
                return Err("Trailing content after array".into());
            }
            return Ok(None);
        } else if checkpoint.record > 0 {
            if self.peek() != Some(b',') {
                return Err(format!(
                    "Expected comma or ] after record {}",
                    checkpoint.record
                ));
            }
            self.pos.offset += 1;
            self.whitespace()?;
        }
        let mut limit = 4 << 20;
        let len = loop {
            let bytes = &self.buf[self.local()..];
            let partial = self.base + (self.buf.len() as u64) < self.source.len;
            let result = <&RawValue>::deserialize(&mut serde_json::Deserializer::from_slice(bytes));
            match result {
                Ok(v) if !partial || v.get().len() < bytes.len() => break v.get().len(),
                Err(e) if !partial || !e.is_eof() => {
                    return Err(format!(
                        "Record {} on line {}: {e}",
                        checkpoint.record + 1,
                        self.pos.line
                    ));
                }
                _ => {
                    if limit > 64 << 20 {
                        return Err("Individual record exceeds the 64 MiB read window".into());
                    }
                    self.refill(limit)?;
                    limit *= 2;
                }
            }
        };
        let i = self.local();
        let raw = std::str::from_utf8(&self.buf[i..i + len]).map_err(|e| e.to_string())?;
        let pos = Position {
            line: self.pos.line,
            offset: self.pos.offset,
            ..checkpoint
        };
        self.pos.record += 1;
        self.pos.offset += len as u64;
        Ok(Some((pos, raw)))
    }
}
