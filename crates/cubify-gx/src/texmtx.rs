use cubify_formats::bmd::{Material, TexMatrix};

pub type M34 = [f32; 12];

pub const I34: M34 = [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0];
const QMTX: M34 = [0.5, 0.0, 0.5, 0.0, 0.0, -0.5, 0.5, 0.0, 0.0, 0.0, 1.0, 0.0];
const QMTX2: M34 = [0.5, 0.0, 0.0, 0.5, 0.0, -0.5, 0.0, 0.5, 0.0, 0.0, 1.0, 0.0];

pub fn mul(a: &M34, b: &M34) -> M34 {
    let mut r = [0.0; 12];
    for i in 0..3 {
        for j in 0..4 {
            r[i * 4 + j] = a[i * 4] * b[j] + a[i * 4 + 1] * b[4 + j] + a[i * 4 + 2] * b[8 + j] + if j == 3 { a[i * 4 + 3] } else { 0.0 };
        }
    }
    r
}

fn proj(a: &M34, e: &[f32; 16]) -> M34 {
    let mut r = [0.0; 12];
    for i in 0..3 {
        for j in 0..4 {
            r[i * 4 + j] = a[i * 4] * e[j] + a[i * 4 + 1] * e[4 + j] + a[i * 4 + 2] * e[8 + j] + a[i * 4 + 3] * e[12 + j];
        }
    }
    r
}

#[derive(Debug, Clone, Copy)]
pub struct Srt {
    pub sx: f32,
    pub sy: f32,
    pub rot: f32,
    pub tx: f32,
    pub ty: f32,
}

impl Srt {
    pub fn of(tm: &TexMatrix) -> Self {
        Self { sx: tm.scale[0], sy: tm.scale[1], rot: tm.rotation as f32, tx: tm.translation[0], ty: tm.translation[1] }
    }
}

fn parts(s: &Srt) -> (f32, f32, f32, f32) {
    let r = s.rot * std::f32::consts::PI / 32768.0;
    let (sr, cr) = r.sin_cos();
    (s.sx * cr, s.sx * sr, s.sy * sr, s.sy * cr)
}

fn srt_new(s: &Srt, c: [f32; 3]) -> M34 {
    let (cx, sx, sy, cy) = parts(s);
    [cx, -sx, (-cx * c[0] + sx * c[1]) + c[0] + s.tx, 0.0, sy, cy, (-sy * c[0] - cy * c[1]) + c[1] + s.ty, 0.0, 0.0, 0.0, 1.0, 0.0]
}

fn srt_old(s: &Srt, c: [f32; 3]) -> M34 {
    let (cx, sx, sy, cy) = parts(s);
    [cx, -sx, 0.0, (-cx * c[0] + sx * c[1]) + c[0] + s.tx, sy, cy, 0.0, (-sy * c[0] - cy * c[1]) + c[1] + s.ty, 0.0, 0.0, 1.0, 0.0]
}

fn no_t(a: M34) -> M34 {
    let mut b = a;
    b[3] = 0.0;
    b[7] = 0.0;
    b[11] = 0.0;
    b
}

pub fn tex_mtx(tm: &TexMatrix, s: &Srt, model: &M34, view: &M34) -> M34 {
    let mode = tm.info & 0x3F;
    let e = &tm.effect;
    let c = tm.center;
    let param = match mode {
        1 | 6 | 7 => no_t(mul(view, model)),
        2 | 8 => *model,
        3 | 9 => mul(view, model),
        5 | 10 | 11 => no_t(*model),
        _ => I34,
    };
    match mode {
        8 | 9 | 11 => mul(&proj(&mul(&srt_new(s, c), &QMTX), e), &param),
        7 => mul(&mul(&srt_new(s, c), &QMTX), &param),
        10 => mul(&proj(&mul(&srt_old(s, c), &QMTX2), e), &param),
        6 => mul(&mul(&srt_old(s, c), &QMTX2), &param),
        1 => mul(&srt_old(s, c), &param),
        2 | 3 | 5 => mul(&proj(&srt_old(s, c), e), &param),
        4 => proj(&srt_old(s, c), e),
        _ => srt_old(s, c),
    }
}

pub fn texgen_matrices(m: &Material, model: &M34, view: &M34, srt_override: &dyn Fn(usize) -> Option<Srt>) -> [[f32; 16]; 8] {
    texgen_matrices_with(m, model, view, &|ti, s| (srt_override(ti).unwrap_or(s), None))
}

pub fn texgen_matrices_with(m: &Material, model: &M34, view: &M34, f: &dyn Fn(usize, Srt) -> (Srt, Option<[f32; 16]>)) -> [[f32; 16]; 8] {
    let mut out = [[0.0f32; 16]; 8];
    for (k, o) in out.iter_mut().enumerate() {
        let mut t = I34;
        if let Some(g) = m.texgens.get(k) {
            if (30..60).contains(&g.mtx) {
                let ti = ((g.mtx - 30) / 3) as usize;
                if let Some(Some(tm)) = m.tex_matrices.get(ti) {
                    let (s, eff) = f(ti, Srt::of(tm));
                    t = match eff {
                        Some(e) => {
                            let mut tm2 = tm.clone();
                            tm2.effect = e;
                            tex_mtx(&tm2, &s, model, view)
                        }
                        None => tex_mtx(tm, &s, model, view),
                    };
                }
            }
        }
        for r in 0..3 {
            for c in 0..4 {
                o[c * 4 + r] = t[r * 4 + c];
            }
        }
        o[15] = 1.0;
    }
    out
}

pub fn from_col_major(m: &[f32; 16]) -> M34 {
    [m[0], m[4], m[8], m[12], m[1], m[5], m[9], m[13], m[2], m[6], m[10], m[14]]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identity_srt_is_identity() {
        let s = Srt { sx: 1.0, sy: 1.0, rot: 0.0, tx: 0.0, ty: 0.0 };
        assert_eq!(srt_old(&s, [0.0; 3]), I34);
    }

    #[test]
    fn translation_moves_uv() {
        let s = Srt { sx: 1.0, sy: 1.0, rot: 0.0, tx: 0.25, ty: 0.5 };
        let m = srt_old(&s, [0.0; 3]);
        assert_eq!((m[3], m[7]), (0.25, 0.5));
    }
}
