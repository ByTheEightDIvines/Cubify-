pub mod dae;
pub mod gltf;
pub mod json;
pub mod obj;
pub mod ply;
pub mod vanilla;
pub mod xml;

use std::collections::HashMap;

use crate::bmd;
use crate::bmdedit::{self, EditModel, Skin};
use crate::bmdw::{self, AlphaMode, BuildMaterial, BuildMesh, BuildModel, BuildTexture};
use crate::bytes::{err, FormatError};

pub type Mat = [f32; 16];

pub const IDENT: Mat = [1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1.];

pub fn mul(a: &Mat, b: &Mat) -> Mat {
    let mut r = [0.0; 16];
    for i in 0..4 {
        for j in 0..4 {
            r[i * 4 + j] = (0..4).map(|k| a[i * 4 + k] * b[k * 4 + j]).sum();
        }
    }
    r
}

pub fn point(m: &Mat, p: [f32; 3]) -> [f32; 3] {
    [0, 1, 2].map(|i| m[i * 4] * p[0] + m[i * 4 + 1] * p[1] + m[i * 4 + 2] * p[2] + m[i * 4 + 3])
}

pub fn dir(m: &Mat, p: [f32; 3]) -> [f32; 3] {
    [0, 1, 2].map(|i| m[i * 4] * p[0] + m[i * 4 + 1] * p[1] + m[i * 4 + 2] * p[2])
}

pub fn normal(m: &Mat, n: [f32; 3]) -> [f32; 3] {
    let inv = invert(m).unwrap_or(IDENT);
    unit([0, 1, 2].map(|i| inv[i] * n[0] + inv[4 + i] * n[1] + inv[8 + i] * n[2]))
}

pub fn invert(m: &Mat) -> Option<Mat> {
    let a = |r: usize, c: usize| m[r * 4 + c] as f64;
    let mut inv = [0f64; 16];
    let mut s = [[0f64; 8]; 4];
    for r in 0..4 {
        for c in 0..4 {
            s[r][c] = a(r, c);
        }
        s[r][4 + r] = 1.0;
    }
    for col in 0..4 {
        let piv = (col..4).max_by(|&x, &y| s[x][col].abs().partial_cmp(&s[y][col].abs()).unwrap_or(std::cmp::Ordering::Equal))?;
        if s[piv][col].abs() < 1e-12 {
            return None;
        }
        s.swap(col, piv);
        let d = s[col][col];
        for k in 0..8 {
            s[col][k] /= d;
        }
        for r in 0..4 {
            if r != col {
                let f = s[r][col];
                for k in 0..8 {
                    s[r][k] -= f * s[col][k];
                }
            }
        }
    }
    for r in 0..4 {
        for c in 0..4 {
            inv[r * 4 + c] = s[r][4 + c];
        }
    }
    Some(inv.map(|x| x as f32))
}

pub fn from_cols(c: &[f64]) -> Mat {
    let mut m = IDENT;
    if c.len() >= 16 {
        for r in 0..4 {
            for k in 0..4 {
                m[r * 4 + k] = c[k * 4 + r] as f32;
            }
        }
    }
    m
}

pub fn trs(t: [f32; 3], q: [f32; 4], s: [f32; 3]) -> Mat {
    let [x, y, z, w] = q;
    let r = [
        1. - 2. * (y * y + z * z),
        2. * (x * y - z * w),
        2. * (x * z + y * w),
        2. * (x * y + z * w),
        1. - 2. * (x * x + z * z),
        2. * (y * z - x * w),
        2. * (x * z - y * w),
        2. * (y * z + x * w),
        1. - 2. * (x * x + y * y),
    ];
    let mut m = IDENT;
    for i in 0..3 {
        for j in 0..3 {
            m[i * 4 + j] = r[i * 3 + j] * s[j];
        }
        m[i * 4 + 3] = t[i];
    }
    m
}

pub fn translate(t: [f32; 3]) -> Mat {
    trs(t, [0., 0., 0., 1.], [1.; 3])
}

