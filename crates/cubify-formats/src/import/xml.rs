use crate::bytes::FormatError;

#[derive(Debug, Clone, Default)]
pub struct Node {
    pub name: String,
    pub attrs: Vec<(String, String)>,
    pub children: Vec<Node>,
    pub text: String,
}

impl Node {
    pub fn attr(&self, k: &str) -> Option<&str> {
        self.attrs.iter().find(|(n, _)| n == k).map(|(_, v)| v.as_str())
    }
    pub fn child(&self, n: &str) -> Option<&Node> {
        self.children.iter().find(|c| c.name == n)
    }
    pub fn kids<'a>(&'a self, n: &'a str) -> impl Iterator<Item = &'a Node> + 'a {
        self.children.iter().filter(move |c| c.name == n)
    }
    pub fn path(&self, p: &[&str]) -> Option<&Node> {
        p.iter().try_fold(self, |n, k| n.child(k))
    }
    pub fn find_all<'a>(&'a self, n: &str, out: &mut Vec<&'a Node>) {
        for c in &self.children {
            if c.name == n {
                out.push(c);
            }
            c.find_all(n, out);
        }
    }
    pub fn floats(&self) -> Vec<f32> {
        self.text.split_ascii_whitespace().filter_map(|t| t.parse::<f32>().ok()).collect()
    }
    pub fn ints(&self) -> Vec<i64> {
        self.text.split_ascii_whitespace().filter_map(|t| t.parse::<i64>().ok()).collect()
    }
}

pub fn parse(s: &str) -> Result<Node, FormatError> {
    let b = s.as_bytes();
    let mut p = 0;
    let mut root = Node { name: "#document".into(), ..Default::default() };
    let mut stack: Vec<Node> = Vec::new();
    while p < b.len() {
        if b[p] == b'<' {
            if b[p..].starts_with(b"<!--") {
                p = find(b, p, b"-->")? + 3;
            } else if b[p..].starts_with(b"<![CDATA[") {
                let e = find(b, p, b"]]>")?;
                if let Some(top) = stack.last_mut() {
                    top.text.push_str(&String::from_utf8_lossy(&b[p + 9..e]));
                }
                p = e + 3;
            } else if b[p..].starts_with(b"<?") || b[p..].starts_with(b"<!") {
                p = find(b, p, b">")? + 1;
            } else if b[p..].starts_with(b"</") {
                let e = find(b, p, b">")?;
                let node = stack.pop().ok_or_else(|| FormatError("XML: closing tag with nothing open".into()))?;
                match stack.last_mut() {
                    Some(parent) => parent.children.push(node),
                    None => root.children.push(node),
                }
                p = e + 1;
            } else {
                let e = tag_end(b, p)?;
                let inner = &s[p + 1..e];
                let self_close = inner.ends_with('/');
                let inner = inner.trim_end_matches('/');
                let mut it = inner.splitn(2, |c: char| c.is_ascii_whitespace());
                let name = it.next().unwrap_or("").to_string();
                let attrs = attributes(it.next().unwrap_or(""));
                let node = Node { name, attrs, ..Default::default() };
                if self_close {
                    match stack.last_mut() {
                        Some(parent) => parent.children.push(node),
                        None => root.children.push(node),
                    }
                } else {
                    stack.push(node);
                }
                p = e + 1;
            }
        } else {
            let e = b[p..].iter().position(|&c| c == b'<').map(|k| p + k).unwrap_or(b.len());
            if let Some(top) = stack.last_mut() {
                top.text.push_str(&unescape(&s[p..e]));
            }
            p = e;
        }
    }
    while let Some(node) = stack.pop() {
        match stack.last_mut() {
            Some(parent) => parent.children.push(node),
            None => root.children.push(node),
        }
    }
    Ok(root)
}

fn find(b: &[u8], from: usize, pat: &[u8]) -> Result<usize, FormatError> {
    b[from..].windows(pat.len()).position(|w| w == pat).map(|k| from + k).ok_or_else(|| FormatError("XML: cut short".into()))
}

fn tag_end(b: &[u8], from: usize) -> Result<usize, FormatError> {
    let mut q: Option<u8> = None;
    for (k, &c) in b[from..].iter().enumerate() {
        match (q, c) {
            (None, b'"') | (None, b'\'') => q = Some(c),
            (Some(x), y) if x == y => q = None,
            (None, b'>') => return Ok(from + k),
            _ => {}
        }
    }
    Err(FormatError("XML: tag cut short".into()))
}

fn attributes(s: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let b = s.as_bytes();
    let mut p = 0;
    while p < b.len() {
        while p < b.len() && b[p].is_ascii_whitespace() {
            p += 1;
        }
        let ks = p;
        while p < b.len() && b[p] != b'=' && !b[p].is_ascii_whitespace() {
            p += 1;
        }
        let key = s[ks..p].to_string();
        while p < b.len() && (b[p].is_ascii_whitespace() || b[p] == b'=') {
            p += 1;
        }
        if p < b.len() && (b[p] == b'"' || b[p] == b'\'') {
            let q = b[p];
            let vs = p + 1;
            let ve = b[vs..].iter().position(|&c| c == q).map(|k| vs + k).unwrap_or(b.len());
            out.push((key, unescape(&s[vs..ve])));
            p = ve + 1;
        } else if !key.is_empty() {
            out.push((key, String::new()));
        }
    }
    out
}

fn unescape(s: &str) -> String {
    if !s.contains('&') {
        return s.to_string();
    }
    s.replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&apos;", "'").replace("&#32;", " ").replace("&amp;", "&")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_collada_like_xml() {
        let x = parse(r#"<?xml version="1.0"?><!-- c --><COLLADA a='1'><asset><up_axis>Z_UP</up_axis></asset><float_array id="p" count="3">1 2.5 -3</float_array><e/></COLLADA>"#).unwrap();
        let c = x.child("COLLADA").unwrap();
        assert_eq!(c.attr("a"), Some("1"));
        assert_eq!(c.path(&["asset", "up_axis"]).unwrap().text, "Z_UP");
        assert_eq!(c.child("float_array").unwrap().floats(), vec![1.0, 2.5, -3.0]);
        assert!(c.child("e").is_some());
    }
}
