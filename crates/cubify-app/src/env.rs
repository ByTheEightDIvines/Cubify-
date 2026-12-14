use std::collections::HashMap;

use cubify_formats::bmd::Material;

#[derive(Clone, Copy, Debug)]
pub struct Chunk {
    pub count: usize,
    pub off: usize,
}

pub struct Dz {
    pub name: String,
    pub d: Vec<u8>,
    pub chunks: HashMap<String, Chunk>,
    pub order: HashMap<String, usize>,
    pub dirty: bool,
}

fn u8_(d: &[u8], o: usize) -> u8 {
    d.get(o).copied().unwrap_or(0)
}
fn u32_(d: &[u8], o: usize) -> u32 {
    if o + 4 > d.len() {
        return 0;
    }
    u32::from_be_bytes([d[o], d[o + 1], d[o + 2], d[o + 3]])
}
fn f32_(d: &[u8], o: usize) -> f32 {
    f32::from_bits(u32_(d, o))
}

pub fn parse_dz(d: Vec<u8>, name: &str) -> Dz {
    let n = u32_(&d, 0) as usize;
    let mut chunks = HashMap::new();
    let mut order = HashMap::new();
    for i in 0..n.min(4096) {
        let o = 4 + 12 * i;
        if o + 12 > d.len() {
            break;
        }
        let tag: String = d[o..o + 4].iter().map(|&c| c as char).collect();
        order.entry(tag.clone()).or_insert(i);
        chunks.insert(tag, Chunk { count: u32_(&d, o + 4) as usize, off: u32_(&d, o + 8) as usize });
    }
    Dz { name: name.to_string(), d, chunks, order, dirty: false }
}

pub const LAYERCH: &[u8] = b"0123456789abcde";
const SCHEDULE: [[f32; 4]; 11] = [
    [0.0, 75.0, 5.0, 5.0], [75.0, 90.0, 5.0, 0.0], [90.0, 105.0, 0.0, 1.0], [105.0, 105.0, 1.0, 1.0], [105.0, 135.0, 1.0, 2.0],
    [135.0, 240.0, 2.0, 2.0], [240.0, 255.0, 2.0, 3.0], [255.0, 270.0, 3.0, 3.0], [270.0, 285.0, 3.0, 4.0], [285.0, 300.0, 4.0, 5.0],
    [300.0, 360.0, 5.0, 5.0],
];

#[derive(Clone, Debug, Default)]
pub struct Pal {
    pub actor_amb_col: [f32; 3],
    pub bg_amb_col: [[f32; 3]; 4],
    pub plight: [[f32; 3]; 6],
    pub fog_col: [f32; 3],
    pub fog_start_z: f32,
    pub fog_end_z: f32,
    pub vrboxcol_id: u8,
    pub bg_light_influence: f32,
    pub cloud_shadow_density: f32,
    pub bloom_tbl_id: u8,
    pub bg_amb_alpha: [f32; 4],
}

#[derive(Clone, Debug, Default)]
pub struct Vrb {
    pub sky_col: [f32; 3],
    pub kumo_top_col: [f32; 3],
    pub kumo_bottom_col: [f32; 3],
    pub kumo_shadow_col: [f32; 4],
    pub kasumi_outer_col: [f32; 4],
    pub kasumi_inner_col: [f32; 4],
}

fn rgb3(d: &[u8], o: usize) -> [f32; 3] {
    [u8_(d, o) as f32 / 255.0, u8_(d, o + 1) as f32 / 255.0, u8_(d, o + 2) as f32 / 255.0]
}
fn rgba4(d: &[u8], o: usize) -> [f32; 4] {
    let c = rgb3(d, o);
    [c[0], c[1], c[2], u8_(d, o + 3) as f32 / 255.0]
}

fn read_pal(d: &[u8], o: usize) -> Pal {
    Pal {
        actor_amb_col: rgb3(d, o),
        bg_amb_col: [rgb3(d, o + 0x03), rgb3(d, o + 0x06), rgb3(d, o + 0x09), rgb3(d, o + 0x0C)],
        plight: [rgb3(d, o + 0x0F), rgb3(d, o + 0x12), rgb3(d, o + 0x15), rgb3(d, o + 0x18), rgb3(d, o + 0x1B), rgb3(d, o + 0x1E)],
        fog_col: rgb3(d, o + 0x21),
        fog_start_z: f32_(d, o + 0x24),
        fog_end_z: f32_(d, o + 0x28),
        vrboxcol_id: u8_(d, o + 0x2C),
        bg_light_influence: u8_(d, o + 0x2D) as f32,
        cloud_shadow_density: u8_(d, o + 0x2E) as f32,
        bloom_tbl_id: u8_(d, o + 0x30),
        bg_amb_alpha: [0.0, u8_(d, o + 0x31) as f32, u8_(d, o + 0x32) as f32, u8_(d, o + 0x33) as f32],
    }
}

fn read_vrb(d: &[u8], o: usize) -> Vrb {
    Vrb {
        sky_col: rgb3(d, o),
        kumo_top_col: rgb3(d, o + 0x03),
        kumo_bottom_col: rgb3(d, o + 0x06),
        kumo_shadow_col: rgba4(d, o + 0x09),
        kasumi_outer_col: rgba4(d, o + 0x0D),
        kasumi_inner_col: rgba4(d, o + 0x11),
    }
}

