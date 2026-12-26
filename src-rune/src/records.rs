use crate::export::{Fields, Kind, Sink};
use crate::filter::Filter;
use crate::source::{Cursor, Position, Record, Shape, Source};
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

/// What a scan looks for. The default accepts every record.
#[derive(Clone, Default)]
struct Want {
    q: String,
    scope: Scope,
    filter: Option<Arc<Filter>>,
}
impl Want {
    fn everything(&self) -> bool {
        self.q.is_empty() && self.filter.is_none()
    }
    fn accepts(&self, shape: Shape, r: &Record) -> Result<bool, String> {
        if let Some(f) = &self.filter
            && !f.accepts(r.raw)
        {
            return Ok(false);
        }
        matches(shape, r, &self.q, &self.scope)
    }
}
#[derive(Default)]
struct Index {
    fields: Vec<String>,
    keyed: bool,
    points: Vec<(usize, Position)>,
    count: usize,
    bad: usize,
    error: Option<String>,
    pending: Option<Receiver<Batch>>,
    elapsed: f64,
}
#[derive(Default)]
struct Batch {
    fields: Vec<String>,
    keyed: bool,
    points: Vec<(usize, Position)>,
    count: usize,
    bad: usize,
    finished: Option<Result<(), String>>,
    elapsed: f64,
}
fn label(shape: Shape, r: &Record) -> Result<String, String> {
    Ok(match r.key {
        Some(key) => shown(key, r)?,
        None if shape == Shape::Lines => format!("Line {}", r.pos.line),
        None => format!("[{}]", r.pos.item),
    })
}
/// Match the escapes the full tree shows.
fn shown(key: &str, r: &Record) -> Result<String, String> {
    Ok(serde_json::from_str::<serde_json::Value>(key)
        .map_err(|e| format!("Key of record {}: {e}", r.pos.record + 1))?
        .to_string())
}
fn append(t: &mut Tree, shape: Shape, r: &Record) -> Result<(), String> {
    let mut key = label(shape, r)?;
    let v = match serde_json::from_str(r.raw) {
        Ok(v) => v,
        Err(_) if shape == Shape::Lines => {
            key.push_str(" (unreadable)");
            serde_json::Value::String(r.raw.to_owned())
        }
        Err(e) => return Err(format!("{key}: {e}")),
    };
    let chain = r
        .pos
        .chain()
        .into_iter()
        .map(|o| Ok((o.at, shown(&o.key, r)?, o.object)))
        .collect::<Result<Vec<_>, String>>()?;
    t.record(&chain, key, v);
    Ok(())
}
fn matches(shape: Shape, r: &Record, q: &str, scope: &Scope) -> Result<bool, String> {
    if q.is_empty() {
        return Ok(true);
    }
    // A literal word cannot match synthetic array indices or container counts.
    let absent = |s: &str| !s.contains('\\') && !s.to_lowercase().contains(q);
    if q.bytes().any(|c| c.is_ascii_alphabetic())
        && !(shape == Shape::Lines && ("line ".contains(q) || q.starts_with("line ")))
        && !(r.pos.outer.is_some() && r.pos.item == 0)
        && r.key.is_none_or(absent)
        && absent(r.raw)
    {
        return Ok(false);
    }
    let mut t = Tree::default();
    append(&mut t, shape, r)?;
    t.scoped(q, scope);
    // A matching container name counts once, with the first record inside it.
    let introduced = if r.pos.item == 0 { 0 } else { t.records[0] };
    Ok(t.hits.last().is_some_and(|id| *id >= introduced))
}
impl Index {
    fn scan(source: Arc<Source>, start: Position, want: Want) -> Self {
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let start_time = Instant::now();
            let mut cursor = Cursor::new(source.clone(), start);
            let mut batch = Batch::default();
            let mut prev = 0;
            let mut count = 0;
            let mut bad = 0;
            let mut next = 0;
            let all = want.everything();
            // A page of scattered matches should not reread long stretches between them.
            let gap = if all { 1 << 20 } else { 1 << 16 };
            let mut fields = Fields::default();
            // The object that holds every match so far, if there is just one.
            let mut owner = None;
            let mut keyed = true;
            let result = (|| -> Result<(), String> {
                while let Some(r) = cursor.next()? {
                    if source.shape == Shape::Lines
                        && serde_json::from_str::<serde::de::IgnoredAny>(r.raw).is_err()
                    {
                        bad += 1
                    }
                    let hit = want.accepts(source.shape, &r)?;
                    if hit && !all {
                        fields.add(r.raw);
                        let at = r.pos.outer.as_ref().map(|o| o.at);
                        keyed &= r.key.is_some() && *owner.get_or_insert(at) == at;
                    }
                    let record = r.pos.record;
                    if hit {
                        let at = cursor.checkpoint.offset;
                        if (count == 0 && !all)
                            || (count > 0
                                && (count % STEP == 0 || at - prev >= gap || cursor.entered))
                        {
                            prev = at;
                            batch.points.push((count, cursor.checkpoint.clone()));
                        }
                        count += 1;
                    }
                    // Dropping a document or starting another search cancels this worker.
                    if record >= next {
                        next = record + 16384;
                        batch.bad = bad;
                        batch.count = count;
                        batch.fields = std::mem::take(&mut fields.new);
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
            batch.fields = fields.new;
            batch.keyed = keyed && count > 0;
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
                    self.fields.extend(b.fields);
                    self.keyed = b.keyed;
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
    pub filter: Option<Arc<Filter>>,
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
        let (file, initial) = Source::open(path, lines)?;
        if let Some(first) = initial {
            let mut c = Cursor::new(file.clone(), first.clone());
            let limit = std::env::var("JSONINJA_WINDOW_RECORDS")
                .ok()
                .and_then(|s| s.parse::<usize>().ok())
                .unwrap_or(PAGE)
                .clamp(32, 1024);
            let mut tree = Tree::default();
            let mut start = None;
            for _ in 0..limit {
                let r = match c.next() {
                    Ok(Some(r)) => r,
                    // Objects often wrap one huge member, which only the full tree can show.
                    Err(e) if file.shape != Shape::Object => return Err(e),
                    _ => return Self::small(path, lines),
                };
                append(&mut tree, file.shape, &r)?;
                start.get_or_insert_with(|| c.checkpoint.clone());
            }
            tree.filter("");
            let mut index = Index::scan(file.clone(), first.clone(), Want::default());
            index.count = limit;
            // The first window is navigable even before the worker gets CPU time.
            index
                .points
                .push((0, start.unwrap_or_else(|| first.clone())));
            return Ok((
                tree,
                Some(Self {
                    #[cfg(test)]
                    _dir: None,
                    scope: Scope::default(),
                    filter: None,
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
    fn want(&self, q: &str) -> Want {
        Want {
            q: q.to_lowercase(),
            scope: self.scope.clone(),
            filter: self.filter.clone(),
        }
    }
    /// Whether a search or filter narrows the records.
    pub fn narrowed(&self) -> bool {
        self.hits.is_some()
    }
    pub fn total(&self) -> usize {
        self.index.count
    }
    pub fn fields(&self) -> &[String] {
        &self.active().fields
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
        let want = self.want(q);
        let end = (start + self.limit).min(index.count);
        if start >= end {
            return Ok(t);
        }
        let mut point = index.points.partition_point(|(i, _)| *i <= start) - 1;
        let &(mut ordinal, ref pos) = &index.points[point];
        let mut c = Cursor::new(self.source.clone(), pos.clone());
        while ordinal < end {
            if let Some((next, pos)) = index.points.get(point + 1)
                && *next == ordinal
            {
                point += 1;
                c = Cursor::new(self.source.clone(), pos.clone());
            }
            let Some(r) = c.next()? else {
                return Err("File ended before the indexed position".into());
            };
            if want.accepts(self.source.shape, &r)? {
                if ordinal >= start {
                    append(&mut t, self.source.shape, &r)?
                }
                ordinal += 1;
            }
        }
        if let Some(f) = &self.filter {
            t.mark_records(f)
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
        let &(mut at, ref pos) =
            &index.points[index.points.partition_point(|(i, _)| *i <= ordinal) - 1];
        let mut c = Cursor::new(self.source.clone(), pos.clone());
        let want = self.want(q);
        while let Some(r) = c.next()? {
            if want.accepts(self.source.shape, &r)? {
                if at == ordinal {
                    let start = r.pos.offset;
                    return Ok((start..start + r.raw.len() as u64, r.raw.into()));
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
        if self.source.shape == Shape::Lines && text.contains(['\n', '\r']) {
            return Err("A JSON Lines record must fit on one line.".into());
        }
        serde_json::from_str::<serde::de::IgnoredAny>(text).map_err(|e| e.to_string())?;
        crate::storage::atomic(target, |out| self.source.copy_with_edit(out, range, text))
            .map_err(|e| e.to_string())
    }
    pub fn export(&self, path: std::path::PathBuf, pretty: bool) -> Receiver<Result<(), String>> {
        let (send, receive) = mpsc::channel();
        let file = self.source.clone();
        let first = self.first.clone();
        std::thread::spawn(move || {
            use std::io::{BufWriter, Write};
            let job = crate::storage::atomic(&path, |out| {
                let mut out = BufWriter::new(out);
                let ends = |object| if object { ("{", "}") } else { ("[", "]") };
                let root = file.shape == Shape::Object;
                let mut cursor = Cursor::new(file, first);
                // Offset, closing bracket and whether anything was written inside.
                let mut open = vec![(0, ends(root).1, false)];
                let line = |out: &mut BufWriter<_>, depth: usize| {
                    if pretty {
                        write!(out, "\n{:1$}", "", depth * 2)
                    } else {
                        Ok(())
                    }
                };
                let close = |out: &mut BufWriter<_>, open: &mut Vec<(u64, &str, bool)>| {
                    let (_, end, filled) = open.pop().unwrap();
                    if filled {
                        line(out, open.len())?
                    }
                    out.write_all(end.as_bytes())
                };
                let entry = |out: &mut BufWriter<_>,
                             open: &mut Vec<(u64, &str, bool)>,
                             key: Option<&str>| {
                    if std::mem::replace(&mut open.last_mut().unwrap().2, true) {
                        out.write_all(b",")?
                    }
                    line(out, open.len())?;
                    if let Some(key) = key {
                        out.write_all(key.as_bytes())?;
                        out.write_all(if pretty { b": " } else { b":" })?
                    }
                    Ok::<_, std::io::Error>(())
                };
                out.write_all(ends(root).0.as_bytes())?;
                while let Some(r) = cursor.next().map_err(std::io::Error::other)? {
                    let chain = r.pos.chain();
                    let same = open[1..]
                        .iter()
                        .zip(&chain)
                        .take_while(|(a, b)| a.0 == b.at)
                        .count();
                    while open.len() > same + 1 {
                        close(&mut out, &mut open)?
                    }
                    for outer in &chain[same..] {
                        entry(&mut out, &mut open, Some(&outer.key))?;
                        let (start, end) = ends(outer.object);
                        out.write_all(start.as_bytes())?;
                        open.push((outer.at, end, false));
                    }
                    entry(&mut out, &mut open, r.key)?;
                    let text = crate::formats::reflow(r.raw, crate::Format::Json, pretty)
                        .map_err(std::io::Error::other)?;
                    if pretty {
                        let indent = format!("\n{:1$}", "", open.len() * 2);
                        out.write_all(text.replace('\n', &indent).as_bytes())?
                    } else {
                        out.write_all(text.as_bytes())?
                    }
                }
                while !open.is_empty() {
                    close(&mut out, &mut open)?
                }
                out.flush()
            });
            let _ = send.send(job.map_err(|e| e.to_string()));
        });
        receive
    }
    /// Write the records left by the current search and filter.
    pub fn save(
        &self,
        path: std::path::PathBuf,
        kind: Kind,
        q: &str,
    ) -> Receiver<Result<(), String>> {
        let (send, receive) = mpsc::channel();
        let file = self.source.clone();
        let first = self.first.clone();
        let want = self.want(q);
        let keyed = self.active().keyed;
        std::thread::spawn(move || {
            let job = crate::storage::atomic(&path, |out| {
                let mut sink = Sink::new(std::io::BufWriter::new(out), kind, keyed)?;
                let shape = file.shape;
                let mut cursor = Cursor::new(file, first);
                while let Some(r) = cursor.next().map_err(std::io::Error::other)? {
                    if want.accepts(shape, &r).map_err(std::io::Error::other)? {
                        sink.add(r.key, r.raw)?
                    }
                }
                sink.finish()
            });
            let _ = send.send(job.map_err(|e| e.to_string()));
        });
        receive
    }
    pub fn search(&mut self, q: &str) -> Result<Tree, String> {
        self.start = 0;
        let want = self.want(q);
        self.hits = if want.everything() {
            None
        } else {
            Some(Index::scan(self.source.clone(), self.first.clone(), want))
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
    fn indexed_object_keeps_keys_and_finds_unloaded_members() {
        let mut input = format!("\u{feff}{{{}", " ".repeat(1 << 20));
        for i in 0..1500 {
            input.push_str(&format!("\"id-{i}\" : {{\"n\":{i}}} ,\n"));
        }
        input.push_str(r#""caf\u00e9, }" :"End"}"#);
        let (first, r) = Records::open(input.clone(), false).unwrap();
        let mut r = r.unwrap();
        assert_eq!(r.count(), 1501);
        assert_eq!(first.nodes[0].key, r#""id-0""#);
        assert_eq!(first.path(1), r#"$["id-0"].n"#);
        let page = r.page(1499, "").unwrap();
        assert_eq!(page.nodes[1].value, "1499");
        assert_eq!(page.nodes[2].key, r#""café, }""#);
        let (range, raw) = r.record(1500, "").unwrap();
        assert_eq!(raw, r#""End""#);
        assert_eq!(
            &input.as_bytes()[range.start as usize..range.end as usize],
            b"\"End\""
        );
        for (query, key) in [("café", r#""café, }""#), ("id-1234", r#""id-1234""#)] {
            r.search(query).unwrap();
            r.wait().unwrap();
            assert_eq!(r.count(), 1, "{query}");
            assert_eq!(r.page(0, query).unwrap().nodes[0].key, key);
        }
        // Key filters see the member key as well as keys inside its value.
        r.scope = Scope {
            mode: 2,
            keys: vec!["id-7".into()],
        };
        r.search("7").unwrap();
        r.wait().unwrap();
        assert_eq!(r.count(), 0);
        r.scope.keys = vec!["n".into()];
        r.search("1498").unwrap();
        r.wait().unwrap();
        assert_eq!(r.count(), 1);
    }

    #[test]
    fn object_members_cross_view_edges() {
        // Uneven sizes place view edges inside keys, separators and values.
        let mut input = String::from("{");
        for i in 0..2500 {
            input.push_str(&format!(
                "\"{i}-{}\" \n:  \"{}\",",
                "k".repeat(i % 97),
                "v".repeat(5000 + i % 13)
            ));
        }
        input.push_str("\"last\":1}");
        let (_, r) = Records::open(input, false).unwrap();
        let r = r.unwrap();
        assert_eq!(r.count(), 2501);
        for at in [0, 700, 1650, 2400] {
            let page = r.page(at, "").unwrap();
            assert!(page.nodes[0].key.starts_with(&format!("\"{at}-")));
        }
        assert_eq!(r.page(2500, "").unwrap().nodes[0].key, "\"last\"");
    }

    #[test]
    fn object_errors_and_wrapped_arrays() {
        let prefix = format!("{{{}{}", " ".repeat(1 << 20), "\"a\":1,".repeat(1024));
        for tail in [
            "}",
            "\"b\" 1}",
            "b:1}",
            "\"b\":}",
            "\"b\":1]",
            "\"b\":1} 2",
            "\"b\":1",
        ] {
            assert!(
                Records::open(format!("{prefix}{tail}"), false).is_err(),
                "{tail}"
            );
        }
        assert!(Records::open(format!("{prefix}\"b\":1}}\n"), false).is_ok());
        // Too few records for a window: keep the complete tree.
        let few = format!("{{\"items\":[0,\"{}\"]}}", "x".repeat(1 << 20));
        let (tree, r) = Records::open(few, false).unwrap();
        assert!(r.is_none());
        assert_eq!(tree.nodes.len(), 4);
    }

    #[test]
    fn wrapped_arrays_index_items_between_other_members() {
        let items = |tag: &str, n: usize| {
            (0..n)
                .map(|i| format!("{{\"{tag}\":{i},\"pad\":\"{}\"}}", "p".repeat(600)))
                .collect::<Vec<_>>()
                .join(" ,\n")
        };
        // Two large arrays, one below another object, with small members around them.
        let input = format!(
            "{{\"version\":7, \"items\" : [{}], \"data\":{{\"next\":null,\"rows\":[{}],\"more\":[]}},\"total\":9}}",
            items("a", 9000),
            items("b", 3000)
        );
        let full = Tree::parse(&input, false).unwrap();
        let (first, r) = Records::open(input.clone(), false).unwrap();
        let mut r = r.unwrap();
        assert_eq!(r.count(), 1 + 9000 + 1 + 3000 + 1 + 1);
        assert_eq!(first.nodes[1].key, "\"items\"");
        assert!(first.nodes[1].partial);
        assert_eq!(first.nodes[1].end, first.nodes.len());

        // Every record keeps the path and value it has in the complete tree.
        let mut expected = std::collections::HashMap::new();
        for id in 1..full.nodes.len() {
            expected.insert(full.path(id), full.nodes[id].value.clone());
        }
        let mut seen = std::collections::HashSet::new();
        let mut at = 0;
        while at < r.count() {
            let page = r.page(at, "").unwrap();
            assert_eq!(page.records.len(), r.limit.min(r.count() - at));
            for (id, n) in page.nodes.iter().enumerate() {
                let path = page.path(id);
                if !n.partial {
                    assert_eq!(expected[&path], n.value, "{path}");
                }
                seen.insert(path);
            }
            at += r.limit;
        }
        assert_eq!(seen.len(), expected.len());

        let (range, raw) = r.record(9002, "").unwrap();
        assert!(raw.starts_with("{\"b\":0,"));
        assert_eq!(&input[range.start as usize..range.end as usize], raw);

        // Index checkpoints inside a container resume there, and names match once.
        for (query, count, path) in [
            ("8999", 1, "$.items[8999]"),
            ("rows", 1, "$.data.rows"),
            ("total", 1, "$.total"),
            ("absent", 0, ""),
        ] {
            r.search(query).unwrap();
            r.wait().unwrap();
            assert_eq!(r.count(), count, "{query}");
            let page = r.page(0, query).unwrap();
            assert_eq!(
                page.hits.first().map_or(String::new(), |i| page.path(*i)),
                path
            );
        }
        r.scope = Scope {
            mode: 2,
            keys: vec!["b".into()],
        };
        r.search("2999").unwrap();
        r.wait().unwrap();
        assert_eq!(r.count(), 1);
    }

    #[test]
    fn wrapped_arrays_report_broken_endings() {
        let body = format!(
            "{{\"items\":[{}0",
            format!("\"{}\",", "x".repeat(1000)).repeat(1500)
        );
        assert!(
            Records::open(format!("{body}]}}"), false)
                .unwrap()
                .1
                .is_some()
        );
        for tail in ["", "]", "}", "]]", "]}}", "] 1}", ",]}", "],}", "],\"a\"}"] {
            assert!(
                Records::open(format!("{body}{tail}"), false).is_err(),
                "{tail}"
            );
        }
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
