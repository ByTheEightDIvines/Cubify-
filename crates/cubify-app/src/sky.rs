use crate::env::{EnvState, SunColors};

pub const WARM: usize = 300;

#[derive(Clone, Debug, Default)]
pub struct SunSim {
    pub alpha: f32,
    pub vis: f32,
    pub f6c: f32,
    pub peek: [u8; 5],
    pub bak: f32,
    pub df: f32,
    pub pulse: f32,
}

#[derive(Clone, Debug)]
pub struct Now {
    pub act: f32,
    pub bg: f32,
    pub fog: f32,
    pub vr: f32,
}

#[derive(Clone, Debug)]
pub struct Wsim {
    /// The web viewer: which stage and weather this is of, and how many game frames are owed.
    pub place: String,
    pub due: f32,
    pub key: String,
    pub frame: usize,
    pub sun: SunSim,
    pub now: Now,
    pub rot1: u16,
    pub rot2: u16,
    pub weather: crate::weather::Weather,
}

impl Default for Wsim {
    fn default() -> Self {
        let mut weather = crate::weather::Weather::default();
        weather.rain = Default::default();
        Self { key: String::new(), place: String::new(), due: 0.0, frame: 0, sun: SunSim::default(), now: Now { act: 1.0, bg: 1.0, fog: 1.0, vr: 1.0 }, rot1: 0, rot2: 0, weather }
    }
}

pub fn add_calc(v: &mut f32, target: f32, scale: f32, max_step: f32, min_step: f32) {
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

fn norm(a: [f32; 3]) -> [f32; 3] {
    let l = (a[0] * a[0] + a[1] * a[1] + a[2] * a[2]).sqrt();
    if l == 0.0 {
        a
    } else {
        [a[0] / l, a[1] / l, a[2] / l]
    }
}

pub fn project_fb(vp: &[f32; 16], p: [f32; 3], w: f32, h: f32) -> (f32, f32, bool) {
    let x = vp[0] * p[0] + vp[4] * p[1] + vp[8] * p[2] + vp[12];
    let y = vp[1] * p[0] + vp[5] * p[1] + vp[9] * p[2] + vp[13];
    let ww = vp[3] * p[0] + vp[7] * p[1] + vp[11] * p[2] + vp[15];
    let asp = w / h;
    let wf = 448.0 * asp;
    let min_x = (608.0 - wf) / 2.0;
    if ww <= 0.0 {
        return (1e6, 1e6, false);
    }
    (min_x + (x / ww * 0.5 + 0.5) * wf, (0.5 - y / ww * 0.5) * 448.0, true)
}

pub struct World<'a> {
    pub eye: [f32; 3],
    pub vp: [f32; 16],
    pub size: [f32; 2],
    pub hour: f32,
    pub stage_name: &'a str,
    pub twilight: bool,
    pub rain: u32,
    pub snow: u32,
    pub pat: usize,
    pub stage_type: u32,
    pub stag_arg0: u32,
    pub lens: bool,
    pub at: [f32; 3],
    pub env: &'a crate::env::Env,
    pub cols: &'a [crate::weather::Collision],
    pub roofs: &'a crate::weather::Roofs,
}

