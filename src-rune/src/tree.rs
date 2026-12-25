use serde_json::Value;

#[derive(Clone, Default)]
pub struct Scope {
    pub mode: usize,
    pub keys: Vec<String>,
}
pub struct Node {
    pub key: String,
    pub value: String,
    pub depth: usize,
    pub parent: Option<usize>,
    pub folded: bool,
    pub end: usize,
    /// A container whose children are only those in the current window.
    pub partial: bool,
}

#[derive(Default)]
pub struct Tree {
    pub nodes: Vec<Node>,
    pub visible: Vec<usize>,
    pub hits: Vec<usize>,
    /// Root node of each record in a mapped window.
    pub records: Vec<usize>,
    open: Vec<(u64, usize)>,
    stats: [usize; 6],
}

impl Tree {
    pub fn parse(source: &str, lines: bool) -> Result<Self, String> {
        let source = source.trim_start_matches('\u{feff}');
        let mut tree = Self::default();
        if lines {
            for (i, line) in source.lines().enumerate() {
                if line.trim().is_empty() {
                    continue;
                }
                let value = serde_json::from_str(line)
                    .map_err(|e| format!("Record on line {}: {e}", i + 1))?;
                tree.push(format!("Line {}", i + 1), value, None, 0);
            }
            if tree.nodes.is_empty() {
                return Err("No records found".into());
            }
        } else {
            let value = serde_json::from_str(source).map_err(|e| e.to_string())?;
            tree.push("$".into(), value, None, 0);
        }
        tree.filter("");
        Ok(tree)
    }

    /// Add a mapped record below the containers in `chain`, given as offset, key and kind.
    pub fn record(&mut self, chain: &[(u64, String, bool)], key: String, v: Value) {
        let same = self
            .open
            .iter()
            .zip(chain)
            .take_while(|(a, b)| a.0 == b.0)
            .count();
        self.open.truncate(same);
        for (at, key, object) in &chain[same..] {
            let depth = self.open.len();
            self.stats[0] += 2;
            self.stats[1] += usize::from(*object);
            self.stats[if *object { 2 } else { 3 }] += 1;
            self.stats[5] = self.stats[5].max(depth + 1);
            self.nodes.push(Node {
                key: key.clone(),
                value: if *object { "{ … }" } else { "[ … ]" }.into(),
                depth,
                parent: self.open.last().map(|o| o.1),
                folded: false,
                end: 0,
                partial: true,
            });
            self.open.push((*at, self.nodes.len() - 1));
        }
        self.records.push(self.nodes.len());
        self.push(key, v, self.open.last().map(|o| o.1), self.open.len());
        for (_, id) in &self.open {
            self.nodes[*id].end = self.nodes.len()
        }
    }
    /// The record holding `id`, or the next one when `id` is a container.
    pub fn record_at(&self, id: usize) -> usize {
        if self.nodes.get(id).is_some_and(|n| n.partial) {
            self.records.partition_point(|r| *r < id)
        } else {
            self.records.partition_point(|r| *r <= id).saturating_sub(1)
        }
    }

    // Preorder spans let a collapsed branch skip its entire subtree.
    pub(crate) fn push(&mut self, key: String, v: Value, parent: Option<usize>, depth: usize) {
        let id = self.nodes.len();
        self.stats[0] += 1;
        if v.is_array() || v.is_object() {
            self.stats[5] = self.stats[5].max(depth + 1)
        }
        match &v {
            Value::Array(a) => {
                self.stats[3] += 1;
                self.stats[0] += usize::from(!a.is_empty())
            }
            Value::Object(m) => {
                self.stats[2] += 1;
                self.stats[1] += m.len();
                self.stats[0] += usize::from(!m.is_empty())
            }
            _ => self.stats[4] += 1,
        }
        let value = match &v {
            Value::Object(m) => format!("{{ {} }}", m.len()),
            Value::Array(a) => format!("[ {} ]", a.len()),
            _ => v.to_string(),
        };
        self.nodes.push(Node {
            key,
            value,
            depth,
            parent,
            folded: depth >= 3,
            end: 0,
            partial: false,
        });
        match v {
            Value::Object(m) => {
                for (k, v) in m {
                    self.push(Value::String(k).to_string(), v, Some(id), depth + 1)
                }
            }
            Value::Array(a) => {
                for (i, v) in a.into_iter().enumerate() {
                    self.push(format!("[{i}]"), v, Some(id), depth + 1)
                }
            }
            _ => {}
        }
        self.nodes[id].end = self.nodes.len();
    }

