use std::fmt;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FormatError(pub String);

impl fmt::Display for FormatError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for FormatError {}

pub fn err<T>(msg: impl Into<String>) -> Result<T, FormatError> {
    Err(FormatError(msg.into()))
}

pub fn slice(d: &[u8], o: usize, n: usize) -> Result<&[u8], FormatError> {
    match o.checked_add(n) {
        Some(end) if end <= d.len() => Ok(&d[o..end]),
        _ => err(format!("read past the end: {n} bytes at 0x{o:X}, file is 0x{:X}", d.len())),
    }
}

pub fn u8_at(d: &[u8], o: usize) -> Result<u8, FormatError> {
    Ok(slice(d, o, 1)?[0])
}

pub fn u16_at(d: &[u8], o: usize) -> Result<u16, FormatError> {
    let b = slice(d, o, 2)?;
    Ok(u16::from_be_bytes([b[0], b[1]]))
}

pub fn u32_at(d: &[u8], o: usize) -> Result<u32, FormatError> {
    let b = slice(d, o, 4)?;
    Ok(u32::from_be_bytes([b[0], b[1], b[2], b[3]]))
}

pub fn cstr_at(d: &[u8], o: usize) -> Result<String, FormatError> {
    let rest = d.get(o..).ok_or_else(|| FormatError(format!("string at 0x{o:X} is past the end")))?;
    let end = rest
        .iter()
        .position(|&c| c == 0)
        .ok_or_else(|| FormatError(format!("string at 0x{o:X} has no end")))?;
    Ok(rest[..end].iter().map(|&c| c as char).collect())
}

pub fn i8_at(d: &[u8], o: usize) -> Result<i8, FormatError> {
    Ok(u8_at(d, o)? as i8)
}

pub fn i16_at(d: &[u8], o: usize) -> Result<i16, FormatError> {
    Ok(u16_at(d, o)? as i16)
}

pub fn f32_at(d: &[u8], o: usize) -> Result<f32, FormatError> {
    Ok(f32::from_bits(u32_at(d, o)?))
}

pub fn tag_at(d: &[u8], o: usize) -> Result<[u8; 4], FormatError> {
    let b = slice(d, o, 4)?;
    Ok([b[0], b[1], b[2], b[3]])
}
