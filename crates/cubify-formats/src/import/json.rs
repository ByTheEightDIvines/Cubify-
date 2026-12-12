use crate::bytes::FormatError;

#[derive(Debug, Clone, PartialEq)]
pub enum Json {
    Null,
    Bool(bool),
    Num(f64),
    Str(String),
    Arr(Vec<Json>),
    Obj(Vec<(String, Json)>),
}

impl Json {
    pub fn get(&self, k: &str) -> Option<&Json> {
        match self {
            Json::Obj(v) => v.iter().find(|(n, _)| n == k).map(|(_, x)| x),
            _ => None,
        }
    }
    pub fn at(&self, i: usize) -> Option<&Json> {
        match self {
            Json::Arr(v) => v.get(i),
            _ => None,
        }
    }
    pub fn arr(&self) -> &[Json] {
        match self {
            Json::Arr(v) => v,
            _ => &[],
        }
    }
    pub fn num(&self) -> Option<f64> {
        match self {
            Json::Num(n) => Some(*n),
            _ => None,
        }
    }
    pub fn str(&self) -> Option<&str> {
        match self {
            Json::Str(s) => Some(s),
            _ => None,
        }
    }
    pub fn bool(&self) -> Option<bool> {
        match self {
            Json::Bool(b) => Some(*b),
            _ => None,
        }
    }
    pub fn n(&self, k: &str) -> Option<f64> {
        self.get(k).and_then(|v| v.num())
    }
    pub fn u(&self, k: &str) -> Option<usize> {
        self.n(k).filter(|x| *x >= 0.0).map(|x| x as usize)
    }
    pub fn nums(&self, k: &str) -> Vec<f64> {
        self.get(k).map(|a| a.arr().iter().filter_map(|x| x.num()).collect()).unwrap_or_default()
    }
}

pub fn parse(s: &str) -> Result<Json, FormatError> {
    let b = s.as_bytes();
    let mut p = 0;
    let v = value(b, &mut p, 0)?;
    ws(b, &mut p);
    if p != b.len() {
        return Err(FormatError(format!("JSON: unexpected text at {p}")));
    }
    Ok(v)
}

fn ws(b: &[u8], p: &mut usize) {
    while *p < b.len() && matches!(b[*p], b' ' | b'\n' | b'\r' | b'\t') {
        *p += 1;
    }
}

fn bad<T>(p: usize, what: &str) -> Result<T, FormatError> {
    Err(FormatError(format!("JSON: {what} at {p}")))
}

fn value(b: &[u8], p: &mut usize, depth: usize) -> Result<Json, FormatError> {
    if depth > 200 {
        return bad(*p, "nested too deep");
    }
    ws(b, p);
    match b.get(*p) {
        Some(b'{') => {
            *p += 1;
            let mut v = Vec::new();
            ws(b, p);
            if b.get(*p) == Some(&b'}') {
                *p += 1;
                return Ok(Json::Obj(v));
            }
            loop {
                ws(b, p);
                let k = string(b, p)?;
                ws(b, p);
                if b.get(*p) != Some(&b':') {
                    return bad(*p, "expected ':'");
                }
                *p += 1;
                v.push((k, value(b, p, depth + 1)?));
                ws(b, p);
                match b.get(*p) {
                    Some(b',') => *p += 1,
                    Some(b'}') => {
                        *p += 1;
                        return Ok(Json::Obj(v));
                    }
                    _ => return bad(*p, "expected ',' or '}'"),
                }
            }
        }
        Some(b'[') => {
            *p += 1;
            let mut v = Vec::new();
            ws(b, p);
            if b.get(*p) == Some(&b']') {
                *p += 1;
                return Ok(Json::Arr(v));
            }
            loop {
                v.push(value(b, p, depth + 1)?);
                ws(b, p);
                match b.get(*p) {
                    Some(b',') => *p += 1,
                    Some(b']') => {
                        *p += 1;
                        return Ok(Json::Arr(v));
                    }
                    _ => return bad(*p, "expected ',' or ']'"),
                }
            }
        }
        Some(b'"') => Ok(Json::Str(string(b, p)?)),
        Some(b't') if b[*p..].starts_with(b"true") => {
            *p += 4;
            Ok(Json::Bool(true))
        }
        Some(b'f') if b[*p..].starts_with(b"false") => {
            *p += 5;
            Ok(Json::Bool(false))
        }
        Some(b'n') if b[*p..].starts_with(b"null") => {
            *p += 4;
            Ok(Json::Null)
        }
        Some(c) if *c == b'-' || c.is_ascii_digit() => {
            let s = *p;
            while *p < b.len() && matches!(b[*p], b'-' | b'+' | b'.' | b'e' | b'E' | b'0'..=b'9') {
                *p += 1;
            }
            std::str::from_utf8(&b[s..*p]).ok().and_then(|t| t.parse::<f64>().ok()).map(Json::Num).ok_or_else(|| FormatError(format!("JSON: bad number at {s}")))
        }
        _ => bad(*p, "unexpected character"),
    }
}

fn string(b: &[u8], p: &mut usize) -> Result<String, FormatError> {
    if b.get(*p) != Some(&b'"') {
        return bad(*p, "expected a string");
    }
    *p += 1;
    let mut out: Vec<u8> = Vec::new();
    while let Some(&c) = b.get(*p) {
        *p += 1;
        match c {
            b'"' => return String::from_utf8(out).map_err(|_| FormatError("JSON: bad UTF-8".into())),
            b'\\' => {
                let e = *b.get(*p).ok_or_else(|| FormatError("JSON: cut short".into()))?;
                *p += 1;
                match e {
                    b'n' => out.push(b'\n'),
                    b't' => out.push(b'\t'),
                    b'r' => out.push(b'\r'),
                    b'b' => out.push(8),
                    b'f' => out.push(12),
                    b'u' => {
                        let hex = b.get(*p..*p + 4).and_then(|h| std::str::from_utf8(h).ok()).and_then(|h| u32::from_str_radix(h, 16).ok());
                        *p += 4;
                        let mut ch = hex.unwrap_or(0xFFFD);
                        if (0xD800..0xDC00).contains(&ch) && b.get(*p..*p + 2) == Some(b"\\u") {
                            if let Some(lo) = b.get(*p + 2..*p + 6).and_then(|h| std::str::from_utf8(h).ok()).and_then(|h| u32::from_str_radix(h, 16).ok()) {
                                *p += 6;
                                ch = 0x10000 + ((ch - 0xD800) << 10) + (lo.wrapping_sub(0xDC00) & 0x3FF);
                            }
                        }
                        let mut buf = [0u8; 4];
                        out.extend_from_slice(char::from_u32(ch).unwrap_or('\u{FFFD}').encode_utf8(&mut buf).as_bytes());
                    }
                    other => out.push(other),
                }
            }
            _ => out.push(c),
        }
    }
    bad(*p, "string cut short")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_gltf_like_json() {
        let j = parse(r#"{"a": [1, 2.5, -3e2], "b": {"c": "x\"yé"}, "t": true, "n": null}"#).unwrap();
        assert_eq!(j.nums("a"), vec![1.0, 2.5, -300.0]);
        assert_eq!(j.get("b").and_then(|b| b.get("c")).and_then(|c| c.str()), Some("x\"yé"));
        assert_eq!(j.get("t").and_then(|t| t.bool()), Some(true));
        assert!(parse("{").is_err());
    }
}
