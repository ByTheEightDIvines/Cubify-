use std::collections::HashMap;

use crate::env::{Env, Pal};
use crate::fx::{cam_rot, FxBatch, FxBlend, FxDepth};

fn ac(v: &mut f64, target: f64, scale: f64, max_step: f64, min_step: f64) {
    let cur = *v;
    if cur == target {
        return;
    }
    let step = scale * (target - cur);
    if step >= min_step || step <= -min_step {
        *v = cur + step.clamp(-max_step, max_step);
    } else if step > 0.0 {
        if step < min_step {
            *v = target.min(cur + min_step);
        }
    } else if step > -min_step {
        *v = target.max(cur - min_step);
    }
}

type V3 = [f64; 3];
fn vadd(a: V3, b: V3, f: f64) -> V3 {
    [a[0] + b[0] * f, a[1] + b[1] * f, a[2] + b[2] * f]
}
fn vlen(a: V3) -> f64 {
    (a[0] * a[0] + a[1] * a[1] + a[2] * a[2]).sqrt()
}
fn vdist(a: V3, b: V3) -> f64 {
    vlen([a[0] - b[0], a[1] - b[1], a[2] - b[2]])
}
fn vec_to(a: V3, b: V3) -> V3 {
    let d = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
    let s = vlen(d);
    if s != 0.0 {
        [d[0] / s, d[1] / s, d[2] / s]
    } else {
        [0.0; 3]
    }
}
fn s16sin(a: f64) -> f64 {
    (a * std::f64::consts::PI / 32768.0).sin()
}
fn s16cos(a: f64) -> f64 {
    (a * std::f64::consts::PI / 32768.0).cos()
}

#[derive(Clone, Debug)]
pub struct Rng(pub [u32; 3]);

impl Default for Rng {
    fn default() -> Self {
        Rng([100, 100, 100])
    }
}

impl Rng {
    pub fn next(&mut self) -> f64 {
        let r = &mut self.0;
        r[0] = (r[0] * 171) % 30269;
        r[1] = (r[1] * 172) % 30307;
        r[2] = (r[2] * 170) % 30323;
        let a = (r[0] as f64 / 30269.0) as f32 as f64;
        let b = (r[1] as f64 / 30307.0) as f32 as f64;
        let c = (r[2] as f64 / 30323.0) as f32 as f64;
        let v = (a + b + c) as f32 as f64;
        (v % 1.0).abs()
    }
    fn f(&mut self, m: f64) -> f64 {
        self.next() * m
    }
    fn fx(&mut self, m: f64) -> f64 {
        m * (self.next() - 0.5) * 2.0
    }
}

pub struct Collision {
    #[allow(dead_code)]
    pub name: String,
    pub v: Vec<f64>,
    pub t: Vec<u32>,
    pub cells: HashMap<i64, Vec<usize>>,
    pub g: f64,
}

fn u16_(d: &[u8], o: usize) -> usize {
    if o + 2 > d.len() {
        return 0;
    }
    u16::from_be_bytes([d[o], d[o + 1]]) as usize
}
fn u32_(d: &[u8], o: usize) -> usize {
    if o + 4 > d.len() {
        return 0;
    }
    u32::from_be_bytes([d[o], d[o + 1], d[o + 2], d[o + 3]]) as usize
}
fn f32_(d: &[u8], o: usize) -> f64 {
    f32::from_bits(u32_(d, o) as u32) as f64
}

fn bucket(v: &[f64], t: &[u32], g: f64) -> HashMap<i64, Vec<usize>> {
    let mut cells: HashMap<i64, Vec<usize>> = HashMap::new();
    for i in 0..t.len() / 3 {
        let xs: Vec<f64> = (0..3).map(|k| v[t[i * 3 + k] as usize * 3]).collect();
        let zs: Vec<f64> = (0..3).map(|k| v[t[i * 3 + k] as usize * 3 + 2]).collect();
        let (x0, x1) = ((xs.iter().cloned().fold(f64::MAX, f64::min) / g).floor() as i64, (xs.iter().cloned().fold(f64::MIN, f64::max) / g).floor() as i64);
        let (z0, z1) = ((zs.iter().cloned().fold(f64::MAX, f64::min) / g).floor() as i64, (zs.iter().cloned().fold(f64::MIN, f64::max) / g).floor() as i64);
        for gx in x0..=x1 {
            for gz in z0..=z1 {
                cells.entry(gx * 65536 + gz).or_default().push(i);
            }
        }
    }
    cells
}

pub fn parse_dzb(d: &[u8], name: &str) -> Collision {
    let (vn, vo, tn, to) = (u32_(d, 0).min(1 << 20), u32_(d, 4), u32_(d, 8).min(1 << 20), u32_(d, 12));
    let v: Vec<f64> = (0..vn * 3).map(|i| f32_(d, vo + i * 4)).collect();
    let mut t = Vec::with_capacity(tn * 3);
    for i in 0..tn {
        for k in 0..3 {
            t.push((u16_(d, to + i * 10 + k * 2).min(vn.saturating_sub(1))) as u32);
        }
    }
    let cells = bucket(&v, &t, 400.0);
    Collision { name: name.into(), v, t, cells, g: 400.0 }
}

