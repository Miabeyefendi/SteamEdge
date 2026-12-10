//! Valve's binary KeyValues, the format of the achievement schema.

/// One value. Order is kept: the interface lists achievements in the order of the schema.
#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Object(Vec<(String, Value)>),
    Text(String),
    Int(i64),
    UInt(u64),
    Float(f32),
}

impl Value {
    pub fn get(&self, key: &str) -> Option<&Value> {
        // a repeated key: the last one counts, as in the Electron version
        self.entries().iter().rev().find(|(k, _)| k == key).map(|(_, v)| v)
    }

    pub fn entries(&self) -> &[(String, Value)] {
        match self {
            Value::Object(entries) => entries,
            _ => &[],
        }
    }

    /// Any plain value as text: some games name their achievements "1", "2", and the schema stores those as numbers.
    pub fn text(&self) -> Option<String> {
        match self {
            Value::Object(_) => None,
            Value::Text(s) => Some(s.clone()),
            Value::Int(n) => Some(n.to_string()),
            Value::UInt(n) => Some(n.to_string()),
            Value::Float(n) => Some(n.to_string()),
        }
    }

    pub fn int(&self) -> Option<i64> {
        match self {
            Value::Int(n) => Some(*n),
            Value::UInt(n) => i64::try_from(*n).ok(),
            Value::Text(s) => s.trim().parse().ok(),
            _ => None,
        }
    }
}

// A schema is a handful of levels deep; the limit keeps a broken answer from exhausting the stack.
const MAX_DEPTH: usize = 32;

/// Reads the whole buffer. A cut or unknown part ends the object it is in; what was read before it is kept.
pub fn parse(buf: &[u8]) -> Value {
    Reader { buf, at: 0, broken: false }.object(0)
}

struct Reader<'a> {
    buf: &'a [u8],
    at: usize,
    broken: bool,
}

impl Reader<'_> {
    fn object(&mut self, depth: usize) -> Value {
        let mut entries = Vec::new();
        while !self.broken {
            let Some([kind]) = self.take::<1>() else { break };
            if kind == 8 {
                break;
            }
            let key = self.string();
            match self.value(kind, depth) {
                Some(value) => entries.push((key, value)),
                None => self.broken = true,
            }
        }
        Value::Object(entries)
    }

    fn value(&mut self, kind: u8, depth: usize) -> Option<Value> {
        Some(match kind {
            0 if depth < MAX_DEPTH => self.object(depth + 1),
            1 | 5 => Value::Text(self.string()),
            2 => Value::Int(i32::from_le_bytes(self.take()?).into()),
            3 => Value::Float(f32::from_le_bytes(self.take()?)),
            4 | 6 => Value::UInt(u32::from_le_bytes(self.take()?).into()),
            7 => Value::UInt(u64::from_le_bytes(self.take()?)),
            10 => Value::Int(i64::from_le_bytes(self.take()?)),
            _ => return None,
        })
    }

    fn take<const N: usize>(&mut self) -> Option<[u8; N]> {
        let bytes = self.buf.get(self.at..self.at + N)?.try_into().ok()?;
        self.at += N;
        Some(bytes)
    }

    fn string(&mut self) -> String {
        let rest = &self.buf[self.at.min(self.buf.len())..];
        let len = rest.iter().position(|b| *b == 0).unwrap_or(rest.len());
        self.at += len + 1;
        String::from_utf8_lossy(&rest[..len]).into_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_every_type_in_order() {
        let mut b = vec![0];
        b.extend(b"root\0");
        b.extend(b"\x01name\0Caf\xc3\xa9\0");
        b.extend(b"\x02int\0");
        b.extend((-5i32).to_le_bytes());
        b.extend(b"\x07big\0");
        b.extend(u64::MAX.to_le_bytes());
        b.extend([8, 8]);
        let root = parse(&b);
        let root = root.get("root").unwrap();
        assert_eq!(root.get("name").unwrap().text().unwrap(), "Café");
        assert_eq!(root.get("int").unwrap().int(), Some(-5));
        assert_eq!(root.get("big"), Some(&Value::UInt(u64::MAX)));
        let keys: Vec<_> = root.entries().iter().map(|(k, _)| k.as_str()).collect();
        assert_eq!(keys, ["name", "int", "big"]);
    }

    #[test]
    fn cut_or_unknown_data_never_panics() {
        let mut b = b"\x00a\0\x01k\0v\0\x02n\0".to_vec();
        b.extend(7i32.to_le_bytes());
        b.extend([8, 8]);
        for end in 0..b.len() {
            parse(&b[..end]);
        }
        assert_eq!(parse(b"\x01k\0v\0\x63x\0zzz").get("k").unwrap().text().unwrap(), "v");
        parse(&b"\x00a\0".repeat(10_000));
    }
}
