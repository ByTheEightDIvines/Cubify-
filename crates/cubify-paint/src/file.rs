use crate::{from_rgba8, to_rgba8, Blend, Doc, Layer, Placed};

const MAGIC: &[u8; 8] = b"CBPAINT2";
const MAGIC_V1: &[u8; 8] = b"CBPAINT1";

struct W(Vec<u8>);
impl W {
    fn u8(&mut self, v: u8) {
        self.0.push(v);
    }
    fn u32(&mut self, v: u32) {
        self.0.extend_from_slice(&v.to_be_bytes());
    }
    fn f32(&mut self, v: f32) {
        self.0.extend_from_slice(&v.to_be_bytes());
    }
    fn bytes(&mut self, b: &[u8]) {
        self.u32(b.len() as u32);
        self.0.extend_from_slice(b);
    }
}

struct R<'a>(&'a [u8], usize);
impl R<'_> {
    fn take(&mut self, n: usize) -> Result<&[u8], String> {
        let s = self.0.get(self.1..self.1 + n).ok_or("the paint file is cut short")?;
        self.1 += n;
        Ok(s)
    }
    fn u8(&mut self) -> Result<u8, String> {
        Ok(self.take(1)?[0])
    }
    fn u32(&mut self) -> Result<u32, String> {
        Ok(u32::from_be_bytes(self.take(4)?.try_into().unwrap()))
    }
    fn f32(&mut self) -> Result<f32, String> {
        Ok(f32::from_be_bytes(self.take(4)?.try_into().unwrap()))
    }
    fn bytes(&mut self) -> Result<Vec<u8>, String> {
        let n = self.u32()? as usize;
        Ok(self.take(n)?.to_vec())
    }
}

pub fn save(docs: &[(usize, &Doc)]) -> Vec<u8> {
    let mut w = W(MAGIC.to_vec());
    w.u32(docs.len() as u32);
    for (ti, d) in docs {
        w.u32(*ti as u32);
        w.u32(d.width);
        w.u32(d.height);
        w.u32(d.active as u32);
        w.u32(d.layers.len() as u32);
        for l in &d.layers {
            w.bytes(l.name.as_bytes());
            w.u8(l.visible as u8);
            w.f32(l.opacity);
            w.u8(l.blend.id());
            w.u8(l.lock_alpha as u8);
            w.bytes(&to_rgba8(&l.pixels));
            match &l.placed {
                None => w.u8(0),
                Some(p) => {
                    w.u8(1);
                    w.u32(p.width);
                    w.u32(p.height);
                    for v in [p.center[0], p.center[1], p.scale[0], p.scale[1], p.angle, p.crop[0], p.crop[1], p.crop[2], p.crop[3]] {
                        w.f32(v);
                    }
                    w.bytes(&to_rgba8(&p.pixels));
                }
            }
            w.bytes(l.meta.as_bytes());
        }
    }
    w.0
}

pub fn load(b: &[u8]) -> Result<Vec<(usize, Doc)>, String> {
    let mut r = R(b, 0);
    let magic = r.take(8)?.to_vec();
    let v2 = magic == MAGIC;
    if !v2 && magic != MAGIC_V1 {
        return Err("not a Cubify paint file".into());
    }
    let n = r.u32()?;
    let mut out = Vec::new();
    for _ in 0..n {
        let ti = r.u32()? as usize;
        let (width, height) = (r.u32()?, r.u32()?);
        let active = r.u32()? as usize;
        let nl = r.u32()?;
        let px_len = (width as usize) * (height as usize) * 4;
        let mut layers = Vec::new();
        for _ in 0..nl {
            let name = String::from_utf8_lossy(&r.bytes()?).into_owned();
            let visible = r.u8()? != 0;
            let opacity = r.f32()?;
            let blend = Blend::from_id(r.u8()?);
            let lock_alpha = r.u8()? != 0;
            let px = r.bytes()?;
            if px.len() != px_len {
                return Err("a layer's size doesn't match its picture".into());
            }
            let placed = if r.u8()? == 1 {
                let (pw, ph) = (r.u32()?, r.u32()?);
                let mut f = [0.0f32; 9];
                for v in &mut f {
                    *v = r.f32()?;
                }
                let pp = r.bytes()?;
                if pp.len() != pw as usize * ph as usize * 4 {
                    return Err("a placed picture's size doesn't match".into());
                }
                Some(Placed { width: pw, height: ph, pixels: from_rgba8(&pp), center: [f[0], f[1]], scale: [f[2], f[3]], angle: f[4], crop: [f[5], f[6], f[7], f[8]] })
            } else {
                None
            };
            let meta = if v2 { String::from_utf8_lossy(&r.bytes()?).into_owned() } else { String::new() };
            layers.push(Layer { name, visible, opacity, blend, lock_alpha, pixels: from_rgba8(&px), placed, meta });
        }
        if layers.is_empty() {
            return Err("a texture with no layers".into());
        }
        let active = active.min(layers.len() - 1);
        out.push((ti, Doc { width, height, layers, active }));
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip() {
        let mut d = Doc::from_texture(4, 2, &[7u8; 32]);
        d.add_layer("ink");
        d.layers[1].pixels[3] = [1.0, 0.0, 0.0, 1.0];
        d.layers[1].blend = Blend::Multiply;
        d.layers[1].opacity = 0.25;
        d.layers[1].meta = "{\"stamp\":1}".into();
        d.add_image("pic", 1, 1, &[0, 255, 0, 255]);
        d.layers[2].placed.as_mut().unwrap().angle = 0.5;
        let b = save(&[(3, &d)]);
        let back = load(&b).unwrap();
        assert_eq!(back.len(), 1);
        assert_eq!(back[0].0, 3);
        let e = &back[0].1;
        assert_eq!(e.layers.len(), 3);
        assert_eq!(e.layers[1].blend, Blend::Multiply);
        assert_eq!(e.layers[1].meta, "{\"stamp\":1}");
        assert_eq!(e.layers[1].pixels[3], [1.0, 0.0, 0.0, 1.0]);
        assert_eq!(e.layers[2].placed.as_ref().unwrap().angle, 0.5);
        assert_eq!(e.active, d.active);
        assert!(load(b"nope").is_err());
        assert!(load(&b[..b.len() - 3]).is_err());
    }
}