impl Wsim {
    pub fn step(&mut self, w: &World, state: Option<&EnvState>, occ: &mut dyn FnMut(f32, f32) -> bool) {
        self.frame += 1;
        let (wv, wvp) = self.weather.wind_step(w.env);
        let t = (w.hour.rem_euclid(24.0)) * 15.0;
        let stage = w.stage_name.to_ascii_uppercase();
        let eye = w.eye;
        let mut tgt = Now { act: 1.0, bg: 1.0, fog: 1.0, vr: 1.0 };
        if let Some(s) = state.filter(|_| !w.twilight) {
            let sun = &mut self.sun;
            let sd = norm(s.sun);
            let sun_pos = [eye[0] + sd[0] * 8000.0, eye[1] + sd[1] * 8000.0, eye[2] + sd[2] * 8000.0];
            let mut hy = ((sun_pos[1] - eye[1]) / 8000.0).clamp(0.0, 1.0);
            hy = (1.0 - hy) * (1.0 - hy);
            let pulse = 1.0 - hy;
            let (mut n_pv, mut n_cv, mut culled, mut sp) = (0, 0, 0, 0.0f32);
            if t > 77.5 && t < 285.0 && w.rain < 20 && stage != "F_SP200" && stage != "D_MN09B" {
                add_calc(&mut sun.alpha, 1.0, 0.05, 0.1, 0.00001);
                let (px, py, _) = project_fb(&w.vp, sun_pos, w.size[0], w.size[1]);
                const CHK: [[f32; 2]; 5] = [[0.0, 0.0], [-10.0, -20.0], [10.0, 20.0], [-20.0, 10.0], [20.0, -10.0]];
                for i in 0..5 {
                    let (cx, cy) = (px - CHK[i][0], py - CHK[i][1]);
                    if cx > 0.0 && cx < 608.0 && cy > 0.0 && cy < 458.0 {
                        if sun.peek[i] != 0 {
                            n_pv += 1;
                            if i == 0 {
                                n_cv += 1;
                            }
                        }
                        sun.peek[i] = u8::from(occ(cx, cy));
                    } else {
                        sun.peek[i] = 0;
                        culled += 1;
                    }
                }
                if culled != 0 && n_pv != 0 && n_cv != 0 {
                    n_cv = 1;
                    n_pv = 5;
                }
                let mut df = (((px - 304.0).powi(2) + (py - 224.0).powi(2)).sqrt() / 450.0).min(1.0);
                df = 1.0 - df;
                sp = df * df;
                sun.df = 1.0 - sp;
            } else {
                add_calc(&mut sun.alpha, 0.0, 0.1, 0.05, 0.001);
                n_pv = 0;
            }
            if w.pat != 0 || w.snow > 10 {
                n_cv = 0;
                n_pv = 0;
            }
            if w.stage_type == 2 {
                n_cv = 0;
                n_pv = 0;
            }
            if n_cv != 0 {
                if n_pv == 4 {
                    add_calc(&mut sun.vis, 1.0, 0.5, 0.5, 0.01);
                } else {
                    add_calc(&mut sun.vis, 1.0, 0.2, 0.3, 0.001);
                }
            } else if n_pv < 1 {
                add_calc(&mut sun.vis, 0.0, 0.5, 0.5, 0.001);
            } else {
                add_calc(&mut sun.vis, 0.0, 0.2, 0.3, 0.001);
            }
            let in_sky = sun.vis <= 0.0;
            if sd[1] > 0.0 && !in_sky && w.stag_arg0 != 0 && w.lens {
                if (sp - sun.bak).abs() < 0.3 {
                    tgt.act = 1.0 - sp * sun.vis;
                    tgt.bg = tgt.act;
                    tgt.fog = 1.0 - pulse * (sp * sun.vis);
                    tgt.vr = 1.0 - 0.8 * (pulse * (sp * sun.vis));
                }
                sun.bak = sp;
            }
            if t < 255.0 && w.pat == 0 {
                add_calc(&mut sun.f6c, 1.0, 0.1, 0.01, 0.0001);
            } else {
                add_calc(&mut sun.f6c, 0.0, 0.5, 0.1, 0.001);
            }
            sun.pulse = pulse;
        }
        add_calc(&mut self.now.act, tgt.act, 0.5, 0.25, 0.01);
        add_calc(&mut self.now.bg, tgt.bg, 0.5, 0.25, 0.01);
        add_calc(&mut self.now.fog, tgt.fog, 0.5, 0.25, 0.01);
        add_calc(&mut self.now.vr, tgt.vr, 0.5, 0.25, 0.01);
        self.rot1 = self.rot1.wrapping_add(8);
        self.rot2 = self.rot2.wrapping_sub(14);
        let f = |v: [f32; 3]| [v[0] as f64, v[1] as f64, v[2] as f64];
        self.weather.step(&w.env.weather, w.env, w.cols, w.roofs, f(eye), f(w.at), wv, wvp);
    }
}

#[derive(Clone, Debug)]
pub struct SkyState {
    pub sun_pos: [f32; 3],
    pub vis: f32,
    pub dist_falloff: f32,
    pub pulse: f32,
    pub glare: f32,
    pub scale: f32,
    pub colors: SunColors,
    pub sun_mtx: [f32; 16],
    pub draw_sun: bool,
    pub moon_alpha: f32,
    pub star_n: usize,
}

pub struct SkyInputs<'a> {
    pub eye: [f32; 3],
    pub hour: f32,
    pub twilight: bool,
    pub pat: usize,
    pub stage_name: &'a str,
    pub stag_arg0: u32,
    pub room_vrbox: bool,
}

const fn _c(r: f32, g: f32, b: f32) -> [f32; 3] {
    [r, g, b]
}

fn parcent(a: f32, b: f32, x: f32) -> f32 {
    ((x - b) / (a - b)).clamp(0.0, 1.0)
}