fn l3(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t]
}
fn l4(a: [f32; 4], b: [f32; 4], t: f32) -> [f32; 4] {
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t, a[3] + (b[3] - a[3]) * t]
}
fn ln(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

fn lerp_pal(a: &Pal, b: &Pal, t: f32) -> Pal {
    let mut r = a.clone();
    r.actor_amb_col = l3(a.actor_amb_col, b.actor_amb_col, t);
    for i in 0..4 {
        r.bg_amb_col[i] = l3(a.bg_amb_col[i], b.bg_amb_col[i], t);
        r.bg_amb_alpha[i] = ln(a.bg_amb_alpha[i], b.bg_amb_alpha[i], t);
    }
    for i in 0..6 {
        r.plight[i] = l3(a.plight[i], b.plight[i], t);
    }
    r.fog_col = l3(a.fog_col, b.fog_col, t);
    r.fog_start_z = ln(a.fog_start_z, b.fog_start_z, t);
    r.fog_end_z = ln(a.fog_end_z, b.fog_end_z, t);
    r.bg_light_influence = ln(a.bg_light_influence, b.bg_light_influence, t);
    r.cloud_shadow_density = ln(a.cloud_shadow_density, b.cloud_shadow_density, t);
    r
}

fn lerp_vrb(a: &Vrb, b: &Vrb, t: f32) -> Vrb {
    Vrb {
        sky_col: l3(a.sky_col, b.sky_col, t),
        kumo_top_col: l3(a.kumo_top_col, b.kumo_top_col, t),
        kumo_bottom_col: l3(a.kumo_bottom_col, b.kumo_bottom_col, t),
        kumo_shadow_col: l4(a.kumo_shadow_col, b.kumo_shadow_col, t),
        kasumi_outer_col: l4(a.kasumi_outer_col, b.kasumi_outer_col, t),
        kasumi_inner_col: l4(a.kasumi_inner_col, b.kasumi_inner_col, t),
    }
}

pub struct Env {
    pub on: bool,
    pub fog: bool,
    pub sunmoon: bool,
    pub hour: f32,
    pub pat: usize,
    pub layer: usize,
    pub room: usize,
    pub stage: Option<Dz>,
    pub rooms: HashMap<usize, Dz>,
    pub season: u32,
    pub twilight: bool,
    pub flash: f32,
    pub shine: f32,
    pub stage_name: String,
    pub has_sun: bool,
    pub actor_light: bool,
    pub switches: Vec<u8>,
    pub date: u32,
    pub lens: bool,
    pub weather: crate::weather::WeatherSet,
    pub other_dz: Vec<Dz>,
    pub place: Vec<crate::place::Placement>,
    pub place_show: bool,
    pub place_sel: Option<(usize, String, usize)>,
    pub extras: crate::place::Extras,
    pub skyfx: bool,
    pub senses: bool,
    pub lantern: bool,
    pub lake_dry: bool,
    pub collision: crate::colview::ColState,
}

impl Default for Env {
    fn default() -> Self {
        Self {
            on: true,
            fog: true,
            sunmoon: true,
            hour: 12.0,
            pat: 0,
            layer: 0,
            room: 0,
            stage: None,
            rooms: HashMap::new(),
            other_dz: Vec::new(),
            place: Vec::new(),
            place_show: true,
            place_sel: None,
            extras: crate::place::Extras { wall_slots: 1, ..Default::default() },
            skyfx: true,
            senses: false,
            lantern: false,
            lake_dry: false,
            season: 1,
            twilight: false,
            flash: 0.0,
            shine: 1.0,
            stage_name: String::new(),
            has_sun: false,
            actor_light: true,
            switches: Vec::new(),
            date: 0,
            lens: true,
            weather: Default::default(),
            collision: Default::default(),
        }
    }
}

#[derive(Clone, Debug)]
pub struct EnvState {
    pub p: Pal,
    pub s: Option<Vrb>,
    pub sun: [f32; 3],
    pub moon: [f32; 3],
    pub ratio: f32,
    pub psel: usize,
    pub pids: [u8; 2],
    #[allow(dead_code)]
    pub bloom_ids: [u8; 2],
}

impl Env {
    fn env_tag(&self, base: &str) -> Option<Chunk> {
        let st = self.stage.as_ref()?;
        let ch = &st.chunks;
        let mut env_layer = self.layer;
        if let Some(e) = ch.get("EVLY") {
            if self.room < e.count {
                env_layer = u8_(&st.d, e.off + 15 * self.room + self.layer) as usize;
            }
        }
        let t = format!("{base}{}", LAYERCH.get(env_layer).map(|&c| c as char).unwrap_or('0'));
        if let Some(c) = ch.get(&t) {
            return Some(*c);
        }
        let alts: &[&str] = match base {
            "Env" => &["EnvR"],
            "Col" => &["Colo"],
            "PAL" => &["Pale"],
            "VRB" => &["Virt"],
            _ => &[],
        };
        for a in alts {
            if let Some(c) = ch.get(*a) {
                return Some(*c);
            }
        }
        ch.get(&format!("{base}0")).copied()
    }

    pub fn state(&self) -> Option<EnvState> {
        let st = self.stage.as_ref()?;
        if !self.on {
            return None;
        }
        let (env, col, pal) = (self.env_tag("Env")?, self.env_tag("Col")?, self.env_tag("PAL")?);
        let vrb = self.env_tag("VRB");
        let d = &st.d;
        let ei = self.room.min(env.count.saturating_sub(1));
        let mut psel = u8_(d, env.off + 0x41 * ei + self.pat) as usize;
        if psel > 250 {
            psel = 0;
        }
        psel = psel.min(col.count.saturating_sub(1));
        let co = col.off + 0xC * psel;
        let t = (self.hour.rem_euclid(24.0)) * 15.0;
        let mut sc = SCHEDULE[SCHEDULE.len() - 1];
        for s in SCHEDULE {
            if t >= s[0] && t <= s[1] {
                sc = s;
                break;
            }
        }
        let mut ratio = 0.0;
        if sc[1] != sc[0] {
            ratio = (1.0 - (sc[1] - t) / (sc[1] - sc[0])).clamp(0.0, 1.0);
        }
        let pid0 = u8_(d, co + sc[2] as usize);
        let pid1 = u8_(d, co + sc[3] as usize);
        let pmax = pal.count.saturating_sub(1);
        let p0 = read_pal(d, pal.off + 0x34 * (pid0 as usize).min(pmax));
        let p1 = read_pal(d, pal.off + 0x34 * (pid1 as usize).min(pmax));
        let p = lerp_pal(&p0, &p1, ratio);
        let s = vrb.map(|v| {
            let vmax = v.count.saturating_sub(1);
            let s0 = read_vrb(d, v.off + 0x15 * (p0.vrboxcol_id as usize).min(vmax));
            let s1 = read_vrb(d, v.off + 0x15 * (p1.vrboxcol_id as usize).min(vmax));
            lerp_vrb(&s0, &s1, ratio)
        });
        let ang = |tt: f32| -> f32 {
            if (90.0..=270.0).contains(&tt) {
                return (tt - 90.0) / 180.0 * 150.0 + 105.0;
            }
            let a = if tt < 90.0 { tt + 360.0 } else { tt };
            let a = (a - 270.0) / 180.0 * 210.0 + 255.0;
            if a > 360.0 {
                a - 360.0
            } else {
                a
            }
        };
        let dir = |a: f32| -> [f32; 3] {
            let r = a.to_radians();
            [r.sin() * 80000.0, -r.cos() * 80000.0, r.cos() * -48000.0]
        };
        Some(EnvState {
            sun: dir(ang(t)),
            moon: dir(ang((t + 180.0) % 360.0)),
            bloom_ids: [p0.bloom_tbl_id, p1.bloom_tbl_id],
            p,
            s,
            ratio,
            psel,
            pids: [pid0, pid1],
        })
    }

    pub fn stage_type(&self) -> u32 {
        match self.stage.as_ref().and_then(|st| st.chunks.get("STAG").map(|c| (st, *c))) {
            Some((st, c)) => (u32_(&st.d, c.off + 0x0C) >> 16) & 7,
            None => 0,
        }
    }

    pub fn stag_arg0(&self) -> u32 {
        match self.stage.as_ref().and_then(|st| st.chunks.get("STAG").map(|c| (st, *c))) {
            Some((st, c)) => (u32_(&st.d, c.off + 0x0C) >> 20) & 0xFF,
            None => 0,
        }
    }

    pub fn room_vrbox_switch(&self) -> bool {
        let Some(st) = self.stage.as_ref() else { return true };
        let Some(c) = st.chunks.get("RTBL") else { return true };
        if self.room >= c.count {
            return true;
        }
        let p = u32_(&st.d, c.off + 4 * self.room) as usize;
        u8_(&st.d, p + 2) & 8 != 0
    }

    /// Every palette entry (all PAL/Pale chunks of the stage file): (chunk, index, fog start, fog end).
    pub fn fog_table(&self) -> Vec<(String, usize, f32, f32)> {
        let Some(st) = self.stage.as_ref() else { return Vec::new() };
        let mut tags: Vec<&String> = st.chunks.keys().filter(|t| t.starts_with("PAL") || t.as_str() == "Pale").collect();
        tags.sort();
        let mut out = Vec::new();
        for t in tags {
            let c = st.chunks[t];
            for i in 0..c.count {
                let o = c.off + 0x34 * i;
                if o + 0x34 <= st.d.len() {
                    out.push((t.clone(), i, f32_(&st.d, o + 0x24), f32_(&st.d, o + 0x28)));
                }
            }
        }
        out
    }

    /// Sets the fog distances in the stage file's palettes (all of them, or the listed indexes) and marks it changed.
    /// Returns how many palette entries were changed.
    pub fn set_fog(&mut self, start: Option<f32>, end: Option<f32>, only: Option<&[usize]>) -> usize {
        let Some(st) = self.stage.as_mut() else { return 0 };
        let tags: Vec<String> = st.chunks.keys().filter(|t| t.starts_with("PAL") || t.as_str() == "Pale").cloned().collect();
        let mut n = 0;
        for t in tags {
            let c = st.chunks[&t];
            for i in 0..c.count {
                if only.is_some_and(|l| !l.contains(&i)) {
                    continue;
                }
                let o = c.off + 0x34 * i;
                if o + 0x34 > st.d.len() {
                    continue;
                }
                if let Some(v) = start {
                    st.d[o + 0x24..o + 0x28].copy_from_slice(&v.to_be_bytes());
                }
                if let Some(v) = end {
                    st.d[o + 0x28..o + 0x2C].copy_from_slice(&v.to_be_bytes());
                }
                n += 1;
            }
        }
        if n > 0 {
            st.dirty = true;
        }
        n
    }

    pub fn all_dz(&self) -> Vec<&Dz> {
        let mut keys: Vec<&usize> = self.rooms.keys().collect();
        keys.sort();
        self.stage.iter().chain(keys.into_iter().map(|k| &self.rooms[k])).chain(self.other_dz.iter()).collect()
    }

    pub fn dz_mut(&mut self, i: usize) -> Option<&mut Dz> {
        let mut keys: Vec<usize> = self.rooms.keys().copied().collect();
        keys.sort();
        let ns = usize::from(self.stage.is_some());
        if i < ns {
            return self.stage.as_mut();
        }
        if let Some(k) = keys.get(i - ns) {
            return self.rooms.get_mut(k);
        }
        self.other_dz.get_mut(i - ns - keys.len())
    }

    pub fn sense_pat(&self) -> usize {
        let s = self.stage_name.to_ascii_uppercase();
        let r = self.room;
        let p6 = s.get(..6).unwrap_or(&s).to_string();
        let any = |a: &[&str]| a.contains(&s.as_str());
        if s == "F_SP115" {
            return if r == 0 && self.lake_dry { 2 } else { 9 };
        }
        if s == "F_SP113" || s == "D_SB10" {
            return 1;
        }
        match s.as_str() {
            "F_SP112" => return 3,
            "F_SP126" => return 6,
            "F_SP114" => return 4,
            _ => {}
        }
        if ["D_MN05", "D_MN04", "D_SB04", "D_SB05", "D_SB06", "D_SB07", "D_SB08", "D_SB09"].contains(&p6.as_str()) {
            return 5;
        }
        if any(&["D_MN10A", "D_MN07A"]) {
            return 14;
        }
        if s == "D_MN10B" {
            return 15;
        }
        if s == "D_MN10" {
            return if r == 2 { 14 } else if r == 3 || r == 8 { 6 } else { 8 };
        }
        if s == "D_MN11A" {
            return 4;
        }
        if any(&["D_MN11", "D_MN11B"]) || p6 == "D_SB00" {
            return if s == "D_MN11" && r == 4 { 4 } else { 7 };
        }
        if any(&["D_MN09B", "D_MN09C", "F_SP116"]) {
            return 1;
        }
        if p6 == "D_MN06" || p6 == "D_SB01" || any(&["D_MN07", "D_MN09A", "R_SP300", "R_SP301", "D_MN01", "D_MN01B"]) {
            return 8;
        }
        if s == "D_MN01A" {
            return 14;
        }
        if p6 == "D_MN08" {
            return 9;
        }
        if p6 == "D_SB02" || p6 == "D_SB03" {
            return 10;
        }
        if any(&["R_SP01", "R_SP108", "R_SP209", "R_SP116", "R_SP161", "F_SP110", "R_SP107"]) {
            return if s == "R_SP01" && r == 1 { 12 } else { 11 };
        }
        if any(&["R_SP128", "R_SP160", "R_SP127"]) {
            return 12;
        }
        if s == "R_SP109" {
            return if r == 0 || r == 2 { 11 } else { 12 };
        }
        if self.stage_type() == 0 { 1 } else { 5 }
    }

    pub fn senses_env(&self, e: &EnvState) -> EnvState {
        if !self.senses {
            return e.clone();
        }
        const BG: [[f32; 3]; 15] = [[33., 48., 44.], [33., 48., 44.], [40., 53., 49.], [32., 46., 40.], [45., 64., 58.], [33., 48., 44.], [38., 53., 49.], [33., 48., 44.],
            [40., 59., 53.], [40., 60., 58.], [45., 64., 58.], [45., 64., 58.], [33., 48., 44.], [33., 48., 44.], [30., 48., 59.]];
        const FOG: [[f32; 2]; 15] = [[750., 1750.], [5000., 40000.], [4000., 12000.], [500., 2250.], [1000., 1800.], [1000., 2750.], [750., 1750.], [750., 1750.],
            [2000., 3000.], [300., 700.], [750., 1500.], [500., 1250.], [1000., 80000.], [1250., 3000.], [1000., 4750.]];
        let pat = self.sense_pat();
        let k = |c: [f32; 3]| c.map(|x| x / 255.0);
        let (bg, fog) = if (1..=15).contains(&pat) { (BG[pat - 1], FOG[pat - 1]) } else { (BG[0], FOG[0]) };
        let mut o = e.clone();
        o.p.actor_amb_col = k([40.0, 52.0, 49.0]);
        o.p.bg_amb_col[0] = k(bg);
        for l in &mut o.p.plight {
            *l = [0.0; 3];
        }
        o.p.fog_col = [0.0; 3];
        o.p.fog_start_z = fog[0];
        o.p.fog_end_z = fog[1];
        o.p.cloud_shadow_density = 255.0;
        if let Some(v) = o.s.as_mut() {
            v.sky_col = [0.0; 3];
            v.kumo_top_col = [0.0; 3];
            v.kumo_bottom_col = [0.0; 3];
            for c in [&mut v.kumo_shadow_col, &mut v.kasumi_outer_col, &mut v.kasumi_inner_col] {
                c[0] = 0.0;
                c[1] = 0.0;
                c[2] = 0.0;
            }
        }
        o.bloom_ids = [3, 3];
        o
    }

    pub fn fog_avoid(&self, cam_at: [f32; 3]) -> Option<([f32; 3], f32)> {
        let t = self.place.iter().find(|e| e.name.eq_ignore_ascii_case("KY_mk"))?;
        let p = if self.lantern { cam_at } else { t.pos };
        Some((p, (20.0f32 * if self.lantern { 1.0 } else { 0.25 }).max(0.1)))
    }

    pub fn read_placements(&mut self) {
        let list = crate::place::read(&self.all_dz(), self.layer);
        self.place = list;
    }

    pub fn selected(&self) -> Option<usize> {
        let (dz, tag, i) = self.place_sel.as_ref()?;
        self.place.iter().position(|p| p.dz == *dz && &p.tag == tag && p.i == *i)
    }

    fn stage_plights(&self) -> Vec<([f32; 3], f32, [f32; 3])> {
        let mut list = Vec::new();
        for dz in [self.stage.as_ref(), self.rooms.get(&self.room)].into_iter().flatten() {
            let Some(c) = dz.chunks.get("LGHT") else { continue };
            for i in 0..c.count {
                let o = c.off + 0x1C * i;
                let d = &dz.d;
                list.push(([f32_(d, o), f32_(d, o + 4), f32_(d, o + 8)], f32_(d, o + 12) * 200.0, rgb3(d, o + 0x18)));
            }
        }
        const FIRE_COL: [f32; 3] = [188.0, 102.0, 66.0];
        const FIRE_Y: f32 = 110.0;
        for p in &self.place {
            let f = match p.name.as_str() {
                "Cldst00" | "Cldst01" | "TCdlst" | "ktFire" | "candlL2" | "poCandl" | "tmFire" => Some((FIRE_COL, FIRE_Y + 10.0)),
                "fireWd" | "fireWd2" => Some((FIRE_COL, 40.0 + 10.0)),
                "bonbori" | "Obj_mak" => Some(([175.0, 93.0, 0.0], 0.0)),
                _ => None,
            };
            if let Some((c, y)) = f {
                list.push(([p.pos[0], p.pos[1] + y, p.pos[2]], 500.0, c.map(|x| x / 255.0)));
            }
        }
        for l in &self.extras.lights {
            list.push((l.pos, l.pl_pow.unwrap_or(500.0), l.col.unwrap_or(FIRE_COL).map(|x| x / 255.0)));
        }
        list
    }

    fn room_lights(&self) -> Vec<RoomLight> {
        let Some(room) = self.rooms.get(&self.room) else { return Vec::new() };
        let ch = &room.chunks;
        let t = ch
            .get(&format!("LGT{}", LAYERCH.get(self.layer).map(|&c| c as char).unwrap_or('0')))
            .or_else(|| ch.get("LGTV"))
            .or_else(|| ch.get("LGT0"));
        let Some(t) = t.filter(|t| t.count > 0) else { return Vec::new() };
        let d = &room.d;
        let mut out = Vec::new();
        for i in 0..t.count.min(6) {
            let o = t.off + 0x20 * i;
            let sw = u8_(d, o + 0x1F);
            let fl = u8_(d, o + 0x1E);
            let mut on = true;
            if sw != 0xFF {
                let set = self.switches.contains(&sw);
                on = if fl & 0x80 != 0 { set } else { !set };
            }
            let radius = if on { f32_(d, o + 12) } else { 0.000001 };
            out.push(RoomLight {
                pos: [f32_(d, o), f32_(d, o + 4), f32_(d, o + 8)],
                radius,
                datt: u8_(d, o + 0x1D),
                spot: spot_coef(f32_(d, o + 0x18), u8_(d, o + 0x1C)),
                dir: light_dir(f32_(d, o + 0x10), f32_(d, o + 0x14)),
            });
        }
        out
    }
}

struct RoomLight {
    pos: [f32; 3],
    radius: f32,
    datt: u8,
    spot: [f32; 3],
    dir: [f32; 3],
}

pub fn dist_attn(r: f32, br: f32, f: u8) -> [f32; 3] {
    if f == 0 || r <= 0.0 {
        return [1.0, 0.0, 0.0];
    }
    let k = (1.0 - br) / br;
    match f {
        1 => [1.0, k / r, 0.0],
        2 => [1.0, 0.5 * k / r, 0.5 * k / (r * r)],
        _ => [1.0, 0.0, k / (r * r)],
    }
}

pub fn spot_coef(cutoff: f32, mut ty: u8) -> [f32; 3] {
    if cutoff <= 0.0 || cutoff > 90.0 {
        ty = 0;
    }
    let c = cutoff.to_radians().cos();
    let q = (1.0 - c) * (1.0 - c);
    match ty {
        1 => [c * -1000.0, 1000.0, 0.0],
        2 => [-c / (1.0 - c), 1.0 / (1.0 - c), 0.0],
        3 => [0.0, -c / (1.0 - c), 1.0 / (1.0 - c)],
        4 => [c * (c - 2.0) / q, 2.0 / q, -1.0 / q],
        5 => [-4.0 * c / q, 4.0 * (c + 1.0) / q, -4.0 / q],
        6 => [1.0 - 2.0 * c * c / q, 4.0 * c / q, -2.0 / q],
        _ => [1.0, 0.0, 0.0],
    }
}

pub fn light_dir(ax: f32, ay: f32) -> [f32; 3] {
    let (x, y) = (ax.to_radians(), ay.to_radians());
    [x.cos() * y.cos(), x.sin(), x.cos() * y.sin()]
}

#[derive(Clone, Debug, PartialEq)]
pub enum Kind {
    Sky(String),
    Bg(usize),
    Actor,
}

pub fn model_kind(name: &str, sky: bool) -> Kind {
    let n = name.replace('\\', "/");
    if sky {
        let low = n.to_ascii_lowercase();
        let part = low
            .find("vrbox_")
            .map(|i| low[i + 6..].chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '_').collect::<String>())
            .unwrap_or_default();
        return Kind::Sky(part);
    }
    let low = n.to_ascii_lowercase();
    let is_room = n.as_bytes().windows(6).any(|w| w[0] == b'R' && w[1].is_ascii_digit() && w[2].is_ascii_digit() && w[3] == b'_' && w[4].is_ascii_digit() && w[5].is_ascii_digit());
    let file = low.rsplit(['/', ':']).next().unwrap_or("");
    let stem = file.strip_suffix(".bmd").or_else(|| file.strip_suffix(".bdl"));
    if let (true, Some(stem)) = (is_room, stem) {
        if let Some(rest) = stem.strip_prefix("model") {
            if rest.is_empty() || (rest.len() == 1 && rest.as_bytes()[0].is_ascii_digit()) {
                let idx = if rest.is_empty() { 0 } else { (rest.as_bytes()[0] - b'0') as usize };
                return Kind::Bg([0, 1, 2, 3, 3, 0].get(idx).copied().unwrap_or(0));
            }
        }
    }
    Kind::Actor
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum List {
    Sky,
    Act,
    Bg,
    Dark,
    Inv,
}

pub fn model_list(kind: &Kind, mats: &[Material], twilight: bool) -> List {
    match kind {
        Kind::Sky(_) => return List::Sky,
        Kind::Actor => return List::Act,
        Kind::Bg(_) => {}
    }
    let mut l = List::Bg;
    for m in mats {
        let n = m.name.as_bytes();
        let t = m.name.get(3..7).unwrap_or("");
        if ["MA03", "MA09", "MA17", "MA19"].contains(&t) {
            if n.get(5) != Some(&b'1') {
                l = List::Dark;
            } else if n.get(6) == Some(&b'9') {
                l = List::Inv;
            }
        }
        if t == "MA10" || t == "MA02" {
            l = List::Inv;
        }
        if t == "MA11" && twilight {
            l = List::Dark;
        }
    }
    l
}

#[derive(Clone, Debug)]
pub struct MatU {
    pub mat0: [f32; 4],
    pub mat1: [f32; 4],
    pub amb0: [f32; 4],
    pub amb1: [f32; 4],
    pub lpos: [[f32; 4]; 8],
    pub lcol: [[f32; 4]; 8],
    pub latt: [[f32; 3]; 8],
    pub lspot: [[f32; 3]; 8],
    pub ldir: [[f32; 3]; 8],
    pub tc: [[f32; 4]; 4],
    pub kc: [[f32; 4]; 4],
    pub fog_type: i32,
    pub fog_se: [f32; 2],
    pub fog_col: [f32; 3],
}

pub struct Frame<'a> {
    pub eye: [f32; 3],
    pub at: [f32; 3],
    pub origin: [f32; 3],
    pub light: [f32; 3],
    pub state: Option<&'a EnvState>,
    pub sun: Option<&'a SunColors>,
    pub murky_fade: f32,
}

