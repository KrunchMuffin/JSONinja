//! Index source spans without building a DOM for every record.
use crate::tree::Tree;
use serde::de::{Deserializer, SeqAccess, Visitor};
use serde_json::value::RawValue;
use std::fmt;
use std::ops::Range;
pub const PAGE: usize = 256;

pub struct Records {
    source: String,
    spans: Vec<Range<usize>>,
    lines: Vec<usize>,
    hits: Option<Vec<usize>>,
    pub start: usize,
}

struct ArrayIndex(usize);
impl<'de> Visitor<'de> for ArrayIndex {
    type Value = Vec<Range<usize>>;
    fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str("a JSON array")
    }
    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
        let mut spans = Vec::new();
        while let Some(raw) = seq.next_element::<&'de RawValue>()? {
            // RawValue borrows directly from the immutable input passed to from_str.
            let start = raw.get().as_ptr() as usize - self.0;
            spans.push(start..start + raw.get().len());
        }
        Ok(spans)
    }
}
impl Records {
    pub fn open(source: String, lines: bool) -> Result<(Tree, Option<Self>), String> {
        let input = source.trim_start_matches('\u{feff}');
        if source.len() < 1024 * 1024 || (!lines && !input.trim_start().starts_with('[')) {
            return Tree::parse(input, lines).map(|t| (t, None));
        }
        let base = source.as_ptr() as usize;
        let mut line_numbers = Vec::new();
        let spans = if lines {
            let mut spans = Vec::new();
            for (i, line) in input.lines().enumerate() {
                if line.trim().is_empty() {
                    continue;
                }
                serde_json::from_str::<&RawValue>(line)
                    .map_err(|e| format!("Record on line {}: {e}", i + 1))?;
                let start = line.as_ptr() as usize - base;
                spans.push(start..start + line.len());
                line_numbers.push(i + 1);
            }
            spans
        } else {
            let mut de = serde_json::Deserializer::from_str(input);
            let spans = de
                .deserialize_seq(ArrayIndex(base))
                .map_err(|e| e.to_string())?;
            de.end().map_err(|e| e.to_string())?;
            spans
        };
        if spans.len() <= PAGE {
            return Tree::parse(input, lines).map(|t| (t, None));
        }
        let records = Self {
            source,
            spans,
            lines: line_numbers,
            hits: None,
            start: 0,
        };
        Ok((records.page(0, "")?, Some(records)))
    }
    pub fn count(&self) -> usize {
        self.hits.as_ref().map_or(self.spans.len(), Vec::len)
    }
    fn label(&self, id: usize) -> String {
        if self.lines.is_empty() {
            format!("[{id}]")
        } else {
            format!("Line {}", self.lines[id])
        }
    }
    fn append(&self, id: usize, t: &mut Tree) -> Result<(), String> {
        let key = self.label(id);
        let v = serde_json::from_str(&self.source[self.spans[id].clone()])
            .map_err(|e| format!("{key}: {e}"))?;
        t.push(key, v, None, 0);
        Ok(())
    }
    pub fn page(&self, start: usize, q: &str) -> Result<Tree, String> {
        let mut t = Tree::default();
        for i in start..(start + PAGE).min(self.count()) {
            self.append(self.hits.as_ref().map_or(i, |h| h[i]), &mut t)?;
        }
        t.filter(q);
        Ok(t)
    }
    pub fn search(&mut self, q: &str) -> Result<Tree, String> {
        let hits = if q.is_empty() {
            None
        } else {
            let mut ids = Vec::new();
            let needle = q.to_lowercase();
            let mut candidate = Tree::default();
            for (id, span) in self.spans.iter().enumerate() {
                let raw = &self.source[span.clone()];
                // Escapes and container counts can match only after decoding.
                if !raw.contains('\\')
                    && !needle.contains(['[', '{', ']', '}'])
                    && !needle.chars().all(|c| c.is_ascii_digit() || c == ' ')
                    && !raw.to_lowercase().contains(&needle)
                    && !self.label(id).to_lowercase().contains(&needle)
                {
                    continue;
                }
                candidate.nodes.clear();
                self.append(id, &mut candidate)?;
                candidate.filter(q);
                if !candidate.visible.is_empty() {
                    ids.push(id)
                }
            }
            Some(ids)
        };
        let old = std::mem::replace(&mut self.hits, hits);
        match self.page(0, q) {
            Ok(t) => {
                self.start = 0;
                Ok(t)
            }
            Err(e) => {
                self.hits = old;
                Err(e)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
        let found = r.search("end").unwrap();
        assert_eq!(r.count(), 1);
        assert_eq!(found.nodes[0].key, "[256]");
        assert_eq!(found.visible, [0, 1]);
        assert!(r.search("absent").unwrap().nodes.is_empty());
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
        assert!(
            Records::open(format!("{input}\n["), true)
                .err()
                .unwrap()
                .contains("line 260")
        );
    }
}