pub fn parse_kcl(d: &[u8], name: &str) -> Collision {
    let (po, no, pr, oc) = (u32_(d, 0), u32_(d, 4), u32_(d, 8), u32_(d, 12));
    let n = (oc.saturating_sub(pr) / 16).saturating_sub(1);
    let p = |i: usize| [f32_(d, po + i * 12), f32_(d, po + i * 12 + 4), f32_(d, po + i * 12 + 8)];
    let nn = |i: usize| [f32_(d, no + i * 12), f32_(d, no + i * 12 + 4), f32_(d, no + i * 12 + 8)];
    let cr = |a: V3, b: V3| [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
    let dot = |a: V3, b: V3| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    let mut v = Vec::new();
    for i in 1..=n.min(1 << 20) {
        let o = pr + i * 16;
        let h = f32_(d, o);
        let a = p(u16_(d, o + 4));
        let fnn = nn(u16_(d, o + 6));
        let (na, nb, nc) = (nn(u16_(d, o + 8)), nn(u16_(d, o + 10)), nn(u16_(d, o + 12)));
        let (ca, cb) = (cr(na, fnn), cr(nb, fnn));
        let (da, db) = (dot(ca, nc), dot(cb, nc));
        if da == 0.0 || db == 0.0 {
            continue;
        }
        let b = [a[0] + cb[0] * (h / db), a[1] + cb[1] * (h / db), a[2] + cb[2] * (h / db)];
        let c = [a[0] + ca[0] * (h / da), a[1] + ca[1] * (h / da), a[2] + ca[2] * (h / da)];
        if b.iter().chain(c.iter()).any(|x| !x.is_finite()) {
            continue;
        }
        v.extend_from_slice(&a);
        v.extend_from_slice(&b);
        v.extend_from_slice(&c);
    }
    let t: Vec<u32> = (0..(v.len() / 3) as u32).collect();
    let cells = bucket(&v, &t, 400.0);
    Collision { name: name.into(), v, t, cells, g: 400.0 }
}

fn bary_height(c: &Collision, i: usize, x: f64, z: f64) -> Option<f64> {
    let (v, t) = (&c.v, &c.t);
    let (a, b, e) = (t[i * 3] as usize * 3, t[i * 3 + 1] as usize * 3, t[i * 3 + 2] as usize * 3);
    let d = (v[b + 2] - v[e + 2]) * (v[a] - v[e]) + (v[e] - v[b]) * (v[a + 2] - v[e + 2]);
    if d.abs() < 1e-6 {
        return None;
    }
    let l1 = ((v[b + 2] - v[e + 2]) * (x - v[e]) + (v[e] - v[b]) * (z - v[e + 2])) / d;
    let l2 = ((v[e + 2] - v[a + 2]) * (x - v[e]) + (v[a] - v[e]) * (z - v[e + 2])) / d;
    let l3 = 1.0 - l1 - l2;
    if l1 < 0.0 || l2 < 0.0 || l3 < 0.0 {
        return None;
    }
    Some(l1 * v[a + 1] + l2 * v[b + 1] + l3 * v[e + 1])
}

fn cell_of(c: &Collision, x: f64, z: f64) -> Option<&Vec<usize>> {
    c.cells.get(&((x / c.g).floor() as i64 * 65536 + (z / c.g).floor() as i64))
}

pub fn roof_above(cols: &[Collision], x: f64, y: f64, z: f64) -> bool {
    cols.iter().any(|c| cell_of(c, x, z).is_some_and(|cell| cell.iter().any(|&i| bary_height(c, i, x, z).is_some_and(|h| h > y))))
}

pub fn ground_below(cols: &[Collision], x: f64, y: f64, z: f64) -> f64 {
    let mut best = -1e9;
    for c in cols {
        if let Some(cell) = cell_of(c, x, z) {
            for &i in cell {
                if let Some(h) = bary_height(c, i, x, z) {
                    if h <= y && h > best {
                        best = h;
                    }
                }
            }
        }
    }
    best
}

#[derive(Clone, Debug, Default)]
pub struct Drop {
    st: u32,
    f24: f64,
    timer: i32,
    base: V3,
    pos: V3,
    pub alpha: f64,
    f30: f64,
}

#[derive(Clone, Debug, Default)]
pub struct Rain {
    pub cnt: usize,
    eye: Option<V3>,
    ctr: Option<V3>,
    pub d_mul: f64,
    pub d: V3,
    over: f64,
    f1: f64,
    f2: f64,
    pub status: u32,
    pub drops: Vec<Drop>,
}

#[derive(Clone, Debug, Default)]
pub struct Flake {
    st: u32,
    ws: f64,
    g: f64,
    timer: i32,
    base: V3,
    pos: V3,
    scale: f64,
    wx: f64,
    wz: f64,
    f30: f64,
}

#[derive(Clone, Debug, Default)]
pub struct Snow {
    pub cnt: usize,
    last: Option<V3>,
    f80: f64,
    f84: f64,
    flakes: Vec<Flake>,
}

#[derive(Clone, Debug, Default)]
pub struct Wind {
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub pow: f64,
}

#[derive(Clone, Debug, Default)]
pub struct Weather {
    pub r: Rng,
    pub wind: Option<Wind>,
    pub rain: Rain,
    pub snow: Snow,
    pub sib: f64,
    pub fub: f64,
}

#[derive(Clone, Debug, Default)]
pub struct WeatherSet {
    pub rain: u32,
    pub snow: u32,
    pub blizzard: bool,
    pub no_splash: bool,
    pub rain_holes: Vec<[f64; 3]>,
    pub inn_rain: Option<([f64; 4], bool)>,
}

pub(crate) fn wind_target(env: &Env) -> (V3, f64) {
    let (mut dir, mut lvl) = (0u32, 0u32);
    if let Some(rm) = env.rooms.get(&env.room) {
        let c = &rm.chunks;
        if let Some(f) = c.get("FILI") {
            let p = u32_(&rm.d, f.off) as u32;
            dir = (p >> 15) & 7;
            lvl = (p >> 18) & 3;
        }
        if let Some(l) = c.get("LBNK").filter(|l| l.count > 0) {
            let b = |k: usize| rm.d.get(l.off + 3 * k + 2).copied().unwrap_or(0) as u32;
            if (b(env.layer.min(l.count - 1)) >> 3) & 7 != 7 {
                dir = (b(0) >> 3) & 7;
            }
            if (b(0) >> 6) & 3 != 3 {
                lvl = (b(0) >> 6) & 3;
            }
        }
    }
    let ay = match dir {
        2 => -16384.0,
        3 => 0.0,
        4 => 16384.0,
        5 => 32767.0,
        _ => 0.0,
    };
    ([s16sin(ay), 0.0, s16cos(ay)], [0.3, 0.6, 0.9].get(lvl as usize).copied().unwrap_or(0.0))
}

pub struct Roofs {
    pub p9c: V3,
    pub p90: V3,
    pub over: bool,
    pub f1: bool,
    pub f2: bool,
}

pub fn roofs(cols: &[Collision], set: &WeatherSet, stage: &str, room: usize, eye: V3, at: V3) -> Roofs {
    let f = vec_to(eye, at);
    let fw = |d: f64| [eye[0] + f[0] * d, eye[1] + 50.0, eye[2] + f[2] * d];
    let no_roof = stage.eq_ignore_ascii_case("F_SP122") && room == 17;
    let roof = |p: V3| !no_roof && roof_above(cols, p[0], p[1], p[2]);
    let (p9c, p90) = (fw(700.0), fw(1400.0));
    let r = set.rain != 0;
    Roofs { p9c, p90, over: r && roof([eye[0], eye[1] + 50.0, eye[2]]), f1: r && roof(p9c), f2: r && roof(p90) }
}

fn eye_vect2(eye: V3, at: V3, a: f64, b: f64) -> V3 {
    let d = [at[0] - eye[0], if b != 0.0 { at[1] - eye[1] } else { 0.0 }, at[2] - eye[2]];
    let mut s = vlen(d);
    if s == 0.0 {
        s = 1.0;
    }
    [eye[0] + d[0] / s * a, if b != 0.0 { eye[1] + d[1] / s * b } else { 0.0 }, eye[2] + d[2] / s * a]
}
fn eye_vect(eye: V3, at: V3, a: f64, b: f64) -> V3 {
    let f = vec_to(eye, at);
    [eye[0] + f[0] * a, eye[1] + f[1] * b - 200.0, eye[2] + f[2] * a]
}

impl Weather {
    pub fn wind_step(&mut self, env: &Env) -> (V3, V3) {
        let (vec, pow) = wind_target(env);
        match self.wind.as_mut() {
            None => self.wind = Some(Wind { x: vec[0], y: vec[1], z: vec[2], pow }),
            Some(w) => {
                ac(&mut w.x, vec[0], 0.05, 2.0, 0.001);
                ac(&mut w.y, vec[1], 0.05, 2.0, 0.001);
                ac(&mut w.z, vec[2], 0.05, 2.0, 0.001);
                ac(&mut w.pow, pow, 0.05, 1.0, 0.005);
            }
        }
        let w = self.wind.as_ref().expect("wind");
        let wv = [w.x, w.y, w.z];
        (wv, [wv[0] * w.pow, wv[1] * w.pow, wv[2] * w.pow])
    }

    #[allow(clippy::too_many_arguments)]
    pub fn step(&mut self, set: &WeatherSet, env: &Env, cols: &[Collision], rf: &Roofs, eye: V3, ctr: V3, wv: V3, wvp: V3) {
        let stage = env.stage_name.to_ascii_uppercase();
        let room = env.room;
        let rain_target = set.rain.min(250) as usize;
        let rng = &mut self.r;
        let rr = &mut self.rain;
        if rr.cnt <= rain_target {
            rr.cnt = rain_target;
        }
        if rr.cnt != 0 {
            if rr.eye.is_none() {
                rr.eye = Some(eye);
                rr.ctr = Some(ctr);
            }
            let mut sp_a8 = [0.0, -2.5, 0.0];
            let sp_b4 = vec_to(ctr, rr.ctr.unwrap());
            let mut f30 = vdist(rr.eye.unwrap(), eye);
            f30 = if f30 > 10.0 { ((f30 - 10.0) / 50.0).min(1.0) } else { 0.0 };
            let mut re = rr.eye.unwrap();
            re[0] = eye[0];
            re[2] = eye[2];
            sp_a8[1] += -((vdist(re, eye) / 20.0).min(1.0) * 15.0);
            rr.eye = Some(eye);
            let mut f29 = vdist(rr.ctr.unwrap(), ctr);
            f29 = if f29 > 10.0 { ((f29 - 10.0) / 50.0).min(1.0) } else { 0.0 };
            ac(&mut rr.d_mul, f30 * f29, 0.2, 0.1, 0.01);
            if rr.d_mul > 0.3 {
                rr.d_mul = 0.3;
            }
            for k in 0..3 {
                ac(&mut rr.d[k], sp_b4[k], 0.2, 0.1, 0.01);
            }
            rr.ctr = Some(ctr);
            let sp_fc = eye_vect2(eye, ctr, 700.0, 600.0);
            let sp1c = if stage == "R_SP30" && (room == 0 || room == 4) {
                1
            } else if stage == "R_SP107" && room == 1 {
                2
            } else if stage == "R_SP127" {
                3
            } else {
                0
            };
            let (mut over, mut fw1, mut fw2, mut sp24, mut sp20) = (false, false, false, false, 0.0);
            rr.status = 0;
            if sp1c == 0 {
                over = rf.over;
                fw1 = rf.f1;
                fw2 = rf.f2;
                if over {
                    rr.status |= 1;
                } else if fw1 {
                    rr.status |= 2;
                }
            } else {
                sp24 = true;
                rr.status |= 1;
                sp20 = 1200.0;
            }
            if over {
                ac(&mut rr.over, 0.0, 0.5, 0.2, 0.01);
            } else {
                ac(&mut rr.over, 1.0, 0.1, 0.1, 0.001);
            }
            if fw1 {
                ac(&mut rr.f1, 0.0, 0.5, 0.2, 0.01);
            } else {
                ac(&mut rr.f1, 1.0, 0.1, 0.1, 0.001);
            }
            if fw2 {
                ac(&mut rr.f2, 0.0, 0.5, 0.2, 0.01);
            } else {
                ac(&mut rr.f2, 1.0, 0.1, 0.1, 0.001);
            }
            let floor_y = ctr[1] - 800.0;
            let dm = [rr.d[0] * rr.d_mul, rr.d[1] * rr.d_mul, rr.d[2] * rr.d_mul];
            for i in (0..rr.cnt).rev() {
                if rr.drops.len() <= i {
                    rr.drops.resize(i + 1, Drop::default());
                }
                let dd = &mut rr.drops[i];
                dd.base[1] = sp_fc[1];
                if dd.st == 0 {
                    dd.f24 = -(rng.f(10.0) + 35.5);
                    dd.timer = 0;
                    dd.base = sp_fc;
                    dd.pos = [rng.fx(800.0), rng.f(600.0), rng.fx(800.0)];
                    dd.alpha = 1.0;
                    rng.f(360.0);
                    rng.f(360.0);
                    dd.f30 = floor_y;
                    dd.st += 1;
                } else if dd.st <= 3 {
                    let old = dd.f24;
                    let tg = old - rng.fx(0.1);
                    ac(&mut dd.f24, tg, 0.5, 0.1, 0.01);
                    dd.pos[0] += 20.0 * ((wvp[0] + 10.0 * dm[0]) + (sp_a8[0] + 0.08 * (i & 7) as f64));
                    dd.pos[1] += (i & 7) as f64 * -2.0 + 20.0 * (sp_a8[1] + (wvp[1] + dm[1] * 10.0));
                    dd.pos[2] += 20.0 * ((wvp[2] + 10.0 * dm[2]) + (sp_a8[2] + 0.08 * (i & 3) as f64));
                    let c0 = [dd.base[0] + dd.pos[0], sp_fc[1], dd.base[2] + dd.pos[2]];
                    let d1 = vdist(c0, sp_fc);
                    if dd.timer == 0 {
                        if d1 > 800.0 {
                            dd.timer = 10;
                            dd.f24 = -(rng.f(10.0) + 35.5);
                            dd.base = sp_fc;
                            if vdist(c0, sp_fc) > 850.0 {
                                dd.pos = [rng.fx(800.0), rng.fx(800.0), rng.fx(800.0)];
                            } else {
                                let r = rng.fx(40.0);
                                let v = vec_to(c0, sp_fc);
                                dd.pos = [v[0] * (r + 800.0), v[1] * (r + 800.0), v[2] * (r + 800.0)];
                            }
                            dd.st = 1;
                            dd.f30 = floor_y;
                        }
                        if dd.base[1] + dd.pos[1] < dd.f30 + 20.0 {
                            dd.base = sp_fc;
                            dd.pos = [rng.fx(800.0), 200.0, rng.fx(800.0)];
                            dd.f30 = floor_y;
                            dd.timer = 10;
                        }
                    } else {
                        dd.timer -= 1;
                    }
                }
                let p = vadd(dd.base, dd.pos, 1.0);
                if i >= rain_target && i == rr.cnt - 1 {
                    rr.cnt -= 1;
                }
                let mut a = 1.0;
                if over || rr.over < 1.0 {
                    if ((eye[0] - p[0]).powi(2) + (eye[2] - p[2]).powi(2)).sqrt() < 800.0 {
                        a *= rr.over;
                    }
                }
                if fw1 || rr.f1 < 1.0 {
                    if ((rf.p9c[0] - p[0]).powi(2) + (rf.p9c[2] - p[2]).powi(2)).sqrt() < 550.0 {
                        a *= rr.f1;
                    }
                }
                if fw2 || rr.f2 < 1.0 {
                    if ((rf.p90[0] - p[0]).powi(2) + (rf.p90[2] - p[2]).powi(2)).sqrt() < 550.0 {
                        a *= rr.f2;
                    }
                }
                let hyp = |x: f64, z: f64| (x * x + z * z).sqrt();
                if sp24 {
                    if stage == "R_SP30" {
                        if room == 0 {
                            if p[0] > -2680.0 && p[2] < 2200.0 {
                                a = 0.0;
                            }
                        } else if room == 4 && p[2] > 1600.0 {
                            a = 0.0;
                        }
                    } else if sp1c == 2 {
                        let d = hyp(p[0] - 27453.0, p[2] - 8528.0);
                        if p[1] < 1300.0 || ctr[1] < 1100.0 {
                            if d > 80.0 {
                                a = 0.0;
                            }
                        } else if d > 500.0 {
                            a = 0.0;
                        }
                    } else if sp1c == 3 {
                        if hyp(p[0] + 228.0, p[2] - 795.0) < 1500.0 {
                            a = 0.0;
                        }
                        if eye[1] < 0.0 {
                            a = 0.0;
                        }
                    } else if hyp(p[0], p[2]) < sp20 {
                        a = 0.0;
                    }
                } else if stage == "F_SP113" && room == 1 {
                    if p[2] < 5100.0 || (p[0] < -3250.0 && p[1] < -50.0) || (p[0] < -2700.0 && p[2] > 15750.0) {
                        a = 0.0;
                        rr.status |= 1;
                    }
                } else if stage == "D_MN09" && room == 9 {
                    if (p[0] < -3680.0 && p[2] > -11975.0 && p[2] < -10530.0) || (p[0] > 3350.0 && p[2] > -13027.0 && p[2] < -11430.0) {
                        a = 0.0;
                        rr.status |= 1;
                    }
                } else if stage == "R_SP107" && room == 2 && p[2] > 36900.0 {
                    a = 0.0;
                    rr.status |= 1;
                }
                if set.rain_holes.iter().any(|h| hyp(p[0] - h[0], p[2] - h[1]) < h[2]) {
                    a = 0.0;
                }
                dd.alpha = a * (1.0 + rng.fx(0.5));
                if let Some((ir, inside)) = set.inn_rain {
                    if inside || hyp(eye[0] - ir[0], eye[2] - ir[1]) < ir[2] {
                        let cov = (inside || hyp(p[0] - ir[0], p[2] - ir[1]) < ir[3]) && roof_above(cols, p[0], p[1], p[2]);
                        dd.alpha = if cov { 0.0 } else { 1.0 + rng.fx(0.5) };
                    }
                }
            }
        }
        let snow_target = set.snow.min(500) as usize;
        let n = &mut self.snow;
        if n.cnt <= snow_target {
            n.cnt = snow_target;
        }
        if n.cnt != 0 {
            let pl = ctr;
            let f19 = ground_below(cols, pl[0], pl[1] + 100.0, pl[2]);
            let sp_b8 = eye_vect2(eye, ctr, 500.0, 500.0);
            let sp_ac = eye_vect2(eye, ctr, 1000.0, 1000.0);
            if n.last.is_some_and(|l| vdist(l, eye) > 1500.0) {
                n.cnt = 0;
            }
            n.last = Some(eye);
            let mut pow = self.wind.as_ref().map_or(0.0, |w| w.pow);
            if set.blizzard {
                pow *= 1.2;
            }
            let mut sp94 = wvp;
            if stage == "R_SP127" {
                sp94 = [0.3, 0.0, 0.0];
                pow = 0.3;
            }
            let h = [ctr[0] - eye[0], 0.0, ctr[2] - eye[2]];
            let hl = vlen(h);
            let s58 = if hl != 0.0 { [h[0] / hl, 0.0, h[2] / hl] } else { [0.0; 3] };
            n.f84 = (-wv[0]) * s58[2] - (-wv[2]) * s58[0];
            let f20 = (wv[0] * s58[0] + wv[2] * s58[2]).abs();
            n.f80 = (1.0 - f20) * pow * (1.0 - (wv[1] + 0.3).abs()) * n.f84.abs();
            for i in (0..n.cnt).rev() {
                let gravity = -(2.0 + rng.f(6.5));
                let speed = 2.0 * (5 + (i & 15)) as f64;
                if n.flakes.len() <= i {
                    n.flakes.resize(i + 1, Flake::default());
                }
                let fl = &mut n.flakes[i];
                if fl.st == 0 {
                    fl.ws = speed;
                    fl.g = gravity;
                    fl.timer = 0;
                    fl.base = [sp_ac[0] + rng.fx(1100.0), sp_ac[1] + 1100.0, sp_ac[2] + rng.fx(1100.0)];
                    fl.pos = [sp_b8[0] + rng.fx(550.0), sp_b8[1] + 550.0, sp_b8[2] + rng.fx(550.0)];
                    fl.scale = 0.0;
                    fl.wx = rng.f(65536.0);
                    fl.wz = rng.f(65536.0);
                    fl.f30 = 0.0;
                    fl.st += 1;
                } else {
                    let tg = fl.ws - rng.fx(0.08);
                    ac(&mut fl.ws, tg, 0.5, 0.1, 0.01);
                    let mut s88 = sp94;
                    if vdist(eye, fl.pos) < 500.0 && fl.pos[1] < f19 + 250.0 {
                        s88[1] = (((f19 + 250.0) - fl.pos[1]) / 250.0).min(1.0) * 0.45;
                    }
                    let wx = ((fl.wx as i64 as i32) << 16 >> 16) as f64;
                    let wz = ((fl.wz as i64 as i32) << 16 >> 16) as f64;
                    let s4c = [s16cos(wx) * s16sin(wz), s16sin(wx), s16cos(wx) * s16cos(wz)];
                    fl.pos[0] += s88[0] * fl.ws;
                    fl.pos[2] += s88[2] * fl.ws;
                    fl.pos[1] += fl.g + s88[1] * fl.ws;
                    for k in 0..3 {
                        fl.pos[k] += s4c[k] * 5.3;
                    }
                    s88 = sp94;
                    if vdist(eye, fl.pos) < 500.0 && fl.base[1] < f19 + 250.0 {
                        s88[1] = (((f19 + 250.0) - fl.base[1]) / 250.0).min(1.0) * 0.35;
                    }
                    fl.base[0] += s88[0] * fl.ws;
                    fl.base[2] += s88[2] * fl.ws;
                    fl.base[1] += fl.g + s88[1] * fl.ws;
                    for k in 0..3 {
                        fl.base[k] += s4c[k] * 5.3;
                    }
                    let tx = fl.wx + rng.f(3000.0);
                    ac(&mut fl.wx, tx, 0.25, 1500.0, 0.001);
                    let tz = fl.wz + rng.f(3000.0);
                    ac(&mut fl.wz, tz, 0.25, 1500.0, 0.001);
                    if fl.timer == 0 {
                        if vdist(fl.pos, sp_b8) > 550.0 {
                            fl.timer = 10;
                            fl.ws = speed;
                            fl.g = gravity;
                            if vdist(fl.pos, sp_b8) > 600.0 {
                                fl.pos = [sp_b8[0] + rng.fx(550.0), sp_b8[1] + rng.fx(550.0), sp_b8[2] + rng.fx(550.0)];
                            } else {
                                let r = rng.fx(27.5);
                                let v = vec_to(fl.pos, sp_b8);
                                fl.pos = vadd(sp_b8, v, r + 550.0);
                            }
                        }
                    } else {
                        fl.timer -= 1;
                    }
                    if vdist(fl.base, sp_ac) > 1100.0 {
                        if vdist(fl.base, sp_ac) > 1150.0 {
                            fl.base = [sp_ac[0] + rng.fx(1100.0), sp_ac[1] + rng.fx(1100.0), sp_ac[2] + rng.fx(1100.0)];
                        } else {
                            let r = rng.fx(55.0);
                            let v = vec_to(fl.base, sp_ac);
                            fl.base = vadd(sp_ac, v, r + 1100.0);
                        }
                    }
                }
                let mut s = (vdist(fl.pos, eye) / 100.0).min(1.0) * 0.4;
                let db = vdist(fl.pos, sp_b8);
                if db > 300.0 {
                    s *= ((550.0 - db) / 250.0).max(0.0);
                }
                if i >= snow_target {
                    ac(&mut fl.scale, 0.0, 0.2, 0.1, 0.01);
                } else {
                    fl.scale = s;
                }
                let gone = (i >= snow_target) && fl.scale < 0.01 && i == n.cnt - 1;
                if (stage == "R_SP127" && fl.pos[2] > -340.0) || (stage == "F_SP127" && fl.pos[2] > 9800.0) {
                    fl.scale = 0.0;
                }
                let mut s2 = (vdist(fl.base, eye) / 100.0).min(1.0) * 0.38;
                let db2 = vdist(fl.base, sp_ac);
                if db2 > 850.0 {
                    s2 *= ((1100.0 - db2) / 250.0).max(0.0);
                }
                if i >= snow_target {
                    ac(&mut fl.f30, 0.0, 0.2, 0.1, 0.01);
                } else {
                    fl.f30 = s2;
                }
                if (stage == "R_SP127" && fl.base[2] > -340.0) || (stage == "F_SP127" && fl.base[2] > 9800.0) {
                    fl.f30 = 0.0;
                }
                if gone {
                    n.cnt -= 1;
                }
            }
            if !set.blizzard {
                ac(&mut self.fub, 0.0, 0.25, 0.1, 0.001);
            } else {
                ac(&mut self.fub, 1.0, 0.25, 0.1, 0.001);
            }
        }
        let rr = &mut self.rain;
        if let Some((ir, inside)) = set.inn_rain.filter(|_| set.rain != 0) {
            if inside {
                rr.status = 1;
            } else if ((eye[0] - ir[0]).powi(2) + (eye[2] - ir[1]).powi(2)).sqrt() < ir[2] {
                rr.status = 0;
            }
        }
        let tg = if rr.status & 1 != 0 { 0.0 } else if rr.status & 2 != 0 { 200.0 } else { 255.0 };
        ac(&mut self.sib, tg, 0.2, 30.0, 0.001);
    }
}

pub fn particle_color_bg(env: &Env, p: &Pal, pos: V3, hour: f64) -> [f64; 3] {
    let stage = env.stage_name.to_ascii_uppercase();
    let sun_moon = !env.twilight && !stage.starts_with("D_MN07") && !stage.starts_with("D_MN09") && stage != "F_SP200";
    let t = (hour.rem_euclid(24.0)) * 15.0;
    let rm = env.rooms.get(&env.room);
    let lg = rm.and_then(|r| r.chunks.get("LGHT").copied());
    let n_l = lg.map_or(0, |l| l.count);
    let mut cand: Vec<(f64, [f64; 3])> = Vec::new();
    for i in 0..6 {
        let mut col = p.plight[i].map(|x| (x as f64 * 255.0).round());
        let mut key = 1e8;
        if sun_moon && i <= 1 {
            key = if (90.0..=285.0).contains(&t) { if i == 0 { 1.0 } else { 2.0 } } else if i == 0 { 2.0 } else { 1.0 };
            if stage == "F_SP114" {
                col = [col[0].max(15.0), col[1].max(17.0), col[2].max(20.0)];
            }
        } else {
            if i >= n_l {
                col = [0.0; 3];
            }
            if col[0] != 0.0 || col[1] != 0.0 || col[2] != 0.0 {
                let (rm, lg) = (rm.expect("room"), lg.expect("lght"));
                let o = lg.off + 0x1C * i;
                let lp = [f32_(&rm.d, o), f32_(&rm.d, o + 4), f32_(&rm.d, o + 8)];
                let rf = 190.0 * f32_(&rm.d, o + 12);
                key = vdist(pos, lp).max(1e-13);
                let f = if rf > 0.0 { rf / key } else { 0.0 };
                if f < 1.0 {
                    col = col.map(|x| (x * f).trunc());
                } else {
                    key = 5.0;
                }
            }
        }
        if key < 1e8 {
            cand.push((key, col));
        }
    }
    cand.sort_by(|a, b| a.0.total_cmp(&b.0));
    let top: Vec<_> = cand.into_iter().take(3).collect();
    const PT: [[f64; 3]; 4] = [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.7, 0.3, 0.0], [0.6, 0.3, 0.1]];
    let pt = PT[top.len()];
    let mut l = [0.0; 3];
    for (k, (_, c)) in top.iter().enumerate() {
        for ch in 0..3 {
            l[ch] += (c[ch] * pt[k]).trunc();
        }
    }
    let new_amb = |c: [f64; 3]| -> [f64; 3] {
        let mut r = c.map(|x| (x * 4.0).trunc());
        for k in 0..3 {
            if r[k] > 255.0 {
                let f = 255.0 / r[k];
                r = r.map(|x| (x * f).trunc());
            }
        }
        r
    };
    let a3 = new_amb(l);
    let b2 = new_amb(p.bg_amb_col[0].map(|x| (x as f64 * 255.0).round()));
    let mut m = [0.0; 3];
    for ch in 0..3 {
        m[ch] = (0.8 * b2[ch] + 1.2 * a3[ch]).trunc();
    }
    for k in 0..3 {
        if m[k] > 255.0 {
            let f = 255.0 / m[k];
            m = m.map(|x| (x * f).trunc());
        }
    }
    m.map(|x| ((x as i64) & 255) as f64)
}