#[derive(Clone, Debug)]
pub struct SunColors {
    pub sun_col: [f32; 3],
    pub sun_col2: [f32; 3],
    pub sun_alpha: f32,
    pub sunset: f32,
}

fn c4(c: [f32; 3], a: f32) -> [f32; 4] {
    [c[0], c[1], c[2], a]
}

impl Env {
    pub fn material_uniforms(&self, kind: &Kind, m: &Material, f: &Frame) -> MatU {
        let mat_index = m.index;
        let mut u = MatU {
            mat0: m.mat_color[0].unwrap_or([1.0; 4]),
            mat1: m.mat_color[1].unwrap_or([1.0; 4]),
            amb0: m.amb_color[0].unwrap_or([0.0; 4]),
            amb1: m.amb_color[1].unwrap_or([0.0; 4]),
            lpos: [[0.0; 4]; 8],
            lcol: [[0.0; 4]; 8],
            latt: [[0.0; 3]; 8],
            lspot: [[1.0, 0.0, 0.0]; 8],
            ldir: [[0.0; 3]; 8],
            tc: m.tev_color,
            kc: m.konst,
            fog_type: 0,
            fog_se: [0.0, 0.0],
            fog_col: [0.0; 3],
        };
        let Some(st) = f.state else {
            let l = f.light;
            u.amb0 = [l[0], l[1], l[2], 1.0];
            u.amb1 = u.amb0;
            return u;
        };
        let p = &st.p;
        if let Kind::Sky(part) = kind {
            if let Some(s) = &st.s {
                match part.as_str() {
                    "sora" => u.tc[0] = if mat_index == 0 { c4(s.sky_col, 1.0) } else { s.kasumi_inner_col },
                    "kasumim" => u.tc[0] = s.kasumi_outer_col,
                    "kumo" => {
                        u.kc[0] = c4(s.kumo_bottom_col, s.kumo_shadow_col[3]);
                        u.tc[0] = s.kumo_shadow_col;
                    }
                    _ => {}
                }
            }
            if part == "sun" {
                if let Some(k) = f.sun {
                    let a = match mat_index {
                        1 => k.sunset * k.sun_alpha,
                        2 => k.sun_alpha * (1.0 - k.sunset),
                        _ => k.sun_alpha,
                    };
                    u.tc[0] = c4(k.sun_col, a);
                    u.kc[0] = c4(k.sun_col2, a);
                }
            }
            if let Some(fog) = m.fog.as_ref().filter(|fg| fg.kind != 0) {
                if self.fog {
                    u.fog_type = 2;
                    u.fog_se = [fog.start, fog.end];
                    u.fog_col = p.fog_col;
                }
            }
            return u;
        }
        match kind {
            Kind::Bg(b) => {
                let c = p.bg_amb_col[*b];
                u.amb0 = c4(c, if *b > 0 { p.bg_amb_alpha[*b] / 255.0 } else { 1.0 });
            }
            _ => u.amb0 = c4(p.actor_amb_col, 1.0),
        }
        let mut infl = 1.0;
        if matches!(kind, Kind::Bg(_)) {
            infl = p.bg_light_influence * 0.01;
            if infl > 2.0 {
                infl = 1.0;
            }
        }
        let eye = f.eye;
        let lv = self.room_lights();
        for i in 0..6 {
            let mut on = false;
            let mut pos = [0.0; 3];
            let mut att = [1.0, 0.0, 0.0];
            if i < lv.len() {
                on = true;
                pos = lv[i].pos;
                att = dist_attn(lv[i].radius, 0.99999, lv[i].datt);
                u.lspot[i + 2] = lv[i].spot;
                u.ldir[i + 2] = lv[i].dir;
            }
            if self.sunmoon && self.has_sun && !self.twilight && i <= 1 {
                on = true;
                let v = if i == 0 { st.sun } else { st.moon };
                pos = [eye[0] + v[0], eye[1] + v[1], eye[2] + v[2]];
                att = dist_attn(10000.0, 0.99999, 3);
                u.lspot[i + 2] = [1.0, 0.0, 0.0];
            }
            if on {
                let c = p.plight[i];
                u.lpos[i + 2] = c4(pos, 1.0);
                u.lcol[i + 2] = [(c[0] * infl).min(1.0), (c[1] * infl).min(1.0), (c[2] * infl).min(1.0), 1.0];
                u.latt[i + 2] = att;
            }
        }
        if *kind == Kind::Actor && self.actor_light {
            self.actor_light0(&mut u, p, f);
        }
        let mut ft = m.fog.as_ref().map(|fg| fg.kind as i32).unwrap_or(2);
        if ft == 7 {
            ft = 2;
        }
        if matches!(kind, Kind::Bg(_)) {
            ft = self.room_material_rules(m, &mut u, p, f, ft);
        }
        if self.fog && ft != 0 {
            u.fog_type = ft;
            u.fog_se = [p.fog_start_z, p.fog_end_z];
            u.fog_col = if ft == 7 { [0.0; 3] } else if ft == 6 { [1.0; 3] } else { p.fog_col };
        }
        if matches!(kind, Kind::Bg(_)) && mat_index != 0 && m.name.get(3..7) == Some("MA05") {
            let sn = self.stage_name.to_ascii_uppercase();
            if sn == "F_SP127" || sn == "R_SP127" {
                self.maple_lights(&mut u, f);
            }
        }
        u
    }

