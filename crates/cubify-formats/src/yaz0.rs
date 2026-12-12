use crate::bytes::{err, u32_at, FormatError};

pub fn is_yaz0(d: &[u8]) -> bool {
    d.len() >= 4 && &d[..4] == b"Yaz0"
}

pub fn decompress_if_needed(d: &[u8]) -> Result<Vec<u8>, FormatError> {
    if is_yaz0(d) {
        decompress(d)
    } else {
        Ok(d.to_vec())
    }
}

pub fn decompress(d: &[u8]) -> Result<Vec<u8>, FormatError> {
    if !is_yaz0(d) {
        return err("not Yaz0");
    }
    let size = u32_at(d, 4)? as usize;
    let mut out: Vec<u8> = Vec::with_capacity(size);
    let mut s = 16usize;
    let next = |s: &mut usize| -> Result<u8, FormatError> {
        let b = *d.get(*s).ok_or_else(|| FormatError("Yaz0 stream ends early".into()))?;
        *s += 1;
        Ok(b)
    };
    while out.len() < size {
        let code = next(&mut s)?;
        for i in 0..8 {
            if out.len() >= size {
                break;
            }
            if code & (0x80 >> i) != 0 {
                out.push(next(&mut s)?);
            } else {
                let b1 = next(&mut s)? as usize;
                let b2 = next(&mut s)? as usize;
                let dist = ((b1 & 15) << 8 | b2) + 1;
                let mut n = b1 >> 4;
                n = if n == 0 { next(&mut s)? as usize + 0x12 } else { n + 2 };
                if dist > out.len() {
                    return err(format!("Yaz0 back-reference {dist} bytes back, only {} written", out.len()));
                }
                for _ in 0..n {
                    if out.len() >= size {
                        break;
                    }
                    out.push(out[out.len() - dist]);
                }
            }
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn header(size: u32) -> Vec<u8> {
        let mut v = b"Yaz0".to_vec();
        v.extend_from_slice(&size.to_be_bytes());
        v.extend_from_slice(&[0; 8]);
        v
    }

    #[test]
    fn literals() {
        let mut v = header(5);
        v.push(0xF8);
        v.extend_from_slice(b"hello");
        assert_eq!(decompress(&v).unwrap(), b"hello");
    }

    #[test]
    fn back_reference() {
        let mut v = header(9);
        v.push(0xE0);
        v.extend_from_slice(b"abc");
        v.extend_from_slice(&[0x40, 0x02]);
        assert_eq!(decompress(&v).unwrap(), b"abcabcabc");
    }

    #[test]
    fn long_back_reference() {
        let mut v = header(21);
        v.push(0x80);
        v.push(b'z');
        v.extend_from_slice(&[0x00, 0x00, 0x02]);
        assert_eq!(decompress(&v).unwrap(), vec![b'z'; 21]);
    }

    #[test]
    fn broken_stream_is_an_error() {
        let mut v = header(10);
        v.push(0xFF);
        v.extend_from_slice(b"abc");
        assert!(decompress(&v).is_err());
    }

    #[test]
    fn plain_data_passes_through() {
        assert_eq!(decompress_if_needed(b"RARC1234").unwrap(), b"RARC1234");
    }
}
