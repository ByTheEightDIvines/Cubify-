use crate::bytes::{cstr_at, err, slice, u16_at, u32_at, u8_at, FormatError};
use crate::yaz0;

#[derive(Debug, Clone)]
pub struct ArcFile {
    pub path: String,
    pub data: Vec<u8>,
    pub compressed: bool,
    pub offset: usize,
    pub stored_size: usize,
    pub entry: usize,
}

#[derive(Debug, Clone)]
pub struct Archive {
    pub buf: Vec<u8>,
    pub files: Vec<ArcFile>,
}

pub fn is_rarc(d: &[u8]) -> bool {
    d.len() >= 4 && &d[..4] == b"RARC"
}

pub fn read(input: &[u8]) -> Result<Archive, FormatError> {
    let buf = yaz0::decompress_if_needed(input)?;
    if !is_rarc(&buf) {
        return err("not a RARC archive");
    }
    let ih = 0x20usize;
    let data_off = u32_at(&buf, 0x0C)? as usize + 0x20;
    let node_count = u32_at(&buf, ih)? as usize;
    let nodes = u32_at(&buf, ih + 0x4)? as usize + 0x20;
    let entries = u32_at(&buf, ih + 0xC)? as usize + 0x20;
    let strings = u32_at(&buf, ih + 0x14)? as usize + 0x20;

    struct W<'a> {
        buf: &'a [u8],
        nodes: usize,
        entries: usize,
        strings: usize,
        data_off: usize,
        seen: Vec<bool>,
        files: Vec<ArcFile>,
    }
    fn walk(w: &mut W, ni: usize, path: &str) -> Result<(), FormatError> {
        if ni >= w.seen.len() || w.seen[ni] {
            return Ok(());
        }
        w.seen[ni] = true;
        let n = w.nodes + ni * 16;
        let count = u16_at(w.buf, n + 10)? as usize;
        let first = u32_at(w.buf, n + 12)? as usize;
        for k in 0..count {
            let e = w.entries + (first + k) * 20;
            let attr = u8_at(w.buf, e + 4)?;
            let name = cstr_at(w.buf, w.strings + u16_at(w.buf, e + 6)? as usize)?;
            let off = u32_at(w.buf, e + 8)? as usize;
            let size = u32_at(w.buf, e + 12)? as usize;
            if name == "." || name == ".." {
                continue;
            }
            if attr & 2 != 0 {
                walk(w, off, &format!("{path}{name}/"))?;
            } else {
                let raw = slice(w.buf, w.data_off + off, size)?;
                let compressed = yaz0::is_yaz0(raw);
                let data = yaz0::decompress_if_needed(raw)?;
                w.files.push(ArcFile { path: format!("{path}{name}"), data, compressed, offset: w.data_off + off, stored_size: size, entry: e });
            }
        }
        Ok(())
    }
    let mut w = W { buf: &buf, nodes, entries, strings, data_off, seen: vec![false; node_count.max(1)], files: Vec::new() };
    walk(&mut w, 0, "")?;
    let files = w.files;
    Ok(Archive { buf, files })
}

pub fn write(arc: &Archive, replace: &std::collections::HashMap<String, Vec<u8>>) -> Result<Vec<u8>, FormatError> {
    let src = &arc.buf;
    let data_off = u32_at(src, 0x0C)? as usize + 0x20;
    let mut head = slice(src, 0, data_off)?.to_vec();
    let mut files: Vec<&ArcFile> = arc.files.iter().collect();
    files.sort_by_key(|f| f.offset);
    let mut body = Vec::new();
    for f in files {
        let bytes: &[u8] = match replace.get(&f.path) {
            Some(b) => b,
            None => slice(src, f.offset, f.stored_size)?,
        };
        let pos = body.len() as u32;
        head[f.entry + 8..f.entry + 12].copy_from_slice(&pos.to_be_bytes());
        head[f.entry + 12..f.entry + 16].copy_from_slice(&(bytes.len() as u32).to_be_bytes());
        body.extend_from_slice(bytes);
        body.resize(body.len().div_ceil(32) * 32, 0);
    }
    let pos = body.len() as u32;
    head[0x04..0x08].copy_from_slice(&(data_off as u32 + pos).to_be_bytes());
    head[0x10..0x14].copy_from_slice(&pos.to_be_bytes());
    head[0x14..0x18].copy_from_slice(&pos.to_be_bytes());
    head[0x18..0x1C].copy_from_slice(&0u32.to_be_bytes());
    head.extend_from_slice(&body);
    Ok(head)
}