pub fn axis_angle(axis: [f32; 3], deg: f32) -> Mat {
    let a = unit(axis);
    let h = deg.to_radians() / 2.0;
    trs([0.; 3], [a[0] * h.sin(), a[1] * h.sin(), a[2] * h.sin(), h.cos()], [1.; 3])
}

pub fn scale(s: [f32; 3]) -> Mat {
    trs([0.; 3], [0., 0., 0., 1.], s)
}

fn unit(a: [f32; 3]) -> [f32; 3] {
    let l = (a[0] * a[0] + a[1] * a[1] + a[2] * a[2]).sqrt();
    if l > 1e-12 {
        [a[0] / l, a[1] / l, a[2] / l]
    } else {
        [0.0, 1.0, 0.0]
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Alpha {
    #[default]
    Auto,
    Opaque,
    Cutout,
    Blend,
}

#[derive(Debug, Clone)]
pub struct Material {
    pub name: String,
    pub image: Option<usize>,
    pub color: [f32; 4],
    pub alpha: Alpha,
    pub wrap: u8,
}

impl Default for Material {
    fn default() -> Self {
        Material { name: "material".into(), image: None, color: [1.0; 4], alpha: Alpha::Auto, wrap: 1 }
    }
}

#[derive(Debug, Clone)]
pub struct Image {
    pub name: String,
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

#[derive(Debug, Clone, Default)]
pub struct Mesh {
    pub name: String,
    /// The Blender object (node) the mesh came from; one object with several materials gives several meshes.
    pub object: String,
    pub material: Option<usize>,
    pub pos: Vec<[f32; 3]>,
    pub nrm: Vec<[f32; 3]>,
    pub uv: Vec<[f32; 2]>,
    pub col: Vec<[f32; 4]>,
    pub tris: Vec<[u32; 3]>,
    pub skin: Vec<Vec<(usize, f32)>>,
}

#[derive(Debug, Clone)]
pub struct Joint {
    pub name: String,
    pub parent: Option<usize>,
    pub world: Mat,
}

#[derive(Debug, Clone, Default)]
pub struct Scene {
    pub meshes: Vec<Mesh>,
    pub materials: Vec<Material>,
    pub images: Vec<Image>,
    pub joints: Vec<Joint>,
    pub up_z: bool,
    pub metres: f32,
    pub warnings: Vec<String>,
}

pub type Load<'a> = &'a dyn Fn(&str) -> Option<Vec<u8>>;
pub type Decode<'a> = &'a dyn Fn(&[u8]) -> Option<(u32, u32, Vec<u8>)>;

pub const EXTENSIONS: [&str; 5] = ["obj", "ply", "gltf", "glb", "dae"];

pub fn is_importable(name: &str) -> bool {
    let low = name.to_ascii_lowercase();
    EXTENSIONS.iter().any(|e| low.ends_with(&format!(".{e}")))
}

pub fn read(name: &str, data: &[u8], load: Load, decode: Decode) -> Result<Scene, FormatError> {
    let low = name.to_ascii_lowercase();
    let mut s = if low.ends_with(".obj") {
        obj::read(data, load, decode)?
    } else if low.ends_with(".ply") {
        ply::read(data, load, decode)?
    } else if low.ends_with(".gltf") || low.ends_with(".glb") {
        gltf::read(data, load, decode)?
    } else if low.ends_with(".dae") {
        dae::read(data, load, decode)?
    } else {
        return err(format!("{name}: Cubify reads .obj, .ply, .gltf, .glb and .dae"));
    };
    s.meshes.retain(|m| !m.tris.is_empty());
    if s.meshes.is_empty() {
        return err(format!("{name}: no triangles in the file"));
    }
    name_meshes(&mut s);
    Ok(s)
}

/// Meshes take their Blender object's name; an object split by material is "object · material".
pub fn name_meshes(s: &mut Scene) {
    let mut count: HashMap<String, usize> = HashMap::new();
    for m in &mut s.meshes {
        if m.object.is_empty() {
            m.object = m.name.clone();
        }
        *count.entry(m.object.clone()).or_default() += 1;
    }
    for m in &mut s.meshes {
        if count[&m.object] > 1 {
            let mat = m.material.and_then(|i| s.materials.get(i)).map(|x| x.name.clone()).unwrap_or_else(|| "no material".into());
            m.name = format!("{} · {mat}", m.object);
        } else {
            m.name = m.object.clone();
        }
    }
}

/// How a Blender material name was matched to a vanilla one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Matched {
    Exact,
    Case,
    BlenderNumber,
    /// SuperBMD's trim: leading characters dropped until the name matches (exporter prefixes such as "m_").
    Trimmed,
}

/// The vanilla material a Blender material name stands for, as SuperBMD finds a materials-file entry by name.
pub fn match_material(name: &str, vanilla: &[String]) -> Option<(usize, Matched)> {
    if let Some(k) = vanilla.iter().position(|v| v == name) {
        return Some((k, Matched::Exact));
    }
    if let Some(k) = vanilla.iter().position(|v| v.eq_ignore_ascii_case(name)) {
        return Some((k, Matched::Case));
    }
    let bare = crate::fit::without_dup(name);
    if bare != name {
        if let Some(k) = vanilla.iter().position(|v| v == bare) {
            return Some((k, Matched::BlenderNumber));
        }
    }
    let san = |x: &str| x.replace(['(', ')'], "_");
    let mut t = san(name.trim_end_matches("-material"));
    while t.chars().count() > 1 {
        t = t.chars().skip(1).collect();
        if let Some(k) = vanilla.iter().position(|v| san(v) == t) {
            return Some((k, Matched::Trimmed));
        }
    }
    None
}

/// SuperBMD's strict material order: every mesh keeps its own material (one per mesh, as Blender exports them), and
/// the meshes are sorted so each one's material sits at the number of the vanilla material it matches by name.
/// Meshes whose material matches none come last. Returns the sorted scene and, for each of its meshes, the vanilla
/// material it matched.
pub fn superbmd_scene(scene: &Scene, vanilla: &[String]) -> (Scene, Vec<Option<usize>>) {
    let m: Vec<Option<usize>> = scene.meshes.iter().map(|x| x.material.and_then(|i| scene.materials.get(i)).and_then(|mm| match_material(&mm.name, vanilla)).map(|r| r.0)).collect();
    let mut order: Vec<usize> = (0..scene.meshes.len()).collect();
    order.sort_by_key(|&i| (m[i].unwrap_or(usize::MAX), i));
    let mut out = scene.clone();
    out.meshes = order.iter().map(|&i| scene.meshes[i].clone()).collect();
    (out, order.iter().map(|&i| m[i]).collect())
}

pub fn load_image(path: &str, load: Load, decode: Decode, warnings: &mut Vec<String>) -> Option<Image> {
    let clean = path.replace("%20", " ").replace('\\', "/");
    let file = clean.trim_start_matches("file://").trim_start_matches("./").to_string();
    let base = file.rsplit('/').next().unwrap_or(&file).to_string();
    let bytes = load(&file).or_else(|| load(&base));
    let Some(bytes) = bytes else {
        warnings.push(format!("texture {path} not found next to the model"));
        return None;
    };
    match decode(&bytes) {
        Some((w, h, rgba)) => Some(Image { name: base.rsplit_once('.').map(|(n, _)| n.to_string()).unwrap_or(base), width: w, height: h, rgba }),
        None => {
            warnings.push(format!("texture {path} could not be read (PNG and JPEG work)"));
            None
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Place {
    pub scale: f32,
    pub up_z: bool,
    pub align: Mat,
}

impl Scene {
    pub fn default_place(&self) -> Place {
        let scale = if (self.metres - 1.0).abs() > 1e-6 {
            self.metres * 100.0
        } else if self.size() < 10.0 {
            100.0
        } else {
            1.0
        };
        Place { scale, up_z: self.up_z, align: IDENT }
    }

    pub fn size(&self) -> f32 {
        let (mut lo, mut hi) = ([f32::MAX; 3], [f32::MIN; 3]);
        for m in &self.meshes {
            for p in &m.pos {
                for k in 0..3 {
                    lo[k] = lo[k].min(p[k]);
                    hi[k] = hi[k].max(p[k]);
                }
            }
        }
        (0..3).map(|k| hi[k] - lo[k]).fold(0.0, f32::max)
    }

    pub fn height(&self, up_z: bool) -> f32 {
        let k = if up_z { 2 } else { 1 };
        let (mut lo, mut hi) = (f32::MAX, f32::MIN);
        for m in &self.meshes {
            for p in &m.pos {
                lo = lo.min(p[k]);
                hi = hi.max(p[k]);
            }
        }
        if hi > lo {
            hi - lo
        } else {
            0.0
        }
    }

    pub fn fit(&self, target: f32, up_z: bool) -> f32 {
        let h = self.height(up_z);
        if h > 1e-9 {
            target / h
        } else {
            1.0
        }
    }
}

fn axes(up_z: bool) -> Mat {
    if up_z {
        [1., 0., 0., 0., 0., 0., 1., 0., 0., -1., 0., 0., 0., 0., 0., 1.]
    } else {
        IDENT
    }
}

fn pow2(n: u32) -> u32 {
    let mut p = 8;
    while p < 1024 && p * 2 <= n {
        p *= 2;
    }
    if p < 1024 && n > p && (n - p) > (p * 2 - n) {
        p *= 2;
    }
    p
}

fn resize(img: &Image, w: u32, h: u32) -> Vec<u8> {
    if img.width == w && img.height == h {
        return img.rgba.clone();
    }
    let mut out = vec![0u8; (w * h * 4) as usize];
    let (sw, sh) = (img.width.max(1), img.height.max(1));
    for y in 0..h {
        for x in 0..w {
            let fx = ((x as f32 + 0.5) * sw as f32 / w as f32 - 0.5).clamp(0.0, (sw - 1) as f32);
            let fy = ((y as f32 + 0.5) * sh as f32 / h as f32 - 0.5).clamp(0.0, (sh - 1) as f32);
            let (x0, y0) = (fx.floor() as u32, fy.floor() as u32);
            let (x1, y1) = ((x0 + 1).min(sw - 1), (y0 + 1).min(sh - 1));
            let (tx, ty) = (fx - x0 as f32, fy - y0 as f32);
            for c in 0..4 {
                let px = |xx: u32, yy: u32| *img.rgba.get(((yy * sw + xx) * 4 + c) as usize).unwrap_or(&255) as f32;
                let top = px(x0, y0) * (1.0 - tx) + px(x1, y0) * tx;
                let bot = px(x0, y1) * (1.0 - tx) + px(x1, y1) * tx;
                out[((y * w + x) * 4 + c) as usize] = (top * (1.0 - ty) + bot * ty).round() as u8;
            }
        }
    }
    out
}

fn alpha_of(rgba: &[u8]) -> AlphaMode {
    let n = (rgba.len() / 4).max(1);
    let clear = rgba.chunks(4).filter(|p| p[3] < 250).count();
    if clear == 0 {
        return AlphaMode::Opaque;
    }
    let mid = rgba.chunks(4).filter(|p| p[3] > 8 && p[3] < 247).count();
    if mid * 10 > n {
        AlphaMode::Blend
    } else {
        AlphaMode::Cutout
    }
}

fn smooth_normals(m: &Mesh) -> Vec<[f32; 3]> {
    let key = |p: [f32; 3]| p.map(|x| (x as f64 * 1e4).round() as i64);
    let mut acc: HashMap<[i64; 3], Vec<[f32; 3]>> = HashMap::new();
    let mut face_n = Vec::with_capacity(m.tris.len());
    for t in &m.tris {
        let [a, b, c] = t.map(|k| m.pos[k as usize]);
        let u = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
        let v = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
        let n = [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]];
        face_n.push(n);
        for &k in t {
            acc.entry(key(m.pos[k as usize])).or_default().push(n);
        }
    }
    let mut out = vec![[0.0f32, 1.0, 0.0]; m.pos.len()];
    let mut own: Vec<Option<[f32; 3]>> = vec![None; m.pos.len()];
    for (ti, t) in m.tris.iter().enumerate() {
        for &k in t {
            own[k as usize].get_or_insert(face_n[ti]);
        }
    }
    for (k, o) in own.iter().enumerate() {
        let Some(side) = o else { continue };
        let us = unit(*side);
        let sum = acc[&key(m.pos[k])].iter().filter(|f| {
            let f = unit(**f);
            f[0] * us[0] + f[1] * us[1] + f[2] * us[2] > -0.5
        });
        let s = sum.fold([0.0f32; 3], |a, f| [a[0] + f[0], a[1] + f[1], a[2] + f[2]]);
        out[k] = unit(s);
    }
    out
}

fn euler(m: &Mat) -> [f32; 3] {
    let col = |j: usize| unit([m[j], m[4 + j], m[8 + j]]);
    let (c0, c1, c2) = (col(0), col(1), col(2));
    let sy = (-c0[2]).clamp(-1.0, 1.0);
    let ry = sy.asin();
    if sy.abs() < 0.9999 {
        let rx = c1[2].atan2(c2[2]);
        let rz = c0[1].atan2(c0[0]);
        [rx, ry, rz]
    } else {
        let rx = (-c2[1]).atan2(c1[1]);
        [rx, ry, 0.0]
    }
}

pub fn to_bmd(scene: &Scene, place: Place) -> Result<(Vec<u8>, Vec<String>), FormatError> {
    to_bmd_on(scene, place, None)
}

pub fn to_bmd_on(scene: &Scene, place: Place, skeleton: Option<&vanilla::Vanilla>) -> Result<(Vec<u8>, Vec<String>), FormatError> {
    let mut notes = scene.warnings.clone();
    let s = if place.scale.is_finite() && place.scale > 0.0 { place.scale } else { 1.0 };
    let rot = mul(&place.align, &axes(place.up_z));
    let to_game = mul(&place.align, &mul(&scale([s; 3]), &axes(place.up_z)));

    let mut textures: Vec<BuildTexture> = Vec::new();
    let mut tex_of_image: HashMap<usize, usize> = HashMap::new();
    let mut image_alpha: HashMap<usize, AlphaMode> = HashMap::new();
    for (i, img) in scene.images.iter().enumerate() {
        if img.width == 0 || img.height == 0 || img.rgba.len() < (img.width * img.height * 4) as usize {
            notes.push(format!("texture {} is empty", img.name));
            continue;
        }
        let (w, h) = (pow2(img.width), pow2(img.height));
        if (w, h) != (img.width, img.height) {
            notes.push(format!("texture {} resized {}x{} -> {w}x{h} (the game needs powers of two, 1024 at most)", img.name, img.width, img.height));
        }
        let rgba = resize(img, w, h);
        image_alpha.insert(i, alpha_of(&rgba));
        let name = crate::fit::game_name(&img.name);
        tex_of_image.insert(i, textures.len());
        textures.push(BuildTexture { name: if name.is_empty() { format!("tex{i}") } else { name }, width: w as u16, height: h as u16, rgba, wrap: 1 });
    }

    let mut materials: Vec<BuildMaterial> = Vec::new();
    for m in &scene.materials {
        let texture = m.image.and_then(|i| tex_of_image.get(&i).copied());
        if let Some(t) = texture {
            textures[t].wrap = m.wrap;
        }
        let from_pixels = m.image.and_then(|i| image_alpha.get(&i).copied()).unwrap_or(AlphaMode::Opaque);
        let alpha = match m.alpha {
            Alpha::Opaque => AlphaMode::Opaque,
            Alpha::Cutout => AlphaMode::Cutout,
            Alpha::Blend => AlphaMode::Blend,
            Alpha::Auto => {
                if m.color[3] < 0.99 {
                    AlphaMode::Blend
                } else {
                    from_pixels
                }
            }
        };
        let name = crate::fit::game_name(&m.name);
        materials.push(BuildMaterial { name: if name.is_empty() { format!("mat{}", materials.len()) } else { name }, texture, cull: 0, alpha });
    }
    let plain = materials.len();
    if scene.meshes.iter().any(|m| m.material.is_none_or(|i| i >= scene.materials.len())) {
        materials.push(BuildMaterial { name: "cubify_plain".into(), texture: None, cull: 0, alpha: AlphaMode::Opaque });
        let bare: Vec<&str> = scene.meshes.iter().filter(|m| m.material.is_none_or(|i| i >= scene.materials.len())).map(|m| m.name.as_str()).collect();
        notes.push(format!("no material in the file for {}: given Cubify's plain material (cubify_plain)", bare.join(", ")));
    }

    let mut meshes: Vec<BuildMesh> = Vec::new();
    for m in &scene.meshes {
        let mat = m.material.filter(|&i| i < scene.materials.len());
        let base = mat.map(|i| scene.materials[i].color).unwrap_or([1.0; 4]);
        let nrm = if m.nrm.len() == m.pos.len() { m.nrm.clone() } else { smooth_normals(m) };
        let n = m.pos.len();
        meshes.push(BuildMesh {
            material: mat.unwrap_or(plain),
            positions: m.pos.iter().map(|&p| point(&to_game, p)).collect(),
            normals: nrm.iter().map(|&x| unit(dir(&rot, x))).collect(),
            colors: (0..n)
                .map(|k| {
                    let c = m.col.get(k).copied().unwrap_or([1.0; 4]);
                    [0, 1, 2, 3].map(|i| (c[i] * base[i] * 255.0).round().clamp(0.0, 255.0) as u8)
                })
                .collect(),
            uvs: (0..n).map(|k| m.uv.get(k).copied().unwrap_or([0.0, 0.0])).collect(),
            tris: m.tris.clone(),
        });
    }
    let model = BuildModel { meshes, materials, textures };
    let d0 = bmdw::write(&model)?;
    if scene.joints.is_empty() {
        return Ok((d0, notes));
    }
    let jn = scene.joints.len();
    let b0 = bmd::read(&d0, "import")?;
    let (d1, index_of) = match skeleton {
        Some(v) => {
            let (specs, index_of) = vanilla::skeleton_for(scene, v);
            (crate::skeleton::new_skeleton_full(&d0, &b0, &specs)?, index_of)
        }
        None => own_skeleton(scene, &to_game, &d0, &b0)?,
    };
    weigh(scene, &to_game, &d1, &index_of, jn, notes)
}

fn own_skeleton(scene: &Scene, to_game: &Mat, d0: &[u8], b0: &bmd::Bmd) -> Result<(Vec<u8>, Vec<usize>), FormatError> {

    let jn = scene.joints.len();
    let mut order: Vec<usize> = Vec::new();
    fn visit(j: usize, scene: &Scene, order: &mut Vec<usize>) {
        order.push(j);
        for k in 0..scene.joints.len() {
            if scene.joints[k].parent == Some(j) && !order.contains(&k) {
                visit(k, scene, order);
            }
        }
    }
    let roots: Vec<usize> = (0..jn).filter(|&j| scene.joints[j].parent.is_none_or(|p| p >= jn)).collect();
    for &r in &roots {
        visit(r, scene, &mut order);
    }
    let extra_root = roots.len() != 1;
    let mut index_of = vec![0usize; jn];
    for (k, &j) in order.iter().enumerate() {
        index_of[j] = k + usize::from(extra_root);
    }
    let inv_game = invert(to_game).unwrap_or(IDENT);
    let world_game = |j: usize| mul(&mul(to_game, &scene.joints[j].world), &inv_game);
    let mut joints: Vec<(String, Option<usize>, [f32; 3], [f32; 3])> = Vec::new();
    if extra_root {
        joints.push(("root".into(), None, [0.0; 3], [0.0; 3]));
    }
    for &j in &order {
        let w = world_game(j);
        let (parent, local) = match scene.joints[j].parent.filter(|&p| p < jn) {
            Some(p) => (Some(index_of[p]), mul(&invert(&world_game(p)).unwrap_or(IDENT), &w)),
            None => (if extra_root { Some(0) } else { None }, w),
        };
        let name: String = scene.joints[j].name.chars().filter(|c| c.is_ascii_graphic()).take(40).collect();
        joints.push((if name.is_empty() { format!("joint{j}") } else { name }, parent, euler(&local), [local[3], local[7], local[11]]));
    }
    Ok((crate::skeleton::new_skeleton_srt(d0, b0, &joints)?, index_of))
}

fn weigh(scene: &Scene, to_game: &Mat, d1: &[u8], index_of: &[usize], jn: usize, mut notes: Vec<String>) -> Result<(Vec<u8>, Vec<String>), FormatError> {
    let b1 = bmd::read(d1, "import")?;
    let mut e = EditModel::from_bmd(&b1)?;
    if e.shapes.len() != scene.meshes.len() {
        return err("the written model's shapes don't match the meshes");
    }
    if let Some(r) = b1.joints.first() {
        let w0 = vanilla::mat_of(&bmd::srt(r.scale, r.rotation, r.translation));
        if w0 != IDENT {
            let back = invert(&w0).unwrap_or(IDENT);
            for sh in &mut e.shapes {
                for v in &mut sh.verts {
                    v.pos = point(&back, v.pos);
                    v.nrm = unit(dir(&back, v.nrm));
                }
            }
        }
    }
    let key = |p: [f32; 3]| p.map(|x| (x as f64 * 100.0).round() as i64);
    let mut unweighted = 0usize;
    for (si, m) in scene.meshes.iter().enumerate() {
        let game_pos: Vec<[f32; 3]> = m.pos.iter().map(|&p| point(to_game, p)).collect();
        let mut by_pos: HashMap<[i64; 3], usize> = HashMap::new();
        for (k, p) in game_pos.iter().enumerate() {
            by_pos.entry(key(*p)).or_insert(k);
        }
        for v in &mut e.shapes[si].verts {
            let src = by_pos.get(&key(v.pos)).copied();
            if let Some(k) = src {
                v.pos = game_pos[k];
            }
            let w: Vec<(u16, f32)> = src.and_then(|k| m.skin.get(k)).map(|ws| ws.iter().filter(|(j, x)| *j < jn && *x > 1e-4).map(|&(j, x)| (index_of[j] as u16, x)).collect()).unwrap_or_default();
            v.skin = skin_of(w);
            if matches!(v.skin, Skin::Rigid(0)) && m.skin.is_empty() {
                unweighted += 1;
            }
        }
    }
    if unweighted > 0 {
        notes.push(format!("{unweighted} vertices have no weights: they follow the root joint"));
    }
    let d2 = bmdedit::write(d1, &b1, &e)?;
    Ok((d2, notes))
}

fn skin_of(mut w: Vec<(u16, f32)>) -> Skin {
    let mut merged: Vec<(u16, f32)> = Vec::new();
    for (j, x) in w.drain(..) {
        match merged.iter_mut().find(|(k, _)| *k == j) {
            Some(m) => m.1 += x,
            None => merged.push((j, x)),
        }
    }
    merged.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
    merged.truncate(4);
    let total: f32 = merged.iter().map(|x| x.1).sum();
    if merged.is_empty() || total <= 1e-6 {
        return Skin::Rigid(0);
    }
    if merged.len() == 1 {
        return Skin::Rigid(merged[0].0);
    }
    Skin::Weights(merged.into_iter().map(|(j, x)| (j, x / total)).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matrices_and_euler() {
        let m = trs([1., 2., 3.], [0., 0.38268343, 0., 0.9238795], [1.; 3]);
        let inv = invert(&m).unwrap();
        let p = point(&mul(&inv, &m), [5., 6., 7.]);
        assert!((p[0] - 5.).abs() < 1e-4 && (p[2] - 7.).abs() < 1e-4);
        let e = euler(&m);
        assert!((e[1] - std::f32::consts::FRAC_PI_4).abs() < 1e-4 && e[0].abs() < 1e-4 && e[2].abs() < 1e-4);
        let r = bmd::srt([1.; 3], e, [0.; 3]);
        for i in 0..3 {
            for j in 0..3 {
                assert!((r[i * 4 + j] as f32 - m[i * 4 + j]).abs() < 1e-4);
            }
        }
        assert_eq!(pow2(1000), 1024);
        assert_eq!(pow2(700), 512);
        assert_eq!(pow2(5000), 1024);
        assert_eq!(pow2(3), 8);
    }
}

#[cfg(test)]
mod name_tests {
    use super::*;

    fn tri(object: &str, material: Option<usize>) -> Mesh {
        Mesh { name: "x".into(), object: object.into(), material, pos: vec![[0.0; 3], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]], tris: vec![[0, 1, 2]], ..Default::default() }
    }

    #[test]
    fn meshes_take_blender_object_names() {
        let mut s = Scene { materials: vec![Material { name: "Skin".into(), ..Default::default() }, Material { name: "Cloth".into(), ..Default::default() }], meshes: vec![tri("Body", Some(0)), tri("Body", Some(1)), tri("Hat", Some(1))], ..Default::default() };
        name_meshes(&mut s);
        let n: Vec<&str> = s.meshes.iter().map(|m| m.name.as_str()).collect();
        assert_eq!(n, ["Body · Skin", "Body · Cloth", "Hat"]);
    }

    #[test]
    fn obj_objects_and_materials() {
        let obj = b"o Body\nv 0 0 0\nv 1 0 0\nv 0 1 0\nusemtl Skin\nf 1 2 3\nusemtl Cloth\nf 1 2 3\no Hat\nusemtl Cloth\nf 1 2 3\n";
        let s = read("m.obj", obj, &|_| None, &|_| None).unwrap();
        let n: Vec<&str> = s.meshes.iter().map(|m| m.name.as_str()).collect();
        assert_eq!(n, ["Body · Skin", "Body · Cloth", "Hat"]);
    }

    #[test]
    fn names_are_kept_as_typed() {
        let mut s = Scene { metres: 1.0, materials: vec![Material { name: "Body Mat.001".into(), ..Default::default() }], meshes: vec![tri("A", Some(0))], ..Default::default() };
        name_meshes(&mut s);
        let (d, _) = to_bmd(&s, Place { scale: 1.0, up_z: false, align: IDENT }).unwrap();
        let b = bmd::read(&d, "t").unwrap();
        assert_eq!(b.materials[0].name, "Body Mat.001");
    }

    #[test]
    fn materials_match_by_name_like_superbmd() {
        let v: Vec<String> = ["al_tunic", "al_belt", "al_skin(1)"].iter().map(|x| x.to_string()).collect();
        assert_eq!(match_material("al_belt", &v), Some((1, Matched::Exact)));
        assert_eq!(match_material("AL_BELT", &v), Some((1, Matched::Case)));
        assert_eq!(match_material("al_tunic.001", &v), Some((0, Matched::BlenderNumber)));
        assert_eq!(match_material("m_al_skin_1_-material", &v), Some((2, Matched::Trimmed)));
        assert_eq!(match_material("hat", &v), None);
        let s = Scene { metres: 1.0, materials: vec![Material { name: "al_belt".into(), ..Default::default() }, Material { name: "al_tunic".into(), ..Default::default() }, Material { name: "hat".into(), ..Default::default() }], meshes: vec![tri("A", Some(2)), tri("B", Some(0)), tri("C", Some(1))], ..Default::default() };
        let (o, map) = superbmd_scene(&s, &v);
        assert_eq!(o.meshes.iter().map(|m| m.object.as_str()).collect::<Vec<_>>(), ["C", "B", "A"]);
        assert_eq!(map, vec![Some(0), Some(1), None]);
    }
}