    fn actor_light0(&self, u: &mut MatU, p: &Pal, f: &Frame) {
        let pos = f.origin;
        let mut best: Option<([f32; 3], f32, [f32; 3])> = None;
        let mut bd = 1e6f32;
        for l in self.stage_plights() {
            if l.1 <= 0.01 {
                continue;
            }
            let d = ((pos[0] - l.0[0]).powi(2) + (pos[1] - l.0[1]).powi(2) + (pos[2] - l.0[2]).powi(2)).sqrt();
            if d < bd {
                bd = d;
                best = Some(l);
            }
        }
        let (lp, col, fac);
        match best {
            Some(b) if bd < 1000.0 + b.1.max(0.001) => {
                lp = b.0;
                col = b.2;
                fac = 1.0 - (bd / b.1.max(0.001)).min(1.0);
            }
            _ if self.stage_type() == 0 => {
                let fw = [f.at[0] - f.eye[0], f.at[1] - f.eye[1], f.at[2] - f.eye[2]];
                let mut n = (fw[0] * fw[0] + fw[1] * fw[1] + fw[2] * fw[2]).sqrt();
                if n == 0.0 {
                    n = 1.0;
                }
                lp = [pos[0] + fw[0] / n * 500.0, pos[1] + fw[1] / n * 500.0 + 40.0, pos[2] + fw[2] / n * 500.0];
                col = p.plight[0];
                fac = 1.0 - 100.0 / 120.0;
            }
            _ => return,
        }
        let c = [(col[0] * fac).min(1.0), (col[1] * fac).min(1.0), (col[2] * fac).min(1.0)];
        u.lpos[0] = c4(lp, 1.0);
        u.lcol[0] = c4(c, 1.0);
        u.latt[0] = [1.0, 0.0, 0.0];
        for i in 0..3 {
            u.amb0[i] = (u.amb0[i] + c[i] * 0.1 * fac).min(1.0);
        }
    }

