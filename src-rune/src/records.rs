use crate::source::{Cursor, Position, Source};
use crate::tree::{Scope, Tree};
use std::{
    path::Path,
    sync::{
        Arc,
        mpsc::{self, Receiver, TryRecvError},
    },
    time::Instant,
};
pub const PAGE: usize = 256;
const STEP: usize = 1000;

#[derive(Default)]
struct Index {
    points: Vec<(usize, Position)>,
    count: usize,
    bad: usize,
    error: Option<String>,
    pending: Option<Receiver<Batch>>,
    elapsed: f64,
}
#[derive(Default)]
struct Batch {
    points: Vec<(usize, Position)>,
    count: usize,
    bad: usize,
    finished: Option<Result<(), String>>,
    elapsed: f64,
}
fn label(lines: bool, p: Position) -> String {
    if lines {
        format!("Line {}", p.line)
    } else {
        format!("[{}]", p.record)
    }
}
fn append(t: &mut Tree, lines: bool, p: Position, raw: &str) -> Result<(), String> {
    let mut key = label(lines, p);
    let v = match serde_json::from_str(raw) {
        Ok(v) => v,
        Err(_) if lines => {
            key.push_str(" (unreadable)");
            serde_json::Value::String(raw.to_owned())
        }
        Err(e) => return Err(format!("{key}: {e}")),
    };
    t.push(key, v, None, 0);
    Ok(())
}
fn matches(lines: bool, p: Position, raw: &str, q: &str, scope: &Scope) -> Result<bool, String> {
    if q.is_empty() {
        return Ok(true);
    }
    // A literal word cannot match synthetic array indices or container counts.
    if q.bytes().any(|c| c.is_ascii_alphabetic())
        && !raw.contains('\\')
        && !(lines && ("line ".contains(q) || q.starts_with("line ")))
        && !raw.to_lowercase().contains(q)
    {
        return Ok(false);
    }
    let mut t = Tree::default();
    append(&mut t, lines, p, raw)?;
    t.scoped(q, scope);
    Ok(!t.visible.is_empty())
}
impl Index {
    fn scan(source: Arc<Source>, start: Position, q: String, scope: Scope) -> Self {
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let start_time = Instant::now();
            let mut cursor = Cursor::new(source.clone(), start);
            let mut batch = Batch::default();
            let mut prev = 0;
            let mut count = 0;
            let mut bad = 0;
            let mut next = 0;
            let result = (|| -> Result<(), String> {
                loop {
                    let pos = cursor.pos;
                    let Some((p, raw)) = cursor.next()? else {
                        break;
                    };
                    if source.lines && serde_json::from_str::<serde::de::IgnoredAny>(raw).is_err() {
                        bad += 1
                    }
                    if matches(source.lines, p, raw, &q, &scope)? {
                        if (count == 0 && !q.is_empty())
                            || (count > 0 && (count % STEP == 0 || pos.offset - prev >= 1 << 20))
                        {
                            batch.points.push((count, pos));
                            prev = pos.offset;
                        }
                        count += 1;
                    }
                    // Dropping a document or starting another search cancels this worker.
                    if p.record >= next {
                        next = p.record + 16384;
                        batch.bad = bad;
                        batch.count = count;
                        if tx.send(std::mem::take(&mut batch)).is_err() {
                            return Ok(());
                        }
                    }
                }
                Ok(())
            })();
            batch.finished = Some(result);
            batch.elapsed = start_time.elapsed().as_secs_f64();
            batch.bad = bad;
            batch.count = count;
            let _ = tx.send(batch);
        });
        Self {
            pending: Some(rx),
            ..Self::default()
        }
    }
    fn poll(&mut self) -> bool {
        let Some(rx) = &self.pending else {
            return false;
        };
        let mut changed = false;
        loop {
            match rx.try_recv() {
                Ok(b) => {
                    changed = true;
                    self.bad = b.bad;
                    self.count = self.count.max(b.count);
                    self.points.extend(b.points);
                    if let Some(result) = b.finished {
                        self.elapsed = b.elapsed;
                        self.error = result.err();
                        self.pending = None;
                        break;
                    }
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    self.error = Some("Index worker stopped".into());
                    self.pending = None;
                    return true;
                }
            }
        }
        changed
    }
}
pub struct Records {
    pub scope: Scope,
    #[cfg(test)]
    _dir: Option<tempfile::TempDir>,
    source: Arc<Source>,
    first: Position,
    index: Index,
    hits: Option<Index>,
    pub start: usize,
    pub limit: usize,
}
impl Records {
    #[cfg(test)]
    pub fn open(input: String, lines: bool) -> Result<(Tree, Option<Self>), String> {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("test.json");
        std::fs::write(&path, input).unwrap();
        let (t, mut r) = Self::load(&path, lines)?;
        if let Some(r) = &mut r {
            r._dir = Some(dir);
            r.wait()?;
        }
        Ok((t, r))
    }
    pub fn load(path: &Path, lines: bool) -> Result<(Tree, Option<Self>), String> {
        if std::fs::metadata(path).map_err(|e| e.to_string())?.len() < 1 << 20 {
            return Self::small(path, lines);
        }
        let file = Source::open(path, lines).map_err(|e| e.to_string())?;
        let initial = file.start()?;
        if let Some(first) = initial {
            let mut c = Cursor::new(file.clone(), first);
            let limit = std::env::var("JSONINJA_WINDOW_RECORDS")
                .ok()
                .and_then(|s| s.parse::<usize>().ok())
                .unwrap_or(PAGE)
                .clamp(32, 1024);
            let mut tree = Tree::default();
            for _ in 0..limit {
                let Some((p, raw)) = c.next()? else {
                    return Self::small(path, lines);
                };
                append(&mut tree, lines, p, raw)?;
            }
            tree.filter("");
            let mut index = Index::scan(file.clone(), first, String::new(), Scope::default());
            index.count = limit;
            // The first window is navigable even before the worker gets CPU time.
            index.points.push((0, first));
            return Ok((
                tree,
                Some(Self {
                    #[cfg(test)]
                    _dir: None,
                    scope: Scope::default(),
                    source: file,
                    first,
                    index,
                    hits: None,
                    start: 0,
                    limit,
                }),
            ));
        }
        Self::small(path, lines)
    }
    fn small(path: &Path, lines: bool) -> Result<(Tree, Option<Self>), String> {
        let s = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
        Ok((Tree::parse(&s, lines)?, None))
    }
    fn active(&self) -> &Index {
        self.hits.as_ref().unwrap_or(&self.index)
    }
    pub fn count(&self) -> usize {
        self.active().count
    }
    pub fn bad(&self) -> usize {
        self.index.bad
    }
    pub fn busy(&self) -> bool {
        self.active().pending.is_some()
    }
    pub fn error(&self) -> Option<&str> {
        self.active().error.as_deref()
    }
    pub fn poll(&mut self) -> bool {
        let changed = self.index.poll();
        if let Some(h) = &mut self.hits {
            h.poll()
        } else {
            changed
        }
    }
    pub fn page(&self, start: usize, q: &str) -> Result<Tree, String> {
        let mut t = Tree::default();
        let index = self.active();
        let needle = q.to_lowercase();
        let end = (start + self.limit).min(index.count);
        if start >= end {
            return Ok(t);
        }
        let mut point = index.points.partition_point(|(i, _)| *i <= start) - 1;
        let (mut ordinal, pos) = index.points[point];
        let mut c = Cursor::new(self.source.clone(), pos);
        while ordinal < end {
            if let Some(&(next, pos)) = index.points.get(point + 1)
                && next == ordinal
            {
                point += 1;
                c = Cursor::new(self.source.clone(), pos);
            }
            let Some((p, raw)) = c.next()? else {
                return Err("File ended before the indexed position".into());
            };
            if matches(self.source.lines, p, raw, &needle, &self.scope)? {
                if ordinal >= start {
                    append(&mut t, self.source.lines, p, raw)?
                }
                ordinal += 1;
            }
        }
        t.scoped(q, &self.scope);
        Ok(t)
    }
    pub fn record(
        &self,
        ordinal: usize,
        q: &str,
    ) -> Result<(std::ops::Range<u64>, String), String> {
        let index = self.active();
        if ordinal >= index.count {
            return Err("Record unavailable".into());
        }
        let (mut at, pos) = index.points[index.points.partition_point(|(i, _)| *i <= ordinal) - 1];
        let mut c = Cursor::new(self.source.clone(), pos);
        let needle = q.to_lowercase();
        while let Some((p, raw)) = c.next()? {
            if matches(self.source.lines, p, raw, &needle, &self.scope)? {
                if at == ordinal {
                    return Ok((p.offset..p.offset + raw.len() as u64, raw.into()));
                }
                at += 1
            }
        }
        Err("Record unavailable".into())
    }
    pub fn write_copy(
        &self,
        target: &Path,
        range: std::ops::Range<u64>,
        text: &str,
    ) -> Result<(), String> {
        if self.source.lines && text.contains(['\n', '\r']) {
            return Err("A JSON Lines record must fit on one line.".into());
        }
        serde_json::from_str::<serde::de::IgnoredAny>(text).map_err(|e| e.to_string())?;
        crate::storage::atomic(target, |out| self.source.copy_with_edit(out, range, text))
            .map_err(|e| e.to_string())
    }
    pub fn export(&self, path: std::path::PathBuf, pretty: bool) -> Receiver<Result<(), String>> {
        let (send, receive) = mpsc::channel();
        let file = self.source.clone();
        let first = self.first;
        std::thread::spawn(move || {
            use std::io::{BufWriter, Write};
            let job = crate::storage::atomic(&path, |out| {
                let mut out = BufWriter::new(out);
                let mut cursor = Cursor::new(file, first);
                out.write_all(b"[")?;
                while let Some((pos, raw)) = cursor.next().map_err(std::io::Error::other)? {
                    if pos.record > 0 {
                        out.write_all(b",")?
                    }
                    if pretty {
                        out.write_all(b"\n  ")?
                    }
                    let text = crate::formats::reflow(raw, crate::Format::Json, pretty)
                        .map_err(std::io::Error::other)?;
                    if pretty {
                        out.write_all(text.replace('\n', "\n  ").as_bytes())?
                    } else {
                        out.write_all(text.as_bytes())?
                    }
                }
                if pretty && cursor.pos.record > 0 {
                    out.write_all(b"\n")?
                }
                out.write_all(b"]")?;
                out.flush()
            });
            let _ = send.send(job.map_err(|e| e.to_string()));
        });
        receive
    }
    pub fn search(&mut self, q: &str) -> Result<Tree, String> {
        self.start = 0;
        self.hits = if q.is_empty() {
            None
        } else {
            Some(Index::scan(
                self.source.clone(),
                self.first,
                q.to_lowercase(),
                self.scope.clone(),
            ))
        };
        self.page(0, q)
    }
    #[cfg(test)]
    pub fn info(&self) -> (f64, usize) {
        (self.active().elapsed, self.active().points.len())
    }
    #[cfg(test)]
    pub fn wait(&mut self) -> Result<(), String> {
        while self.busy() {
            self.poll();
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        self.error().map_or(Ok(()), |e| Err(e.to_owned()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seeks_past_mapping_edges_and_sparse_checkpoints() {
        let padding = "x".repeat(4090);
        let mut input = format!("[{}", format!("\"{padding}東京\",").repeat(2010));
        input.push_str(r#"{"tail":42}]"#);
        let (_, r) = Records::open(input, false).unwrap();
        let mut r = r.unwrap();
        assert_eq!(r.count(), 2011);
        assert!(r.info().1 < 20);
        assert_eq!(r.page(2008, "").unwrap().nodes[3].value, "42");
        r.search("東京").unwrap();
        r.wait().unwrap();
        assert_eq!(r.count(), 2010);
        assert_eq!(r.page(2009, "東京").unwrap().nodes[0].key, "[2009]");
    }

    #[test]
    fn rejects_bad_separators_after_the_first_window() {
        let prefix = format!("[{}{}", " ".repeat(1 << 20), "true,".repeat(1024));
        for tail in ["]", "3 4]", "[}]", "false"] {
            assert!(Records::open(format!("{prefix}{tail}"), false).is_err());
        }
        let text = format!(
            "{}\n{}true false",
            " ".repeat(1 << 20),
            "true\n".repeat(1024)
        );
        let (_, r) = Records::open(text, true).unwrap();
        assert_eq!(r.unwrap().bad(), 1);
    }

    #[test]
    fn indexed_array_preserves_offsets_and_searches_unloaded_records() {
        let mut input = format!("\u{feff}[{}", " ".repeat(1024 * 1024));
        input.push_str(&r#"{"key":"東京, ]"},"#.repeat(PAGE));
        input.push_str(r#"{"key":"\u0045nd","number":900719925474099312345}]"#);
        let (first, index) = Records::open(input.clone(), false).unwrap();
        let mut r = index.unwrap();
        assert_eq!(first.nodes.len(), PAGE * 2);
        assert_eq!(first.nodes[1].value, "\"東京, ]\"");
        assert_eq!(
            r.page(PAGE, "").unwrap().nodes[2].value,
            "900719925474099312345"
        );
        r.search("end").unwrap();
        r.wait().unwrap();
        let found = r.page(0, "end").unwrap();
        assert_eq!(r.count(), 1);
        assert_eq!(found.nodes[0].key, "[256]");
        assert_eq!(found.visible, [0, 1]);
        r.search("absent").unwrap();
        r.wait().unwrap();
        assert_eq!(r.count(), 0);
        r.search("").unwrap();
        assert_eq!(r.count(), PAGE + 1);
        assert!(Records::open(format!("{input} false"), false).is_err());
        input.pop();
        assert!(Records::open(input, false).is_err());
    }

    #[test]
    fn indexed_jsonl_preserves_physical_line_numbers() {
        let input = format!(
            "{}\r\n{}\r\ntrue",
            " ".repeat(1024 * 1024),
            "null\r\n".repeat(PAGE)
        );
        let (_, r) = Records::open(input.clone(), true).unwrap();
        assert_eq!(r.unwrap().page(PAGE, "").unwrap().nodes[0].key, "Line 259");
        let (_, r) = Records::open(format!("{input}\n[\ntrue"), true).unwrap();
        let r = r.unwrap();
        assert_eq!(r.bad(), 1);
        let page = r.page(PAGE + 1, "").unwrap();
        assert_eq!(page.nodes[0].key, "Line 260 (unreadable)");
        assert_eq!(page.nodes[1].key, "Line 261");
    }
}
