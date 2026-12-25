//! Read short, disposable views. Never map the whole file into the working set.
use serde::Deserialize;
use serde_json::value::RawValue;
use std::{fs::File, io, ops::Deref, path::Path, sync::Arc};

#[derive(Clone, Copy, PartialEq)]
pub enum Shape {
    Array,
    Object,
    Lines,
}
pub struct Source {
    file: File,
    len: u64,
    pub shape: Shape,
}
/// An object member at least this large is opened so its contents become records.
const NESTED: usize = 1 << 20;
/// An array or object member the cursor is inside, and where to resume after it.
pub struct Outer {
    /// Offset of the member key, which identifies the container across cursors.
    pub at: u64,
    pub key: String,
    pub object: bool,
    pub parent: Option<Arc<Outer>>,
    item: usize,
}
/// One array item, object member value or physical line.
pub struct Record<'a> {
    /// `offset` is where `raw` starts, after any object key.
    pub pos: Position,
    /// The object key as written, including quotes and escapes.
    pub key: Option<&'a str>,
    pub raw: &'a str,
}
#[derive(Clone, Default)]
pub struct Position {
    pub offset: u64,
    pub record: usize,
    pub line: usize,
    /// Position within the innermost container.
    pub item: usize,
    pub object: bool,
    pub outer: Option<Arc<Outer>>,
}
impl Position {
    /// Opened containers around this record, outermost first.
    pub fn chain(&self) -> Vec<&Outer> {
        let mut chain: Vec<_> =
            std::iter::successors(self.outer.as_deref(), |o| o.parent.as_deref()).collect();
        chain.reverse();
        chain
    }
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
    /// Returns no position when the document has no records to index.
    pub fn open(path: &Path, lines: bool) -> Result<(Arc<Self>, Option<Position>), String> {
        let mut opts = File::options();
        opts.read(true);
        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt;
            // Deny concurrent writers and replacements for the mapping lifetime.
            opts.share_mode(1);
        }
        let file = opts.open(path).map_err(|e| e.to_string())?;
        let len = file.metadata().map_err(|e| e.to_string())?.len();
        let mut shape = if lines { Shape::Lines } else { Shape::Array };
        let mut source = Arc::new(Self { file, len, shape });
        let mut c = Cursor::new(
            source.clone(),
            Position {
                line: 1,
                ..Default::default()
            },
        );
        c.refill(65536)?;
        if c.buf.starts_with(&[239, 187, 191]) {
            c.pos.offset = 3
        }
        if !lines {
            c.whitespace()?;
            shape = match c.peek() {
                Some(b'[') => Shape::Array,
                Some(b'{') => Shape::Object,
                _ => return Ok((source, None)),
            };
            c.pos.object = shape == Shape::Object;
            c.pos.offset += 1;
        }
        let first = c.pos.clone();
        drop(c);
        Arc::get_mut(&mut source)
            .expect("the probe cursor was dropped")
            .shape = shape;
        Ok((source, Some(first)))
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
}

/// Length of the JSON value starting `bytes`, or None when the view may cut it short.
fn token(bytes: &[u8], partial: bool) -> Result<Option<usize>, String> {
    match <&RawValue>::deserialize(&mut serde_json::Deserializer::from_slice(bytes)) {
        Ok(v) if !partial || v.get().len() < bytes.len() => Ok(Some(v.get().len())),
        Err(e) if !partial || !e.is_eof() => Err(e.to_string()),
        _ => Ok(None),
    }
}
fn gap(bytes: &[u8], from: usize) -> usize {
    from + bytes[from..]
        .iter()
        .take_while(|b| matches!(b, b' ' | b'\n' | b'\r' | b'\t'))
        .count()
}
/// Key length and value start of the object member starting `bytes`.
fn member(bytes: &[u8], partial: bool) -> Result<Option<(usize, usize)>, String> {
    match bytes.first() {
        Some(b'"') => (),
        None if partial => return Ok(None),
        _ => return Err("expected a key in double quotes".into()),
    }
    let Some(key) = token(bytes, partial)? else {
        return Ok(None);
    };
    let colon = gap(bytes, key);
    match bytes.get(colon) {
        Some(b':') => (),
        None if partial => return Ok(None),
        _ => return Err("expected a colon after the key".into()),
    }
    Ok(Some((key, gap(bytes, colon + 1))))
}
/// Empty containers stay ordinary records, since they hold none of their own.
fn opens(bytes: &[u8], start: usize) -> bool {
    let close = match bytes.get(start) {
        Some(b'[') => b']',
        Some(b'{') => b'}',
        _ => return false,
    };
    bytes
        .get(gap(bytes, start + 1))
        .is_some_and(|b| *b != close)
}