pub fn name_hash(name: &str) -> u16 {
    let mut h: u16 = 0;
    for c in name.bytes() {
        h = (c.to_ascii_lowercase() as u16).wrapping_add(h.wrapping_mul(3));
    }
    h
}

fn node_type(name: &str) -> [u8; 4] {
    let mut t = [b' '; 4];
    for (k, c) in name.bytes().take(4).enumerate() {
        t[k] = c.to_ascii_uppercase();
    }
    t
}

pub fn build(root: &str, files: &[(String, Vec<u8>)]) -> Result<Vec<u8>, FormatError> {
    struct Dir {
        name: String,
        parent: Option<usize>,
        subdirs: Vec<usize>,
        files: Vec<usize>,
    }
    let mut dirs = vec![Dir { name: root.to_string(), parent: None, subdirs: vec![], files: vec![] }];
    let mut seen = std::collections::HashSet::new();
    for (fi, (path, _)) in files.iter().enumerate() {
        let path = path.replace('\\', "/").to_ascii_lowercase();
        let parts: Vec<&str> = path.split('/').collect();
        if parts.iter().any(|p| p.is_empty() || *p == "." || *p == "..") {
            return err(format!("\"{path}\" is not a valid path inside an archive"));
        }
        if !seen.insert(path.clone()) {
            return err(format!("\"{path}\" is in the archive twice"));
        }
        let mut d = 0;
        for part in &parts[..parts.len() - 1] {
            d = match dirs[d].subdirs.iter().copied().find(|&s| dirs[s].name == *part) {
                Some(s) => s,
                None => {
                    dirs.push(Dir { name: part.to_string(), parent: Some(d), subdirs: vec![], files: vec![] });
                    let n = dirs.len() - 1;
                    dirs[d].subdirs.push(n);
                    n
                }
            };
        }
        dirs[d].files.push(fi);
    }
    let mut order = vec![0usize];
    let mut k = 0;
    while k < order.len() {
        let subs = dirs[order[k]].subdirs.clone();
        order.extend(subs);
        k += 1;
    }
    let node_of: std::collections::HashMap<usize, usize> = order.iter().enumerate().map(|(ni, &d)| (d, ni)).collect();
    let mut strings: Vec<u8> = b".\0..\0".to_vec();
    let mut str_off: std::collections::HashMap<String, u32> = std::collections::HashMap::new();
    str_off.insert(".".into(), 0);
    str_off.insert("..".into(), 2);
    let mut intern = |s: &str, strings: &mut Vec<u8>| -> u32 {
        if let Some(&o) = str_off.get(s) {
            return o;
        }
        let o = strings.len() as u32;
        strings.extend_from_slice(s.as_bytes());
        strings.push(0);
        str_off.insert(s.to_string(), o);
        o
    };
    let fname = |fi: usize| files[fi].0.replace('\\', "/").rsplit('/').next().unwrap_or("").to_ascii_lowercase();
    struct Ent {
        id: u16,
        hash: u16,
        flags: u8,
        name: u32,
        off: u32,
        size: u32,
    }
    let mut ents: Vec<Ent> = Vec::new();
    let mut nodes: Vec<([u8; 4], u32, u16, u16, u32)> = Vec::new();
    let mut data: Vec<u8> = Vec::new();
    let mut mram: u32 = 0;
    for (ni, &d) in order.iter().enumerate() {
        let dname = dirs[d].name.clone();
        let first = ents.len() as u32;
        let name_off = intern(&dname, &mut strings);
        for &fi in &dirs[d].files {
            let n = fname(fi);
            let bytes = &files[fi].1;
            let yaz = bytes.len() >= 4 && &bytes[..4] == b"Yaz0";
            let off = data.len() as u32;
            data.extend_from_slice(bytes);
            data.resize(data.len().div_ceil(32) * 32, 0);
            mram += (data.len() as u32) - off;
            let id = ents.len() as u16;
            ents.push(Ent { id, hash: name_hash(&n), flags: if yaz { 0x95 } else { 0x11 }, name: intern(&n, &mut strings), off, size: bytes.len() as u32 });
        }
        for &s in &dirs[d].subdirs {
            let n = dirs[s].name.clone();
            ents.push(Ent { id: 0xFFFF, hash: name_hash(&n), flags: 0x02, name: intern(&n, &mut strings), off: node_of[&s] as u32, size: 0x10 });
        }
        ents.push(Ent { id: 0xFFFF, hash: name_hash("."), flags: 0x02, name: 0, off: ni as u32, size: 0x10 });
        let parent = dirs[d].parent.map(|p| node_of[&p] as u32).unwrap_or(0xFFFF_FFFF);
        ents.push(Ent { id: 0xFFFF, hash: name_hash(".."), flags: 0x02, name: 2, off: parent, size: 0x10 });
        let count = ents.len() as u32 - first;
        let ty = if ni == 0 { *b"ROOT" } else { node_type(&dname) };
        let raw_hash = dname.bytes().fold(0u16, |h, c| (c as u16).wrapping_add(h.wrapping_mul(3)));
        nodes.push((ty, name_off, raw_hash, count as u16, first));
    }
    if ents.len() > 0xFFFF {
        return err("too many files and folders for one archive");
    }
    let align = |v: &mut Vec<u8>| v.resize(v.len().div_ceil(32) * 32, 0);
    let mut info = vec![0u8; 0x20];
    let node_off = info.len();
    for (ty, name, hash, count, first) in &nodes {
        info.extend_from_slice(ty);
        info.extend_from_slice(&name.to_be_bytes());
        info.extend_from_slice(&hash.to_be_bytes());
        info.extend_from_slice(&count.to_be_bytes());
        info.extend_from_slice(&first.to_be_bytes());
    }
    align(&mut info);
    let ent_off = info.len();
    for e in &ents {
        info.extend_from_slice(&e.id.to_be_bytes());
        info.extend_from_slice(&e.hash.to_be_bytes());
        info.push(e.flags);
        info.push(0);
        info.extend_from_slice(&(e.name as u16).to_be_bytes());
        info.extend_from_slice(&e.off.to_be_bytes());
        info.extend_from_slice(&e.size.to_be_bytes());
        info.extend_from_slice(&[0; 4]);
    }
    align(&mut info);
    let str_at = info.len();
    info.extend_from_slice(&strings);
    align(&mut info);
    let str_len = (info.len() - str_at) as u32;
    let put32 = |v: &mut Vec<u8>, o: usize, x: u32| v[o..o + 4].copy_from_slice(&x.to_be_bytes());
    put32(&mut info, 0x00, nodes.len() as u32);
    put32(&mut info, 0x04, node_off as u32);
    put32(&mut info, 0x08, ents.len() as u32);
    put32(&mut info, 0x0C, ent_off as u32);
    put32(&mut info, 0x10, str_len);
    put32(&mut info, 0x14, str_at as u32);
    info[0x18..0x1A].copy_from_slice(&(ents.len() as u16).to_be_bytes());
    info[0x1A] = 1;
    let mut out = vec![0u8; 0x20];
    out[..4].copy_from_slice(b"RARC");
    let total = 0x20 + info.len() + data.len();
    put32(&mut out, 0x04, total as u32);
    put32(&mut out, 0x08, 0x20);
    put32(&mut out, 0x0C, info.len() as u32);
    put32(&mut out, 0x10, data.len() as u32);
    put32(&mut out, 0x14, mram);
    out.extend_from_slice(&info);
    out.extend_from_slice(&data);
    Ok(out)
}