    fn room_material_rules(&self, m: &Material, u: &mut MatU, p: &Pal, f: &Frame, mut ft: i32) -> i32 {
        let n = m.name.as_str();
        let tag = n.get(3..7).unwrap_or("");
        let bg = |i: usize| if i == 0 { c4(p.bg_amb_col[0], 1.0) } else { c4(p.bg_amb_col[i], p.bg_amb_alpha[i] / 255.0) };
        let bga = |i: usize| p.bg_amb_alpha[i] / 255.0;
        if tag.starts_with("MA") {
            if tag == "MA06" {
                let gf = f.murky_fade;
                u.tc[1] = c4(p.bg_amb_col[1], bga(2) * gf);
                u.kc[3] = [0.0, 0.0, 0.0, bga(1)];
            }
            if ["MA03", "MA09", "MA17", "MA19"].contains(&tag) && m.fog.is_some() {
                if tag == "MA09" {
                    ft = 6;
                    let sh = self.shine;
                    u.kc[1] = [(245.0 - sh * 45.0) / 255.0, (245.0 - sh * 45.0) / 255.0, (245.0 - sh * 35.0) / 255.0, 1.0];
                } else {
                    ft = 7;
                    u.tc[1] = bg(2);
                    u.kc[3] = [0.0, 0.0, 0.0, bga(1)];
                }
            }
            if tag == "MA07" {
                let fl = (self.flash * 100.0).min(255.0) / 255.0;
                u.tc[0] = [fl, fl, fl, 1.0];
            }
            if ["MA00", "MA01", "MA04", "MA16"].contains(&tag) {
                u.kc[1] = [p.cloud_shadow_density / 255.0, 0.0, 0.0, 0.0];
            }
            if tag == "MA11" {
                if self.twilight {
                    u.tc[1] = [170.0 / 255.0, 160.0 / 255.0, 1.0, 1.0];
                    u.tc[2] = [50.0 / 255.0, 20.0 / 255.0, 90.0 / 255.0, 1.0];
                } else {
                    u.tc[1] = [120.0 / 255.0, 90.0 / 255.0, 180.0 / 255.0, if self.layer == 1 { 0.0 } else { 1.0 }];
                    u.tc[2] = [40.0 / 255.0, 30.0 / 255.0, 65.0 / 255.0, 1.0];
                }
            } else if tag == "MA20" {
                if m.fog.is_some() {
                    ft = 7;
                    u.tc[1] = c4(p.bg_amb_col[3], 1.0);
                }
            } else if tag == "MA13" {
                u.tc[1] = bg(3);
            } else if tag == "MA14" {
                u.tc[1] = c4(p.fog_col, 1.0);
                u.kc[3] = [0.0, 0.0, 0.0, bga(3)];
            } else if tag == "MA16" {
                u.tc[1] = bg(1);
                u.kc[3] = [0.0, 0.0, 0.0, bga(3)];
            }
        }
        if n.get(3..10) == Some("Rainbow") {
            let (eye, at, t) = (f.eye, f.at, self.hour * 15.0);
            let mut d = ((-5853.0 - eye[0]).powi(2) + (-879.0 - eye[2]).powi(2)).sqrt() / 4500.0 - 0.2;
            d = d.clamp(0.0, 1.0);
            let mut tf = 0.0;
            if t >= 270.0 {
                if t < 285.0 {
                    tf = (285.0 - t) / 15.0;
                }
            } else if t < 75.0 {
                if t >= 60.0 {
                    tf = 1.0 - (75.0 - t) / 15.0;
                }
            } else {
                tf = 1.0;
            }
            if self.pat != 0 {
                tf = 0.0;
            }
            let (mut vx, mut vz) = (at[0] - eye[0], at[2] - eye[2]);
            let mut l = (vx * vx + vz * vz).sqrt();
            if l == 0.0 {
                l = 1.0;
            }
            vx /= l;
            vz /= l;
            let c = -0.81 * vz - 0.583 * vx;
            let mut a = 0.0;
            if c >= 0.2 {
                a = d * 115.0 * if c > 0.6 { 1.0 } else { (c - 0.2) / 0.4 } * tf;
            }
            u.kc[3] = [1.0, 1.0, 1.0, a.floor() / 255.0];
        }
        let sn = self.stage_name.to_ascii_uppercase();
        if (sn == "F_SP127" || sn == "R_SP127") && (n.get(3..24) == Some("MA00_Enkei_Tree_Color") || n.get(3..12) == Some("MA00_Gake") || n.get(3..12) == Some("MA00_Kusa")) {
            let o: [f32; 3] = match self.season {
                2 => [-3.0, 0.0, -4.0],
                3 => [0.0, -10.0, -13.0],
                4 => [18.0, 17.0, 25.0],
                _ => [0.0; 3],
            };
            let fch = |ch: usize| ((p.bg_amb_col[0][ch] * 255.0 / 10.0).powi(2)).min(1.0);
            u.tc[0] = [o[0] * fch(0) / 255.0, o[1] * fch(1) / 255.0, o[2] * fch(2) / 255.0, 1.0];
            u.kc[0] = [0.0, 0.0, 0.0, 1.0];
        }
        ft
    }

