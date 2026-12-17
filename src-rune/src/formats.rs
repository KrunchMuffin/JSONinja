use crate::tree::Tree;
use serde_json::Value;
use std::path::Path;
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Format {
    #[default]
    Json,
    Lines,
    Comments,
    Five,
}
impl Format {
    pub fn label(self) -> &'static str {
        match self {
            Self::Json => "JSON",
            Self::Lines => "JSON Lines",
            Self::Comments => "JSONC",
            Self::Five => "JSON5",
        }
    }
    pub fn named(name: &str) -> Self {
        match Path::new(name)
            .extension()
            .unwrap_or_default()
            .to_string_lossy()
            .to_ascii_lowercase()
            .as_str()
        {
            "jsonl" | "ndjson" => Self::Lines,
            "jsonc" => Self::Comments,
            "json5" => Self::Five,
            _ => Self::Json,
        }
    }
}
pub struct Parsed {
    pub tree: Tree,
    pub format: Format,
    pub warning: Option<String>,
}

fn lines(src: &str) -> Result<Parsed, String> {
    let mut tree = Tree::default();
    let mut bad = 0;
    let mut first = String::new();
    for (i, s) in src.lines().enumerate() {
        if s.trim().is_empty() {
            continue;
        }
        let (key, val) = match serde_json::from_str::<Value>(s) {
            Ok(v) => (format!("Line {}", i + 1), v),
            Err(e) => {
                bad += 1;
                if bad == 1 {
                    first = format!("Line {} · {e}", i + 1)
                }
                (
                    format!("Line {} (unreadable)", i + 1),
                    Value::String(s.into()),
                )
            }
        };
        tree.push(key, val, None, 0);
    }
    if tree.nodes.is_empty() {
        return Err("No records found".into());
    }
    tree.filter("");
    Ok(Parsed {
        tree,
        format: Format::Lines,
        warning: (bad > 0).then(|| format!("{bad} unreadable · {first}")),
    })
}

