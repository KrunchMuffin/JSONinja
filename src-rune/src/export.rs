//! Write selected records as JSON, JSON Lines or CSV without holding them in memory.
use crate::{Format, filter::cell, formats::reflow};
use serde::de::{Deserializer, IgnoredAny, MapAccess, Visitor};
use serde_json::Value;
use std::{
    collections::HashSet,
    io::{self, Write},
};

const MAX_FIELDS: usize = 500;

#[derive(Clone, Debug)]
pub enum Kind {
    Json,
    Lines,
    /// One column per field. An empty name stands for the record itself.
    Csv(Vec<String>),
}
impl Kind {
    pub fn extension(&self) -> &'static str {
        match self {
            Kind::Json => "json",
            Kind::Lines => "jsonl",
            Kind::Csv(_) => "csv",
        }
    }
}
/// Top-level fields of the chosen records, in the order they first appear.
#[derive(Default)]
pub struct Fields {
    known: HashSet<String>,
    pub new: Vec<String>,
}
impl Fields {
    pub fn add(&mut self, raw: &str) {
        if self.known.len() >= MAX_FIELDS {
            return;
        }
        if !raw.trim_start().starts_with('{') {
            return self.insert("");
        }
        struct Names<'a>(&'a mut Fields);
        impl<'de> Visitor<'de> for Names<'_> {
            type Value = ();
            fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
                f.write_str("an object")
            }
            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<(), A::Error> {
                while let Some(key) = map.next_key::<std::borrow::Cow<str>>()? {
                    self.0.insert(&key);
                    map.next_value::<IgnoredAny>()?;
                }
                Ok(())
            }
        }
        let _ = serde_json::Deserializer::from_str(raw).deserialize_map(Names(self));
    }
    fn insert(&mut self, name: &str) {
        if self.known.len() < MAX_FIELDS && !self.known.contains(name) {
            self.known.insert(name.to_owned());
            self.new.push(name.to_owned())
        }
    }
}
fn quoted(s: &str) -> String {
    if s.contains([',', '"', '\n', '\r']) || s.starts_with(' ') || s.ends_with(' ') {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_owned()
    }
}
pub struct Sink<W: Write> {
    out: W,
    kind: Kind,
    keyed: bool,
    first: bool,
}
impl<W: Write> Sink<W> {
    /// `keyed` keeps the member names of records that all come from one object.
    pub fn new(mut out: W, kind: Kind, keyed: bool) -> io::Result<Self> {
        match &kind {
            Kind::Json => out.write_all(if keyed { b"{" } else { b"[" })?,
            Kind::Lines => (),
            Kind::Csv(fields) => {
                // Excel needs the mark to read UTF-8.
                out.write_all("\u{feff}".as_bytes())?;
                let names = fields
                    .iter()
                    .map(|f| quoted(if f.is_empty() { "value" } else { f }));
                let names = keyed
                    .then(|| "(key)".to_owned())
                    .into_iter()
                    .chain(names)
                    .collect::<Vec<_>>();
                write!(out, "{}\r\n", names.join(","))?
            }
        }
        Ok(Self {
            out,
            kind,
            keyed,
            first: true,
        })
    }
    /// `key` and `raw` are JSON as written in the source.
    pub fn add(&mut self, key: Option<&str>, raw: &str) -> io::Result<()> {
        let key = key.filter(|_| self.keyed);
        match &self.kind {
            Kind::Json => {
                self.out
                    .write_all(if self.first { b"\n  " } else { b",\n  " })?;
                if let Some(key) = key {
                    write!(self.out, "{key}: ")?
                }
                self.out.write_all(raw.as_bytes())?
            }
            Kind::Lines => {
                let flat;
                let mut line = raw;
                if raw.contains(['\n', '\r']) {
                    flat = reflow(raw, Format::Json, false).map_err(io::Error::other)?;
                    line = &flat
                }
                match key {
                    Some(key) => writeln!(self.out, "{{{key}:{line}}}")?,
                    None => writeln!(self.out, "{line}")?,
                }
            }
            Kind::Csv(fields) => {
                let record: Value = serde_json::from_str(raw).map_err(io::Error::other)?;
                let mut row = Vec::with_capacity(fields.len() + 1);
                if let Some(key) = key {
                    row.push(quoted(
                        &serde_json::from_str::<String>(key).map_err(io::Error::other)?,
                    ))
                }
                for field in fields {
                    row.push(match cell(&record, field) {
                        None | Some(Value::Null) => String::new(),
                        Some(Value::String(s)) => quoted(s),
                        Some(v) => quoted(&v.to_string()),
                    })
                }
                write!(self.out, "{}\r\n", row.join(","))?
            }
        }
        self.first = false;
        Ok(())
    }
    pub fn finish(mut self) -> io::Result<()> {
        if matches!(self.kind, Kind::Json) {
            if !self.first {
                self.out.write_all(b"\n")?
            }
            self.out
                .write_all(if self.keyed { b"}\n" } else { b"]\n" })?
        }
        self.out.flush()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn write(kind: Kind, keyed: bool, records: &[(Option<&str>, &str)]) -> String {
        let mut out = Vec::new();
        let mut sink = Sink::new(&mut out, kind, keyed).unwrap();
        for (key, raw) in records {
            sink.add(*key, raw).unwrap()
        }
        sink.finish().unwrap();
        String::from_utf8(out).unwrap()
    }
    #[test]
    fn formats_keep_values_as_written() {
        let records = [
            (Some("\"k\\u0031\""), "{\"n\":1.10,\n \"s\":\"\\u00e9\"}"),
            (Some("\"b\""), "{\"n\":90071992547409931234}"),
        ];
        assert_eq!(
            write(Kind::Json, false, &records),
            "[\n  {\"n\":1.10,\n \"s\":\"\\u00e9\"},\n  {\"n\":90071992547409931234}\n]\n"
        );
        assert_eq!(
            write(Kind::Lines, true, &records),
            "{\"k\\u0031\":{\"n\":1.10,\"s\":\"\\u00e9\"}}\n{\"b\":{\"n\":90071992547409931234}}\n"
        );
        assert_eq!(write(Kind::Json, true, &[]), "{}\n");
        let keyed = write(Kind::Json, true, &records);
        assert_eq!(
            serde_json::from_str::<Value>(&keyed).unwrap()["k1"]["s"],
            "é"
        );
    }
    #[test]
    fn csv_quotes_and_leaves_gaps() {
        let mut fields = Fields::default();
        let records = [
            (None, r#"{"a":"x, \"y\"","n":1e400}"#),
            (None, r#"{"n":null,"list":[1,"é"],"o":{"p":2}}"#),
            (None, "7"),
        ];
        for (_, raw) in &records {
            fields.add(raw)
        }
        assert_eq!(fields.new, ["a", "n", "list", "o", ""]);
        let mut columns = fields.new;
        columns.push("o.p".into());
        assert_eq!(
            write(Kind::Csv(columns), false, &records),
            "\u{feff}a,n,list,o,value,o.p\r\n\"x, \"\"y\"\"\",1e+400,,,\"{\"\"a\"\":\"\"x, \\\"\"y\\\"\"\"\",\"\"n\"\":1e+400}\",\r\n,,\"[1,\"\"é\"\"]\",\"{\"\"p\"\":2}\",\"{\"\"n\"\":null,\"\"list\"\":[1,\"\"é\"\"],\"\"o\"\":{\"\"p\"\":2}}\",2\r\n,,,,7,\r\n"
        );
    }
}