    fn maple_lights(&self, u: &mut MatU, f: &Frame) {
        const MAPLE: [[f32; 3]; 12] = [
            [86.0, 75.0, 57.0], [55.0, 40.0, 30.0], [110.0, 50.0, 15.0], [100.0, 100.0, 128.0], [82.0, 65.0, 102.0], [25.0, 15.0, 0.0],
            [70.0, 0.0, 15.0], [100.0, 100.0, 128.0], [101.0, 94.0, 105.0], [14.0, 35.0, 11.0], [40.0, 20.0, 5.0], [90.0, 90.0, 110.0],
        ];
        let s = self.season as usize;
        if !(1..=4).contains(&s) {
            return;
        }
        let a = MAPLE[s + 7];
        u.amb0 = [a[0] / 255.0, a[1] / 255.0, a[2] / 255.0, u.amb0[3]];
        let l0 = [u.lcol[2][0], u.lcol[2][1], u.lcol[2][2]];
        let tint = |pal: [f32; 3]| -> [f32; 4] {
            let mut r = [0.0, 0.0, 0.0, 1.0];
            for c in 0..3 {
                r[c] = pal[c] / 255.0 * ((l0[c] * 255.0 / 95.0).powi(2)).min(1.0);
            }
            r
        };
        u.lcol[2] = tint(MAPLE[s - 1]);
        u.lcol[3] = tint(MAPLE[s + 3]);
        u.lpos[3] = c4(f.eye, 1.0);
        u.latt[3] = [1.0, 0.0, 0.0];
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kinds_like_the_web_viewer() {
        assert_eq!(model_kind("R00_00.arc:bmdr/model.bmd", false), Kind::Bg(0));
        assert_eq!(model_kind("R06_00.arc:bmdr/model4.bmd", false), Kind::Bg(3));
        assert_eq!(model_kind("R06_00.arc:bmdr/model5.bmd", false), Kind::Bg(0));
        assert_eq!(model_kind("STG_00.arc:bmdr/door-knob_00.bmd", false), Kind::Actor);
        assert_eq!(model_kind("Kmdl.arc:bmdr/al.bmd", false), Kind::Actor);
        assert_eq!(model_kind("STG_00.arc:bmdp/vrbox_sora.bmd", true), Kind::Sky("sora".into()));
    }

    #[test]
    fn schedule_and_attenuation() {
        assert_eq!(dist_attn(10000.0, 0.99999, 3)[0], 1.0);
        assert_eq!(spot_coef(0.0, 3), [1.0, 0.0, 0.0]);
        let d = light_dir(0.0, 90.0);
        assert!((d[2] - 1.0).abs() < 1e-6);
    }
}