// Copy tokens instead of serializing a parsed object. This retains duplicate keys,
// string escapes, decimal mantissas and exponents.
fn tokens(s: &str) -> Result<Vec<&str>, String> {
    let mut v = vec![];
    let mut it = s.char_indices().peekable();
    while let Some((i, c)) = it.next() {
        if c.is_whitespace() || c == '\u{feff}' {
            continue;
        }
        if s[i..].starts_with("//") {
            for (_, c) in it.by_ref() {
                if matches!(c, '\n' | '\r' | '\u{2028}' | '\u{2029}') {
                    break;
                }
            }
            continue;
        }
        if s[i..].starts_with("/*") {
            let end = s[i + 2..].find("*/").ok_or("Unclosed block comment")? + i + 4;
            while it.next_if(|(p, _)| *p < end).is_some() {}
            continue;
        }
        if matches!(c, '"' | '\'') {
            let mut closed = false;
            while let Some((_, ch)) = it.next() {
                if ch == '\\' {
                    it.next();
                } else if ch == c {
                    closed = true;
                    break;
                }
            }
            if !closed {
                return Err("Unclosed string".into());
            }
        } else if !"{}[],:".contains(c) {
            while it
                .next_if(|(_, ch)| !ch.is_whitespace() && !"{}[],:/\"'".contains(*ch))
                .is_some()
            {}
        }
        v.push(&s[i..it.peek().map_or(s.len(), |a| a.0)]);
    }
    Ok(v)
}
fn five_token(raw: &str, key: bool, nonfinite: &mut usize) -> Result<String, String> {
    if raw.starts_with(['\'', '"']) {
        if raw.starts_with('"') && serde_json::from_str::<String>(raw).is_ok() {
            return Ok(raw.into());
        }
        return Ok(
            Value::String(json5::from_str::<String>(raw).map_err(|e| e.to_string())?).to_string(),
        );
    }
    if key {
        let name = json5::from_str::<String>(&format!("\"{raw}\"")).map_err(|e| e.to_string())?;
        return Ok(Value::String(name).to_string());
    }
    let sign = if raw.starts_with('-') { "-" } else { "" };
    let raw = raw.trim_start_matches(['+', '-']);
    if matches!(raw, "NaN" | "Infinity") {
        *nonfinite += 1;
        return Ok(format!("\"{sign}{raw}\""));
    }
    if raw.starts_with("0x") || raw.starts_with("0X") {
        let mut digits = vec![0u32];
        for ch in raw[2..].chars() {
            let mut carry = ch.to_digit(16).ok_or("Bad hex digit")?;
            for d in &mut digits {
                let n = *d * 16 + carry;
                *d = n % 10;
                carry = n / 10
            }
            while carry > 0 {
                digits.push(carry % 10);
                carry /= 10
            }
        }
        return Ok(format!(
            "{sign}{}",
            digits.iter().rev().map(u32::to_string).collect::<String>()
        ));
    }
    let (mantissa, exp) = raw.split_at(raw.find(['e', 'E']).unwrap_or(raw.len()));
    let zero = if mantissa.starts_with('.') { "0" } else { "" };
    Ok(format!(
        "{sign}{zero}{}{exp}",
        mantissa.trim_end_matches('.')
    ))
}
fn normalize(src: &str, f: Format, pretty: bool) -> Result<(String, usize), String> {
    if f == Format::Five {
        json5::from_str::<serde::de::IgnoredAny>(src).map_err(|e| e.to_string())?;
    }
    let ts = tokens(src)?;
    let mut out = String::new();
    let mut depth = 0usize;
    let mut previous = "";
    let mut nf = 0;
    let newline = |out: &mut String, depth| {
        if pretty {
            out.push('\n');
            out.push_str(&"  ".repeat(depth))
        }
    };
    for (i, &t) in ts.iter().enumerate() {
        let next = ts.get(i + 1).copied().unwrap_or("");
        match t {
            "{" | "[" => {
                out.push_str(t);
                depth += 1;
                if !matches!(next, "]" | "}") {
                    newline(&mut out, depth)
                }
            }
            "]" | "}" => {
                depth = depth.checked_sub(1).ok_or("Unexpected closing bracket")?;
                if !matches!(previous, "[" | "{") {
                    newline(&mut out, depth)
                }
                out.push_str(t)
            }
            "," => {
                if matches!(next, "}" | "]")
                    && f != Format::Json
                    && !matches!(previous, "," | "[" | "{" | ":")
                {
                    continue;
                }
                out.push(',');
                newline(&mut out, depth)
            }
            ":" => out.push_str(if pretty { ": " } else { ":" }),
            _ => {
                if !matches!(previous, "" | "{" | "[" | "," | ":") {
                    return Err("Missing separator".into());
                }
                if f == Format::Five {
                    out.push_str(&five_token(t, next == ":", &mut nf)?)
                } else {
                    out.push_str(t)
                }
            }
        }
        previous = t;
    }
    serde_json::from_str::<Value>(&out).map_err(|e| e.to_string())?;
    Ok((out, nf))
}
pub fn parse(src: &str, name: &str) -> Result<Parsed, String> {
    let f = Format::named(name);
    if f == Format::Lines {
        return lines(src);
    }
    let plain = Tree::parse(src, false);
    let error = match plain {
        Ok(tree) => {
            return Ok(Parsed {
                tree,
                format: f,
                warning: None,
            });
        }
        Err(e) => e,
    };
    if f == Format::Json
        && src.lines().filter(|l| !l.trim().is_empty()).take(2).count() > 1
        && let Ok(p) = lines(src)
        && p.warning.is_none()
    {
        return Ok(p);
    }
    for kind in [Format::Comments, Format::Five] {
        if f != Format::Json && kind != f {
            continue;
        }
        match normalize(src, kind, false) {
            Ok((text, n)) => {
                return Ok(Parsed {
                    tree: Tree::parse(&text, false)?,
                    format: kind,
                    warning: (n > 0).then(|| format!("{n} non-finite numbers shown as strings")),
                });
            }
            Err(e) if f != Format::Json => return Err(e),
            _ => (),
        }
    }
    Err(error)
}
pub fn reflow(src: &str, kind: Format, pretty: bool) -> Result<String, String> {
    if kind == Format::Lines {
        return Err("JSON Lines must retain one record per line.".into());
    }
    if kind == Format::Json {
        serde_json::from_str::<Value>(src).map_err(|e| e.to_string())?;
    }
    let (result, n) = normalize(src, kind, pretty)?;
    if n != 0 {
        return Err("Plain JSON cannot represent Infinity or NaN.".into());
    }
    Ok(result)
}
pub fn colors(src: &str, palette: &[rune::Color; 8]) -> Vec<rune::Span> {
    let Ok(ts) = tokens(src) else { return vec![] };
    let mut spans = Vec::with_capacity(ts.len().min(5000));
    for (i, t) in ts.iter().take(5000).enumerate() {
        let start = t.as_ptr() as usize - src.as_ptr() as usize;
        let k = if ts.get(i + 1) == Some(&":") {
            0
        } else {
            match t.as_bytes()[0] {
                b'"' | b'\'' => 1,
                b't' | b'f' => 3,
                b'n' => 4,
                b'{' | b'}' => 6,
                b'[' | b']' => 7,
                b',' | b':' => 5,
                _ => 2,
            }
        };
        spans.push(rune::Span::new(start, start + t.len()).color(palette[k]))
    }
    spans
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn lossless() {
        let text = r#"{"a":900719925474099312345,"a":"\u0042","b":1.00e+40}"#;
        let p = reflow(text, Format::Json, true).unwrap();
        assert_eq!(reflow(&p, Format::Json, false).unwrap(), text);
    }
    #[test]
    fn family() {
        let text = r#"{/* hi */'url':'https://example.org', a:0x20, b:+.5,}"#;
        assert_eq!(
            reflow(text, Format::Five, false).unwrap(),
            r#"{"url":"https://example.org","a":32,"b":0.5}"#
        );
        assert_eq!(
            parse("{\"k\":1,//ok\n}", "doc.json").unwrap().format,
            Format::Comments
        );
        assert!(parse("{\"k\":1 2}", "doc.json").is_err());
        assert!(parse("1\nbad\ntrue", "x.jsonl").unwrap().warning.is_some());
        assert!(reflow("[Infinity]", Format::Five, false).is_err());
    }
}
