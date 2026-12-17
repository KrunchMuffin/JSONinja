use serde_json::Value;

pub struct Node {
    pub key: String,
    pub value: String,
    pub depth: usize,
    pub parent: Option<usize>,
    pub folded: bool,
    pub end: usize,
}

#[derive(Default)]
pub struct Tree {
    pub nodes: Vec<Node>,
    pub visible: Vec<usize>,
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

    // Preorder spans let a collapsed branch skip its entire subtree.
    pub(crate) fn push(&mut self, key: String, v: Value, parent: Option<usize>, depth: usize) {
        let id = self.nodes.len();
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

    pub fn filter(&mut self, q: &str) {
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
                if keep[i]
                    || n.key.to_lowercase().contains(&q)
                    || n.value.to_lowercase().contains(&q)
                {
                    self.visible.push(i);
                    if let Some(p) = n.parent {
                        keep[p] = true;
                    }
                }
            }
            self.visible.reverse();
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