    pub fn summary(&self, window: bool) -> String {
        let [lines, keys, objects, arrays, values, depth] = self.stats;
        let scope = if window { "Window · " } else { "" };
        let quantity = |n, unit| format!("{n} {unit}{}", if n == 1 { "" } else { "s" });
        format!(
            "{scope}{}   ·   {}   ·   {}   ·   {}   ·   {}   ·   depth {depth}",
            quantity(lines, "line"),
            quantity(keys, "key"),
            quantity(objects, "object"),
            quantity(arrays, "array"),
            quantity(values, "value")
        )
    }
    pub fn content(&self, id: usize) -> String {
        let mut out = String::new();
        self.emit(id, &mut out);
        out
    }
    fn emit(&self, id: usize, out: &mut String) {
        let n = &self.nodes[id];
        if !n.value.starts_with(['[', '{']) {
            out.push_str(&n.value);
            return;
        }
        let obj = n.value.starts_with('{');
        out.push(if obj { '{' } else { '[' });
        let mut child = id + 1;
        while child < n.end {
            if child > id + 1 {
                out.push(',')
            }
            if obj {
                out.push_str(&self.nodes[child].key);
                out.push(':')
            }
            self.emit(child, out);
            child = self.nodes[child].end;
        }
        out.push(if obj { '}' } else { ']' });
    }
    pub fn path(&self, mut id: usize) -> String {
        let mut parts = Vec::new();
        while let Some(n) = self.nodes.get(id) {
            if n.key.starts_with('"') {
                let key = serde_json::from_str::<String>(&n.key).unwrap_or_default();
                if key.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_' || c == '$')
                    && key
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '$')
                {
                    parts.push(format!(".{key}"))
                } else {
                    parts.push(format!("[{}]", n.key))
                }
            } else if n.key.starts_with('[') {
                parts.push(n.key.clone())
            } else if let Some(line) = n.key.strip_prefix("Line ") {
                parts.push(format!(
                    "[\"line {}\"]",
                    line.split_whitespace().next().unwrap_or_default()
                ))
            }
            let Some(parent) = n.parent else { break };
            id = parent;
        }
        String::from("$") + &parts.into_iter().rev().collect::<String>()
    }
    fn in_scope(&self, mut i: usize, scope: &Scope) -> bool {
        if scope.keys.is_empty() {
            return true;
        }
        loop {
            let n = &self.nodes[i];
            if n.key.starts_with('"') {
                let key = serde_json::from_str::<String>(&n.key)
                    .unwrap_or_default()
                    .to_lowercase();
                return scope.keys.contains(&key);
            }
            let Some(parent) = n.parent else { return false };
            i = parent;
        }
    }
    pub fn filter(&mut self, q: &str) {
        self.scoped(q, &Scope::default())
    }
    pub fn scoped(&mut self, q: &str, scope: &Scope) {
        self.hits.clear();
        self.visible.clear();
        let q = q.trim().to_lowercase();
        if q.is_empty() {
            let mut i = 0;
            while i < self.nodes.len() {
                self.visible.push(i);
                i = if self.nodes[i].folded {
                    self.nodes[i].end
                } else {
                    i + 1
                };
            }
        } else {
            let mut keep = vec![false; self.nodes.len()];
            for (i, n) in self.nodes.iter().enumerate().rev() {
                let hit = (scope.mode != 2 && n.key.to_lowercase().contains(&q))
                    || (scope.mode != 1
                        && n.value.to_lowercase().contains(&q)
                        && self.in_scope(i, scope));
                if hit {
                    self.hits.push(i)
                }
                if keep[i] || hit {
                    self.visible.push(i);
                    if let Some(p) = n.parent {
                        keep[p] = true;
                    }
                }
            }
            self.visible.reverse();
            self.hits.reverse();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn search_preserves_folds_and_numbers() {
        let mut t = Tree::parse(r#"{"z":[900719925474099312345],"a":true}"#, false).unwrap();
        assert_eq!(t.nodes[2].value, "900719925474099312345");
        t.nodes[1].folded = true;
        t.filter("9007");
        assert_eq!(t.visible, [0, 1, 2]);
        t.filter("");
        assert_eq!(t.visible, [0, 1, 3]);
    }
    #[test]
    fn line_numbers_and_errors() {
        let t = Tree::parse("\u{feff}true\r\n\r\nfalse", true).unwrap();
        assert_eq!(t.nodes[1].key, "Line 3");
        assert!(
            Tree::parse("true\n{", true)
                .err()
                .unwrap()
                .contains("line 2")
        );
        assert!(Tree::parse("{", false).is_err());
    }
}