pub fn with_files(arc: &Archive, root: &str, add: &[(String, Vec<u8>)]) -> Result<Vec<u8>, FormatError> {
    let mut files: Vec<(String, Vec<u8>)> = Vec::new();
    for f in &arc.files {
        if add.iter().any(|(p, _)| p.eq_ignore_ascii_case(&f.path)) {
            continue;
        }
        files.push((f.path.clone(), slice(&arc.buf, f.offset, f.stored_size)?.to_vec()));
    }
    files.extend(add.iter().cloned());
    build(root, &files)
}

/// The file's number in the archive: its place in the entry table, which is the number the game's
/// dComIfG_getObjectRes(archive, number) loads (d_resorce.cpp fills mRes[entry index]).
pub fn file_number(arc: &Archive, f: &ArcFile) -> Option<usize> {
    let entries = u32_at(&arc.buf, 0x20 + 0xC).ok()? as usize + 0x20;
    f.entry.checked_sub(entries).map(|o| o / 20)
}

pub fn root_name(arc: &Archive) -> String {
    (|| -> Result<String, FormatError> {
        let nodes = u32_at(&arc.buf, 0x24)? as usize + 0x20;
        let strings = u32_at(&arc.buf, 0x34)? as usize + 0x20;
        cstr_at(&arc.buf, strings + u32_at(&arc.buf, nodes + 4)? as usize)
    })()
    .unwrap_or_else(|_| "archive".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn put32(v: &mut [u8], o: usize, x: u32) {
        v[o..o + 4].copy_from_slice(&x.to_be_bytes());
    }
    fn put16(v: &mut [u8], o: usize, x: u16) {
        v[o..o + 2].copy_from_slice(&x.to_be_bytes());
    }

    fn sample() -> Vec<u8> {
        let mut v = vec![0u8; 0x110];
        v[..4].copy_from_slice(b"RARC");
        put32(&mut v, 0x4, 0x110);
        put32(&mut v, 0x8, 0x20);
        put32(&mut v, 0x0C, 0x100 - 0x20);
        put32(&mut v, 0x20, 2);
        put32(&mut v, 0x24, 0x40 - 0x20);
        put32(&mut v, 0x28, 6);
        put32(&mut v, 0x2C, 0x60 - 0x20);
        put32(&mut v, 0x34, 0xD8 - 0x20);
        let strs = b"root\0.\0..\0a.txt\0sub\0b.bin\0";
        v[0xD8..0xD8 + strs.len()].copy_from_slice(strs);
        put16(&mut v, 0x40 + 10, 4);
        put32(&mut v, 0x40 + 12, 0);
        put16(&mut v, 0x50 + 10, 2);
        put32(&mut v, 0x50 + 12, 4);
        let ents: [(u8, u16, u32, u32); 6] =
            [(1, 10, 0, 3), (2, 16, 1, 0), (2, 5, 0, 0), (2, 7, 0xFFFF_FFFF, 0), (1, 20, 4, 2), (2, 5, 1, 0)];
        for (i, (attr, name, off, size)) in ents.iter().enumerate() {
            let e = 0x60 + i * 20;
            v[e + 4] = *attr;
            put16(&mut v, e + 6, *name);
            put32(&mut v, e + 8, *off);
            put32(&mut v, e + 12, *size);
        }
        v[0x100..0x103].copy_from_slice(b"hi!");
        v[0x104..0x106].copy_from_slice(&[1, 2]);
        v
    }

    #[test]
    fn reads_folders_and_files() {
        let a = read(&sample()).unwrap();
        let names: Vec<&str> = a.files.iter().map(|f| f.path.as_str()).collect();
        assert_eq!(names, ["a.txt", "sub/b.bin"]);
        assert_eq!(a.files[0].data, b"hi!");
        assert_eq!(a.files[1].data, [1, 2]);
        assert!(!a.files[0].compressed);
    }

    #[test]
    fn writes_back_with_a_file_replaced() {
        let a = read(&sample()).unwrap();
        let mut r = std::collections::HashMap::new();
        r.insert("sub/b.bin".to_string(), vec![9u8; 40]);
        let out = write(&a, &r).unwrap();
        let b = read(&out).unwrap();
        assert_eq!(b.files[0].data, b"hi!");
        assert_eq!(b.files[1].data, vec![9u8; 40]);
        assert_eq!(u32::from_be_bytes(out[4..8].try_into().unwrap()) as usize, out.len());
    }

    #[test]
    fn not_an_archive() {
        assert!(read(b"nope nope nope").is_err());
    }

    #[test]
    fn truncated_archive_is_an_error_not_a_panic() {
        let s = sample();
        assert!(read(&s[..0x70]).is_err());
        assert!(read(&s[..0x104]).is_err());
    }

    fn game_find(buf: &[u8], path: &str) -> Option<Vec<u8>> {
        let info = 0x20;
        let nodes = u32_at(buf, info + 4).ok()? as usize + info;
        let ents = u32_at(buf, info + 0xC).ok()? as usize + info;
        let strs = u32_at(buf, info + 0x14).ok()? as usize + info;
        let data = u32_at(buf, 0x0C).ok()? as usize + 0x20;
        let mut node = 0usize;
        let parts: Vec<String> = path.split('/').map(|p| p.to_ascii_lowercase()).collect();
        for (k, part) in parts.iter().enumerate() {
            let n = nodes + node * 16;
            let count = u16_at(buf, n + 10).ok()? as usize;
            let first = u32_at(buf, n + 12).ok()? as usize;
            let mut found = None;
            for i in 0..count {
                let e = ents + (first + i) * 20;
                let hash = u16_at(buf, e + 2).ok()?;
                let name = cstr_at(buf, strs + u16_at(buf, e + 6).ok()? as usize).ok()?;
                if hash == name_hash(part) && name == *part {
                    found = Some(e);
                    break;
                }
            }
            let e = found?;
            let flags = u8_at(buf, e + 4).ok()?;
            if k + 1 < parts.len() {
                if flags & 2 == 0 {
                    return None;
                }
                node = u32_at(buf, e + 8).ok()? as usize;
            } else {
                let id = u16_at(buf, e).ok()? as usize;
                assert_eq!(id, (e - ents) / 20, "file id = its index");
                let off = u32_at(buf, e + 8).ok()? as usize;
                let size = u32_at(buf, e + 12).ok()? as usize;
                return Some(buf[data + off..data + off + size].to_vec());
            }
        }
        None
    }

    #[test]
    fn builds_archives_the_game_can_search() {
        let files = vec![
            ("bmdr/Chair.bmd".to_string(), b"J3D2bmd3 chair".to_vec()),
            ("bmdr/table.bmd".to_string(), b"J3D2bmd3 table".to_vec()),
            ("btk/chair.btk".to_string(), vec![7; 40]),
            ("dzb/a/deep.dzb".to_string(), vec![1, 2, 3]),
            ("readme".to_string(), b"hi".to_vec()),
        ];
        let b = build("Chair", &files).unwrap();
        let a = read(&b).unwrap();
        let mut got: Vec<String> = a.files.iter().map(|f| f.path.clone()).collect();
        got.sort();
        assert_eq!(got, ["bmdr/chair.bmd", "bmdr/table.bmd", "btk/chair.btk", "dzb/a/deep.dzb", "readme"]);
        assert_eq!(game_find(&b, "BMDR/CHAIR.BMD").unwrap(), b"J3D2bmd3 chair");
        assert_eq!(game_find(&b, "dzb/a/deep.dzb").unwrap(), [1, 2, 3]);
        assert!(game_find(&b, "bmdr/nope.bmd").is_none());
        let info = 0x20;
        let nodes = u32_at(&b, info + 4).unwrap() as usize + info;
        let n = u32_at(&b, info).unwrap() as usize;
        let types: Vec<&[u8]> = (0..n).map(|i| &b[nodes + i * 16..nodes + i * 16 + 4]).collect();
        assert_eq!(types[0], b"ROOT");
        assert!(types.contains(&&b"BMDR"[..]));
        assert_eq!(u32_at(&b, 4).unwrap() as usize, b.len());
        assert_eq!((u32_at(&b, 0x0C).unwrap() + 0x20) % 32, 0);
        let c = with_files(&a, &root_name(&a), &[("bmdr/chair.bmd".into(), b"new".to_vec()), ("bmdr/stool.bmd".into(), b"stool".to_vec())]).unwrap();
        assert_eq!(game_find(&c, "bmdr/chair.bmd").unwrap(), b"new");
        assert_eq!(game_find(&c, "bmdr/stool.bmd").unwrap(), b"stool");
        assert_eq!(game_find(&c, "btk/chair.btk").unwrap(), vec![7; 40]);
        assert_eq!(root_name(&read(&c).unwrap()), "Chair");
        assert!(build("x", &[("a//b".into(), vec![])]).is_err());
        assert!(build("x", &[("a".into(), vec![]), ("A".into(), vec![])]).is_err());
    }
}
