//! Conditions that decide which records are shown and saved.
use serde::de::{Deserializer, IgnoredAny, MapAccess, Visitor};
use serde_json::Value;
use std::{borrow::Cow, cmp::Ordering};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Op {
    Is,
    IsNot,
    Contains,
    Greater,
    Less,
    Exists,
    Missing,
}
impl Op {
    pub const ALL: [Op; 7] = [
        Op::Is,
        Op::IsNot,
        Op::Contains,
        Op::Greater,
        Op::Less,
        Op::Exists,
        Op::Missing,
    ];
    pub fn name(self) -> &'static str {
        match self {
            Op::Is => "is",
            Op::IsNot => "is not",
            Op::Contains => "contains",
            Op::Greater => "greater than",
            Op::Less => "less than",
            Op::Exists => "exists",
            Op::Missing => "is missing",
        }
    }
    pub fn needs_value(self) -> bool {
        !matches!(self, Op::Exists | Op::Missing)
    }
}
/// Read typed text as a JSON scalar when it is one, and as plain text otherwise.
/// Quotes make `"5"` text.
pub fn operand(text: &str) -> Value {
    let text = text.trim();
    match serde_json::from_str::<Value>(text) {
        Ok(v) if !v.is_array() && !v.is_object() => v,
        _ => Value::String(text.to_owned()),
    }
}
pub fn kind(v: &Value) -> &'static str {
    match v {
        Value::Null => "null",
        Value::Bool(_) => "true/false",
        Value::Number(_) => "number",
        Value::String(_) => "text",
        Value::Array(_) => "array",
        Value::Object(_) => "object",
    }
}
#[derive(Clone, Debug, PartialEq)]
pub struct Condition {
    /// Dotted keys from the record, or empty for the record itself.
    pub field: String,
    pub op: Op,
    value: Value,
    lower: String,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Filter {
    pub any: bool,
    pub conditions: Vec<Condition>,
}

/// Compare JSON numbers by their digits, so long numbers never lose precision.
fn compare(a: &str, b: &str) -> Ordering {
    // Most numbers are short integers. A leading plus never occurs in JSON.
    if a.len() < 19
        && b.len() < 19
        && let (Ok(a), Ok(b)) = (a.parse::<i64>(), b.parse::<i64>())
    {
        return a.cmp(&b);
    }
    // Sign, significant digits and the power of ten of the first digit.
    fn parts(s: &str) -> (bool, Vec<u8>, i64) {
        let (negative, s) = match s.strip_prefix('-') {
            Some(s) => (true, s),
            None => (false, s),
        };
        let (mantissa, exponent) = s.split_once(['e', 'E']).unwrap_or((s, "0"));
        let exponent = exponent
            .parse::<i64>()
            .unwrap_or(if exponent.starts_with('-') {
                i64::MIN / 4
            } else {
                i64::MAX / 4
            });
        let exponent = exponent.clamp(i64::MIN / 4, i64::MAX / 4);
        let (whole, fraction) = mantissa.split_once('.').unwrap_or((mantissa, ""));
        let digits = whole.bytes().chain(fraction.bytes()).collect::<Vec<_>>();
        let zeros = digits.iter().take_while(|d| **d == b'0').count();
        let mut digits = digits[zeros..].to_vec();
        while digits.last() == Some(&b'0') {
            digits.pop();
        }
        let power = exponent + whole.len() as i64 - zeros as i64;
        (negative && !digits.is_empty(), digits, power)
    }
    let (a_negative, a, a_power) = parts(a);
    let (b_negative, b, b_power) = parts(b);
    let size = match (a.is_empty(), b.is_empty()) {
        (true, true) => return Ordering::Equal,
        (true, false) => Ordering::Less,
        (false, true) => Ordering::Greater,
        _ => a_power.cmp(&b_power).then_with(|| a.cmp(&b)),
    };
    match (a_negative, b_negative) {
        (true, false) => Ordering::Less,
        (false, true) => Ordering::Greater,
        (true, true) => size.reverse(),
        _ => size,
    }
}
fn order(a: &Value, b: &Value) -> Option<Ordering> {
    match (a, b) {
        (Value::Number(a), Value::Number(b)) => Some(compare(a.as_str(), b.as_str())),
        (Value::String(a), Value::String(b)) => Some(a.cmp(b)),
        (Value::Bool(a), Value::Bool(b)) if a == b => Some(Ordering::Equal),
        (Value::Null, Value::Null) => Some(Ordering::Equal),
        _ => None,
    }
}
fn leaf<'a>(v: &'a Value, f: &mut dyn FnMut(&'a Value)) {
    f(v);
    if let Value::Array(items) = v {
        for item in items {
            leaf(item, f)
        }
    }
}
/// Visit every value a field names. Arrays along the way stand for each of their items.
fn visit<'a>(v: &'a Value, field: &str, f: &mut dyn FnMut(&'a Value)) {
    if field.is_empty() {
        return leaf(v, f);
    }
    match v {
        Value::Array(items) => {
            for item in items {
                visit(item, field, f)
            }
        }
        Value::Object(map) => {
            // A key may contain dots itself, so try every way to split the name.
            if let Some(v) = map.get(field) {
                leaf(v, f)
            }
            for (i, _) in field.match_indices('.') {
                if let Some(v) = map.get(&field[..i]) {
                    visit(v, &field[i + 1..], f)
                }
            }
        }
        _ => (),
    }
}
/// The single value a field names, for one spreadsheet cell.
pub fn cell<'a>(v: &'a Value, field: &str) -> Option<&'a Value> {
    if field.is_empty() {
        return Some(v);
    }
    let map = v.as_object()?;
    map.get(field).or_else(|| {
        field
            .rmatch_indices('.')
            .find_map(|(i, _)| cell(map.get(&field[..i])?, &field[i + 1..]))
    })
}
impl Condition {
    pub fn new(field: &str, op: Op, text: &str) -> Self {
        let value = operand(text);
        let lower = match &value {
            Value::String(s) => s.to_lowercase(),
            v => v.to_string().to_lowercase(),
        };
        Self {
            field: field.trim().to_owned(),
            op,
            value,
            lower,
        }
    }
    /// Whether one value named by the field satisfies the comparison.
    pub fn accepts(&self, v: &Value) -> bool {
        match self.op {
            Op::Is => order(v, &self.value) == Some(Ordering::Equal),
            Op::IsNot => {
                !v.is_array() && !v.is_object() && order(v, &self.value) != Some(Ordering::Equal)
            }
            Op::Greater => order(v, &self.value) == Some(Ordering::Greater),
            Op::Less => order(v, &self.value) == Some(Ordering::Less),
            Op::Contains => match v {
                Value::String(s) => s.to_lowercase().contains(&self.lower),
                Value::Number(_) | Value::Bool(_) => {
                    v.to_string().to_lowercase().contains(&self.lower)
                }
                _ => false,
            },
            Op::Exists => true,
            Op::Missing => false,
        }
    }
    pub fn matches(&self, record: &Value) -> bool {
        let mut found = false;
        let mut accepted = false;
        let mut refused = false;
        visit(record, &self.field, &mut |v| {
            found = true;
            if self.accepts(v) {
                accepted = true
            } else if !v.is_array() && !v.is_object() {
                refused = true
            }
        });
        match self.op {
            Op::Missing => !found && record.is_object(),
            // One equal item is enough to rule a list out.
            Op::IsNot => accepted && !refused,
            _ => accepted,
        }
    }
    /// Cheap proof from the source text that a record cannot match.
    fn ruled_out(&self, raw: &str) -> bool {
        if self.op == Op::Missing {
            return false;
        }
        let last = self.field.rsplit('.').next().unwrap_or_default();
        if !raw.contains(last) {
            return true;
        }
        match (&self.value, self.op) {
            (Value::String(s), Op::Is) => !raw.contains(s.as_str()),
            (Value::Bool(_) | Value::Null, Op::Is) => !raw.contains(&self.lower),
            _ => false,
        }
    }
}
impl Filter {
    pub fn matches(&self, record: &Value) -> bool {
        if self.any {
            self.conditions.iter().any(|c| c.matches(record))
        } else {
            self.conditions.iter().all(|c| c.matches(record))
        }
    }
    /// Check one record's source. Unreadable records never match.
    pub fn accepts(&self, raw: &str) -> bool {
        // Escapes can hide text the conditions name.
        if !raw.contains('\\') {
            let out = |c: &Condition| c.ruled_out(raw);
            if if self.any {
                self.conditions.iter().all(out)
            } else {
                self.conditions.iter().any(out)
            } {
                return false;
            }
        }
        self.read(raw).is_ok_and(|v| self.matches(&v))
    }
    /// Parse a record, keeping only the members the conditions name.
    fn read(&self, raw: &str) -> Result<Value, serde_json::Error> {
        struct Members<'a>(&'a [Condition]);
        impl<'de> Visitor<'de> for Members<'_> {
            type Value = Value;
            fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
                f.write_str("an object")
            }
            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Value, A::Error> {
                let mut kept = serde_json::Map::new();
                while let Some(key) = map.next_key::<Cow<str>>()? {
                    let named = self.0.iter().any(|c| {
                        c.field
                            .strip_prefix(key.as_ref())
                            .is_some_and(|rest| rest.is_empty() || rest.starts_with('.'))
                    });
                    if named {
                        kept.insert(key.into_owned(), map.next_value()?);
                    } else {
                        map.next_value::<IgnoredAny>()?;
                    }
                }
                Ok(Value::Object(kept))
            }
        }
        if !raw.trim_start().starts_with('{') || self.conditions.iter().any(|c| c.field.is_empty())
        {
            return serde_json::from_str(raw);
        }
        let mut source = serde_json::Deserializer::from_str(raw);
        let record = source.deserialize_map(Members(&self.conditions))?;
        source.end()?;
        Ok(record)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn check(field: &str, op: Op, text: &str, record: &str) -> bool {
        let filter = Filter {
            any: false,
            conditions: vec![Condition::new(field, op, text)],
        };
        let fast = filter.accepts(record);
        assert_eq!(fast, filter.matches(&serde_json::from_str(record).unwrap()));
        fast
    }
    #[test]
    fn numbers_compare_exactly() {
        for (a, b, want) in [
            ("1", "1.0", Ordering::Equal),
            ("100", "1e2", Ordering::Equal),
            ("0.001", "1E-3", Ordering::Equal),
            ("-0", "0.0", Ordering::Equal),
            ("9007199254740993", "9007199254740992", Ordering::Greater),
            ("-2", "-10", Ordering::Greater),
            ("-1", "0", Ordering::Less),
            ("0.5", "0.49999999999999999999", Ordering::Greater),
            ("1e999999999999999999999", "1e400", Ordering::Greater),
            ("1e-999999999999999999999", "0", Ordering::Greater),
            ("12", "1.2", Ordering::Greater),
        ] {
            assert_eq!(compare(a, b), want, "{a} {b}");
            assert_eq!(compare(b, a), want.reverse(), "{b} {a}");
        }
    }
    #[test]
    fn comparisons_respect_types() {
        let r = r#"{"n":5,"t":"5","on":false,"none":null,"name":"\u00c9mile","when":"2026-12-25","price":1.10}"#;
        assert!(check("n", Op::Is, "5.0", r));
        assert!(!check("t", Op::Is, "5", r));
        assert!(check("t", Op::Is, "\"5\"", r));
        assert!(check("on", Op::Is, "false", r));
        assert!(check("none", Op::Is, "null", r));
        assert!(check("name", Op::Is, "Émile", r));
        assert!(!check("name", Op::Is, "émile", r));
        assert!(check("name", Op::Contains, "éMI", r));
        assert!(check("price", Op::Contains, "1.1", r));
        assert!(check("n", Op::Greater, "4.9", r));
        assert!(!check("t", Op::Greater, "4", r));
        assert!(check("when", Op::Less, "2027-01-01", r));
        assert!(check("n", Op::IsNot, "6", r));
        assert!(check("n", Op::IsNot, "\"5\"", r));
        assert!(!check("n", Op::IsNot, "5", r));
    }
    #[test]
    fn missing_fields_only_match_is_missing() {
        let r = r#"{"a":{"b":null}}"#;
        for op in Op::ALL {
            assert_eq!(check("gone", op, "x", r), op == Op::Missing, "{op:?}");
        }
        assert!(check("a.b", Op::Exists, "", r));
        assert!(check("a.c", Op::Missing, "", r));
        assert!(!check("a", Op::Missing, "", r));
        // A bare value has no fields to miss.
        assert!(!check("a", Op::Missing, "", "7"));
        assert!(check("", Op::Is, "7", "7"));
    }
    #[test]
    fn nested_dotted_and_listed_fields() {
        let r = r#"{"a.b":{"c":1},"a":{"b":{"c":2}},"tags":["x","y"],"items":[{"id":3},{"id":4}]}"#;
        assert!(check("a.b.c", Op::Is, "1", r));
        assert!(check("a.b.c", Op::Is, "2", r));
        assert!(check("tags", Op::Is, "y", r));
        assert!(!check("tags", Op::IsNot, "y", r));
        assert!(check("tags", Op::IsNot, "z", r));
        assert!(check("items.id", Op::Greater, "3", r));
        let v = serde_json::from_str(r).unwrap();
        assert_eq!(cell(&v, "a.b.c").unwrap(), &operand("1"));
        assert!(cell(&v, "items.id").is_none());
    }
    #[test]
    fn all_and_any() {
        let conditions = vec![
            Condition::new("a", Op::Is, "1"),
            Condition::new("b", Op::Is, "x"),
        ];
        let mut f = Filter {
            any: false,
            conditions,
        };
        assert!(f.accepts(r#"{"a":1,"b":"x"}"#));
        assert!(!f.accepts(r#"{"a":1,"b":"z"}"#));
        assert!(!f.accepts("{\"a\":1,\"b\":\"x\""));
        f.any = true;
        assert!(f.accepts(r#"{"b":"x"}"#));
        assert!(!f.accepts(r#"{"b":"z"}"#));
    }
}