pub struct Cursor {
    source: Arc<Source>,
    buf: Window,
    base: u64,
    pub pos: Position,
    /// Where to resume for the last record without measuring its containers again.
    pub checkpoint: Position,
    /// The last record is the first one in a container.
    pub entered: bool,
}
impl Cursor {
    pub fn new(source: Arc<Source>, pos: Position) -> Self {
        Self {
            source,
            buf: Window::Bytes(vec![]),
            base: pos.offset,
            checkpoint: pos.clone(),
            entered: false,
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
    pub fn next(&mut self) -> Result<Option<Record<'_>>, String> {
        if self.source.shape == Shape::Lines {
            return self.line();
        }
        self.entered = false;
        let (key, start, end) = loop {
            self.checkpoint = self.pos.clone();
            self.whitespace()?;
            let object = self.pos.object;
            let close = if object { b'}' } else { b']' };
            if self.peek() == Some(close) {
                self.pos.offset += 1;
                if let Some(outer) = self.pos.outer.take() {
                    // Only object members are opened, so the parent is an object.
                    self.pos.object = true;
                    self.pos.item = outer.item;
                    self.pos.outer = outer.parent.clone();
                    continue;
                }
                self.whitespace()?;
                if self.peek().is_some() {
                    return Err(format!(
                        "Trailing content after {}",
                        if object { "object" } else { "array" }
                    ));
                }
                return Ok(None);
            }
            if self.pos.item > 0 {
                if self.peek() != Some(b',') {
                    return Err(format!(
                        "Expected comma or {} after record {}",
                        close as char, self.pos.record
                    ));
                }
                self.pos.offset += 1;
                self.whitespace()?;
            }
            if let Some(spans) = self.value()? {
                break spans;
            }
        };
        let i = self.local();
        let text = |from: usize, to: usize| {
            std::str::from_utf8(&self.buf[i + from..i + to]).map_err(|e| e.to_string())
        };
        let mut pos = self.pos.clone();
        pos.offset += start as u64;
        let record = Record {
            key: if pos.object {
                Some(text(0, key)?)
            } else {
                None
            },
            raw: text(start, end)?,
            pos,
        };
        self.pos.record += 1;
        self.pos.item += 1;
        self.pos.offset += end as u64;
        Ok(Some(record))
    }
    /// Key length, value start and value end, or None after opening a large member.
    fn value(&mut self) -> Result<Option<(usize, usize, usize)>, String> {
        let mut limit = 4 << 20;
        loop {
            let bytes = &self.buf[self.local()..];
            let partial = self.base + (self.buf.len() as u64) < self.source.len;
            let found = (|| {
                let head = if self.pos.object {
                    member(bytes, partial)?
                } else {
                    Some((0, 0))
                };
                let Some((key, start)) = head else {
                    return Ok(None);
                };
                Ok(Some((key, start, token(&bytes[start..], partial)?)))
            })()
            .map_err(|e: String| {
                format!(
                    "Record {} on line {}: {e}",
                    self.pos.record + 1,
                    self.pos.line
                )
            })?;
            if let Some((key, start, len)) = found {
                // A cut-off value is at least as long as the view. Deciding by size alone
                // keeps every pass over the file in agreement about record numbers.
                if self.pos.object
                    && len.unwrap_or(bytes.len() - start) >= NESTED
                    && opens(bytes, start)
                {
                    let key = std::str::from_utf8(&bytes[..key])
                        .map_err(|e| e.to_string())?
                        .to_owned();
                    let object = bytes[start] == b'{';
                    self.pos.outer = Some(Arc::new(Outer {
                        at: self.pos.offset,
                        key,
                        object,
                        item: self.pos.item + 1,
                        parent: self.pos.outer.take(),
                    }));
                    self.pos.object = object;
                    self.pos.item = 0;
                    self.entered = true;
                    self.pos.offset += start as u64 + 1;
                    return Ok(None);
                }
                if let Some(len) = len {
                    return Ok(Some((key, start, start + len)));
                }
            }
            if limit > 64 << 20 {
                return Err("Individual record exceeds the 64 MiB read window".into());
            }
            self.refill(limit)?;
            limit *= 2;
        }
    }
    fn line(&mut self) -> Result<Option<Record<'_>>, String> {
        self.checkpoint = self.pos.clone();
        self.whitespace()?;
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
        let pos = self.pos.clone();
        self.pos.record += 1;
        self.pos.offset += len as u64;
        Ok(Some(Record {
            pos,
            key: None,
            raw,
        }))
    }
}