pub struct DrawIn<'a> {
    pub eye: V3,
    pub at: V3,
    pub view: [f32; 16],
    pub fov_deg: f64,
    pub frame: usize,
    pub twilight: bool,
    pub pal: Option<&'a Pal>,
    pub hour: f64,
}

fn quad_out(out: &mut Vec<f32>, p: &[V3; 4], c: [f64; 4], uv: f64) {
    const U: [[f64; 2]; 4] = [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]];
    for k in [0, 1, 2, 0, 2, 3] {
        out.extend_from_slice(&[p[k][0] as f32, p[k][1] as f32, p[k][2] as f32, c[0] as f32, c[1] as f32, c[2] as f32, c[3] as f32, (U[k][0] * uv) as f32, (U[k][1] * uv) as f32]);
    }
}

fn rot_z(v: V3, a: f64) -> V3 {
    [v[0] * a.cos() - v[1] * a.sin(), v[0] * a.sin() + v[1] * a.cos(), v[2]]
}

impl Weather {
    pub fn draw(&mut self, set: &WeatherSet, env: &Env, d: &DrawIn) -> Vec<FxBatch> {
        let mut out = Vec::new();
        if self.rain.cnt == 0 && self.snow.cnt == 0 {
            return out;
        }
        let saved = self.r.clone();
        let eye = d.eye;
        let fwd = vec_to(eye, d.at);
        let cx = |v: V3| {
            let r = cam_rot(&d.view, [v[0] as f32, v[1] as f32, v[2] as f32]);
            [r[0] as f64, r[1] as f64, r[2] as f64]
        };
        let stage = env.stage_name.to_ascii_uppercase();
        let room = env.room;
        let fovf = d.fov_deg / 45.0;
        let wvp = self.wind.as_ref().map_or([0.0; 3], |w| [w.x * w.pow, w.y * w.pow, w.z * w.pow]);
        if self.rain.cnt != 0 && set.snow == 0 {
            let away = stage == "F_SP113" && room == 1 && (eye[2] < 5100.0 || (eye[0] < -3250.0 && eye[1] < -50.0) || (eye[0] < -2700.0 && eye[2] > 15750.0));
            if !set.no_splash && !away {
                let fade = if fwd[1] > 0.0 { if fwd[1] < 0.5 { 1.0 - fwd[1] / 0.5 } else { 0.0 } } else { 1.0 };
                let al = (self.sib * fade).floor() / 255.0;
                let ev = eye_vect(eye, d.at, 7000.0, 4000.0);
                let sc = (fovf * fovf).min(1.0);
                let mut v = Vec::new();
                for _ in 0..(set.rain >> 1) {
                    let sz = sc * (15.0 + self.r.f(10.0));
                    let c = [ev[0] + self.r.fx(3600.0), ev[1] + self.r.fx(1500.0), ev[2] + self.r.fx(3600.0)];
                    quad_out(&mut v, &[[c[0] - sz, c[1], c[2] - sz], [c[0] + sz, c[1], c[2] - sz], [c[0] + sz, c[1], c[2] + sz], [c[0] - sz, c[1], c[2] + sz]], [1.0; 4], 2.0);
                }
                if al > 0.0 && !v.is_empty() {
                    let sc0 = [180.0 / 255.0, 200.0 / 255.0, 200.0 / 255.0];
                    out.push(FxBatch {
                        mode: 2,
                        blend: FxBlend::Add,
                        depth: FxDepth::GreaterEqual,
                        tex: [Some(("txa_ring_a_32hafe".into(), true)), None, None],
                        c0: [sc0[0], sc0[1], sc0[2], al as f32],
                        c1: [sc0[0], sc0[1], sc0[2], 1.0],
                        verts: v,
                    });
                }
            }
            let k = if d.twilight { 34.0 } else if stage == "D_MN07A" { 9.0 } else { 20.0 };
            let side = cx([1.5, 0.0, 0.0]);
            let dm = [self.rain.d[0] * self.rain.d_mul, self.rain.d[1] * self.rain.d_mul, self.rain.d[2] * self.rain.d_mul];
            const ADD: [V3; 4] = [[150.0, 0.0, 0.0], [0.0, 150.0, 150.0], [150.0, 320.0, 150.0], [45.0, 480.0, 45.0]];
            let mut v = Vec::new();
            for i in 0..self.rain.cnt {
                let Some(dd) = self.rain.drops.get(i).cloned() else { continue };
                if dd.alpha <= 0.0 {
                    continue;
                }
                let al = (k * dd.alpha).trunc().min(255.0) / 255.0;
                let p = vadd(dd.base, dd.pos, 1.0);
                let dist = (0.1 + vdist(p, eye) / 1500.0).min(1.0);
                let sp = 5.0 + 70.0 * dist;
                let t0 = sp * (0.08 * (i & 7) as f64 + (10.0 * dm[0] + wvp[0] * (1.0 + self.r.f(0.25))));
                let t1 = sp * (-2.0 + (dm[1] + wvp[1] * (1.0 + self.r.f(0.25))));
                let t2 = sp * (0.08 * (i & 3) as f64 + (10.0 * dm[2] + wvp[2] * (1.0 + self.r.f(0.25))));
                let tilt = [t0, t1, t2];
                let q = [
                    [p[0] + side[0] - tilt[0], p[1] + side[1] - tilt[1], p[2] + side[2] - tilt[2]],
                    [p[0] - side[0] - tilt[0], p[1] - side[1] - tilt[1], p[2] - side[2] - tilt[2]],
                    [p[0] - side[0], p[1] - side[1], p[2] - side[2]],
                    [p[0] + side[0], p[1] + side[1], p[2] + side[2]],
                ];
                if al > 0.0 {
                    for a in ADD {
                        let qq = q.map(|x| [x[0] + a[0], x[1] + a[1], x[2] + a[2]]);
                        quad_out(&mut v, &qq, [1.0, 1.0, 1.0, al], 1.0);
                    }
                }
            }
            if !v.is_empty() {
                out.push(FxBatch { mode: 3, blend: FxBlend::Alpha, depth: FxDepth::LessEqual, tex: [Some(("ball32_i4".into(), false)), None, None], c0: [0.0; 4], c1: [0.0; 4], verts: v });
            }
        }
        if self.snow.cnt != 0 {
            if let Some(p) = d.pal {
                let s60 = particle_color_bg(env, p, eye, d.hour);
                let c1 = s60.map(|x| (127.5 + 0.5 * x) / 255.0);
                let bl = set.blizzard;
                let copies = if bl || self.fub > 0.0 { 2 } else { 1 };
                let rot = ((5 * d.frame) % 720) as f64 * std::f64::consts::PI / 180.0;
                const ADD: [V3; 2] = [[0.0, 0.0, 0.0], [50.0, 50.0, 50.0]];
                let fz = fovf.min(1.0);
                let cr = |v: V3| cx(rot_z(v, rot));
                let mut v = Vec::new();
                for i in 0..self.snow.cnt {
                    for j in 0..2 {
                        let Some(fl) = self.snow.flakes.get(i) else { continue };
                        if fl.st == 0 {
                            continue;
                        }
                        let wob = 1.5 + ((i & 15) as f64 / 15.0) * s16sin((d.frame & 0xFFFF) as f64);
                        let f29 = 0.3 * ((i & 15) as f64 / 15.0);
                        let col = s60.map(|x| (255.0 * f29 + x * (1.0 - f29)).trunc() / 255.0);
                        let (p, s, mut a) = if j == 0 {
                            (fl.pos, fl.scale, 180.0 * (fl.scale * 0.8 + f29))
                        } else {
                            (fl.base, fl.f30, self.fub * (220.0 * (0.8 * fl.f30 + f29)))
                        };
                        if stage == "D_MN11" && room == 4 && ((p[0] > 2079.0 && p[0] < 3013.0 && p[1] < 864.0 && p[2] > -6000.0 && p[2] < -4145.0) || p[0] < -2960.0 || p[2] > -880.0 || p[2] < -6000.0 || (p[2] < -4920.0 && p[1] < 864.0 && p[0] < -2000.0)) {
                            continue;
                        }
                        a = ((a.trunc() as i64) & 255) as f64;
                        if a <= 0.0 {
                            continue;
                        }
                        let s3c = (s - s * s) + s;
                        let s38 = 2.0 * (i as f64 / 500.0) * self.snow.f80;
                        let s68 = (fz * (vdist(eye, p) / 1000.0)).min(1.0);
                        let vv = s68 * (s3c * (4.0 + ((if bl { 14.0 } else { 10.0 }) * ((i & 15) as f64 / 15.0)).trunc()));
                        let q = [[vv, vv - s38], [-vv, vv], [-vv, -vv], [vv, -vv - s38]].map(|xy| vadd(p, cr([xy[0], xy[1], 0.0]), 1.0));
                        for kk in 0..copies {
                            let qq = q.map(|x| [x[0] + wob * ADD[kk][0], x[1] + wob * ADD[kk][1], x[2] + wob * ADD[kk][2]]);
                            quad_out(&mut v, &qq, [col[0], col[1], col[2], a / 255.0], 1.0);
                        }
                    }
                }
                if !v.is_empty() {
                    out.push(FxBatch {
                        mode: 4,
                        blend: FxBlend::Add,
                        depth: FxDepth::LessEqual,
                        tex: [Some(("snow_tex".into(), false)), None, None],
                        c0: [0.0; 4],
                        c1: [c1[0] as f32, c1[1] as f32, c1[2] as f32, 1.0],
                        verts: v,
                    });
                }
            }
        }
        self.r = saved;
        out
    }
}