pub fn sky_state(i: &SkyInputs, s: &EnvState, ws: &Wsim) -> SkyState {
    let t = (i.hour.rem_euclid(24.0)) * 15.0;
    let eye = i.eye;
    let sd = norm(s.sun);
    let sun_pos = [eye[0] + sd[0] * 8000.0, eye[1] + sd[1] * 8000.0, eye[2] + sd[2] * 8000.0];
    let w = &ws.sun;
    let sun_alpha = w.alpha;
    let c1: [[f32; 3]; 3] = [_c(255.0, 255.0, 253.0), _c(255.0, 255.0, 255.0), _c(255.0, 255.0, 253.0)];
    let c2: [[f32; 3]; 3] = [_c(255.0, 110.0, 43.0), _c(156.0, 121.0, 92.0), _c(255.0, 78.0, 0.0)];
    let (pc, a, b) = if t < 180.0 {
        (if t < 90.0 { 0.0 } else if t < 105.0 { parcent(105.0, 90.0, t) } else { 1.0 }, 0, 1)
    } else {
        (if t < 247.5 { 1.0 } else if t < 270.0 { 1.0 - parcent(270.0, 247.5, t) } else { 0.0 }, 2, 1)
    };
    let lerp3 = |x: [f32; 3], y: [f32; 3], f: f32| [(x[0] + f * (y[0] - x[0])) / 255.0, (x[1] + f * (y[1] - x[1])) / 255.0, (x[2] + f * (y[2] - x[2])) / 255.0];
    let sun_col = lerp3(c1[a], c1[b], pc);
    let sun_col2 = lerp3(c2[a], c2[b], pc);
    let (vis, dist_falloff) = (w.vis, w.df);
    let scale = if t < 255.0 {
        let f = 1.0 - dist_falloff;
        1.0 + if vis > 0.0 { vis * 0.4 * f * f } else { 0.0 }
    } else {
        1.0 + 0.2 * if t < 270.0 { parcent(270.0, 240.0, t) } else { 1.0 }
    };
    let sunset = if t > 255.0 || t < 97.5 { 1.0 } else { 0.0 };
    let d = [sun_pos[0] - eye[0], sun_pos[1] - eye[1], sun_pos[2] - eye[2]];
    let ang_y = d[0].atan2(d[2]);
    let ang_x = d[1].atan2((d[0] * d[0] + d[2] * d[2]).sqrt());
    let rx = std::f32::consts::PI - ang_x;
    let (cy, sy, cx, sx, sc) = (ang_y.cos(), ang_y.sin(), rx.cos(), rx.sin(), scale);
    let sun_mtx = [cy * sc, 0.0, -sy * sc, 0.0, sy * sx * sc, cx * sc, cy * sx * sc, 0.0, sy * cx * sc, -sx * sc, cy * cx * sc, 0.0, sun_pos[0], sun_pos[1], sun_pos[2], 1.0];
    let mut moon_alpha = 0.0;
    if t > 285.0 || t < 67.5 {
        let al = (sun_pos[1] - eye[1]) / -8000.0;
        moon_alpha = (al * al * 6.0).min(1.0);
    }
    let mut dens = if t >= 330.0 || t < 45.0 {
        1.0
    } else if t > 285.0 {
        1.0 - (330.0 - t) / 45.0
    } else if t < 75.0 {
        (75.0 - t) / 30.0
    } else {
        0.0
    };
    let sn = i.stage_name.to_ascii_uppercase();
    if i.pat != 0 {
        dens = 0.0;
    }
    if sn == "F_SP200" {
        dens = 1.0;
    }
    let star_n = ((if ["F_SP121", "F_SP122", "F_SP128"].contains(&sn.as_str()) { 500.0 } else { 1200.0 }) * dens).floor() as usize;
    let stars_on = i.room_vrbox && sn != "D_MN09" && sn != "D_MN09A";
    let dark = i.twilight;
    SkyState {
        sun_pos,
        vis: if dark { 0.0 } else { vis },
        dist_falloff,
        pulse: w.pulse,
        glare: w.f6c,
        scale,
        colors: SunColors { sun_col, sun_col2, sun_alpha: if dark { 0.0 } else { sun_alpha }, sunset },
        sun_mtx,
        draw_sun: !dark && i.stag_arg0 != 0 && sun_alpha > 0.0,
        moon_alpha: if dark { 0.0 } else { moon_alpha },
        star_n: if stars_on && !dark { star_n } else { 0 },
    }
}

pub fn glare_env(e: &EnvState, n: &Now) -> EnvState {
    if n.act == 1.0 && n.bg == 1.0 && n.fog == 1.0 && n.vr == 1.0 {
        return e.clone();
    }
    let m3 = |c: [f32; 3], f: f32| [c[0] * f, c[1] * f, c[2] * f];
    let m4 = |c: [f32; 4], f: f32| [c[0] * f, c[1] * f, c[2] * f, c[3]];
    let mut r = e.clone();
    r.p.actor_amb_col = m3(r.p.actor_amb_col, n.act * n.act);
    for i in 0..4 {
        r.p.bg_amb_col[i] = m3(r.p.bg_amb_col[i], n.bg);
    }
    for i in 0..6 {
        r.p.plight[i] = m3(r.p.plight[i], n.bg);
    }
    r.p.fog_col = m3(r.p.fog_col, n.fog);
    if let Some(s) = r.s.as_mut() {
        s.sky_col = m3(s.sky_col, n.vr);
        s.kumo_top_col = m3(s.kumo_top_col, n.vr);
        s.kumo_bottom_col = m3(s.kumo_bottom_col, n.vr);
        s.kumo_shadow_col = m4(s.kumo_shadow_col, n.vr);
        s.kasumi_outer_col = m4(s.kasumi_outer_col, n.vr);
        s.kasumi_inner_col = m4(s.kasumi_inner_col, n.vr);
    }
    r
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn add_calc_like_clib() {
        let mut v = 0.0;
        for _ in 0..300 {
            add_calc(&mut v, 1.0, 0.05, 0.1, 0.00001);
        }
        assert!((v - 1.0).abs() < 1e-3);
        let mut w = 0.5;
        add_calc(&mut w, 0.5, 0.5, 0.5, 0.01);
        assert_eq!(w, 0.5);
    }
}
