//! Does a model fit what the game will do with it? Checks that only warn (nothing here refuses a model):
//! Blender leftovers in names, Link's fixed material numbers, a vanilla model's material order, animations
//! against the model, the warp-in (bmwr) material limits. Also locking a built model to a vanilla model's
//! materials (SuperBMD style: the vanilla MAT3 and TEX1, in the vanilla order).

use std::collections::{HashMap, HashSet};

use crate::anim::{Anim, Kind};
use crate::bmd::Bmd;
use crate::bytes::FormatError;
use crate::matmerge;
use crate::texedit::NewTexture;

/// A name the game can store: ASCII, no control characters. Everything else (spaces, dots…) is kept as typed.
pub fn game_name(s: &str) -> String {
    s.chars().map(|c| if c.is_ascii() && !c.is_ascii_control() { c } else { '_' }).collect()
}

/// Blender's duplicate suffix: "Skin.001", "Body.012".
pub fn blender_dup(name: &str) -> bool {
    let b = name.as_bytes();
    b.len() > 4 && b[b.len() - 4] == b'.' && b[b.len() - 3..].iter().all(|c| c.is_ascii_digit())
}

/// The name without Blender's duplicate suffix.
pub fn without_dup(name: &str) -> &str {
    if blender_dup(name) {
        &name[..name.len() - 4]
    } else {
        name
    }
}

/// One of Link's models, with the material numbers d_a_alink uses on it (zeldaret/tp: setWaterDropColor,
/// setHookshotReadyMaterial, the outfit change in d_a_alink_wolf.inc, the hand poses in m_anmDataTable).
pub struct LinkModel {
    pub file: &'static str,
    pub archive: &'static str,
    pub outfit: &'static str,
    pub part: &'static str,
    /// The game reads materials 0..needs-1: fewer is a read past the end.
    pub needs: usize,
    /// Every material 0..needs-1 has its shape hidden and shown (hookshot aim, hand poses), so each needs a mesh.
    pub all_shown_hidden: bool,
    pub uses: &'static [(u16, &'static str)],
}

const TINT: &str = "tinted (wet from water)";
const PIECE: &str = "shown / hidden by the code";

pub const LINK_MODELS: &[LinkModel] = &[
    LinkModel { file: "al.bmd", archive: "Kmdl", outfit: "Hero's clothes", part: "body", needs: 18, all_shown_hidden: true, uses: &[(0, TINT), (1, TINT), (2, TINT), (4, PIECE), (6, PIECE), (7, PIECE), (8, PIECE), (9, TINT), (11, PIECE), (12, PIECE), (14, TINT), (15, TINT), (16, "tinted, hidden by default"), (17, TINT)] },
    LinkModel { file: "zl.bmd", archive: "Zmdl", outfit: "Zora armour", part: "body", needs: 14, all_shown_hidden: true, uses: &[(0, TINT), (1, TINT), (2, PIECE), (4, PIECE), (5, PIECE), (8, PIECE), (9, "the mask (hidden by default)"), (11, PIECE), (13, TINT)] },
    LinkModel { file: "ml.bmd", archive: "Mmdl", outfit: "Magic armour", part: "body", needs: 13, all_shown_hidden: true, uses: &[(1, PIECE), (2, PIECE), (3, PIECE), (4, PIECE), (5, PIECE), (6, TINT), (8, TINT), (9, TINT), (10, "tinted, shown / hidden by the code"), (11, TINT)] },
    LinkModel { file: "bl.bmd", archive: "Bmdl", outfit: "Ordon clothes", part: "body", needs: 8, all_shown_hidden: false, uses: &[(0, PIECE), (1, PIECE), (2, PIECE), (3, PIECE), (4, PIECE), (5, TINT), (7, TINT)] },
    LinkModel { file: "al_head.bmd", archive: "Kmdl", outfit: "Hero's clothes", part: "hat", needs: 1, all_shown_hidden: false, uses: &[(0, TINT)] },
    LinkModel { file: "zl_head.bmd", archive: "Zmdl", outfit: "Zora armour", part: "hat", needs: 2, all_shown_hidden: false, uses: &[(1, TINT)] },
    LinkModel { file: "ml_head.bmd", archive: "Mmdl", outfit: "Magic armour", part: "hat", needs: 3, all_shown_hidden: false, uses: &[(1, TINT), (2, TINT)] },
    LinkModel { file: "bl_head.bmd", archive: "Bmdl", outfit: "Ordon clothes", part: "hat", needs: 1, all_shown_hidden: false, uses: &[(0, TINT)] },
    LinkModel { file: "al_hands.bmd", archive: "Kmdl / Zmdl / Mmdl", outfit: "Hero's clothes, Zora and Magic armour", part: "hands", needs: 11, all_shown_hidden: true, uses: &[(0, "hand pose"), (1, "hand pose"), (2, "hand pose"), (3, "hand pose"), (4, "hand pose"), (5, "hand pose"), (6, "hand pose"), (9, "hand pose"), (10, "hand pose")] },
    LinkModel { file: "bl_hands.bmd", archive: "Bmdl", outfit: "Ordon clothes", part: "hands", needs: 11, all_shown_hidden: true, uses: &[(0, "hand pose"), (1, "hand pose"), (2, "hand pose"), (3, "hand pose"), (4, "hand pose"), (5, "hand pose"), (6, "hand pose"), (9, "hand pose"), (10, "hand pose")] },
    LinkModel { file: "wl.bmd", archive: "Wmdl", outfit: "Wolf", part: "body", needs: 6, all_shown_hidden: false, uses: &[(1, PIECE), (4, "eye (animated)"), (5, "eye (animated)")] },
];

/// Which of Link's models a file is (by its file name, in or out of an archive).
pub fn link_model(name: &str) -> Option<&'static LinkModel> {
    let low = name.to_ascii_lowercase();
    let file = low.rsplit(['/', '\\', ':']).next().unwrap_or(&low);
    let file = file.strip_suffix(".bdl").map(|s| format!("{s}.bmd")).unwrap_or_else(|| file.to_string());
    LINK_MODELS.iter().find(|m| m.file == file)
}

/// How many shapes draw with each material.
pub fn shapes_per_material(b: &Bmd) -> Vec<usize> {
    let mut n = vec![0usize; b.materials.len()];
    for &m in b.shape_material.values() {
        if let Some(c) = n.get_mut(m) {
            *c += 1;
        }
    }
    n
}

/// Link's fixed material numbers against a model meant to be `file`.
pub fn link_problems(file: &str, b: &Bmd) -> Vec<String> {
    let Some(l) = link_model(file) else { return vec![] };
    let mut out = Vec::new();
    let have = b.materials.len();
    if have < l.needs {
        out.push(format!(
            "Link {} ({}, {}): the game uses materials 0 to {} and this model has {have}. It reads past the end, which crashes.",
            l.part,
            l.outfit,
            l.file,
            l.needs - 1
        ));
    }
    let shapes = shapes_per_material(b);
    let needs_mesh: Vec<u16> = if l.all_shown_hidden { (0..l.needs.min(have) as u16).collect() } else { l.uses.iter().map(|u| u.0).filter(|&i| (i as usize) < have).collect() };
    let empty: Vec<String> = needs_mesh.iter().filter(|&&i| shapes.get(i as usize).copied().unwrap_or(0) == 0).map(|i| format!("#{i}")).collect();
    if !empty.is_empty() {
        out.push(format!("Link {}: materials {} have no mesh. The game shows and hides their mesh, so a missing one crashes.", l.part, empty.join(", ")));
    }
    out
}

/// A model that a vanilla actor's code will draw, against that vanilla model: count, order and names.
pub fn order_problems(ours: &Bmd, vanilla: &Bmd, vanilla_name: &str) -> Vec<String> {
    let mut out = Vec::new();
    let (a, v) = (ours.materials.len(), vanilla.materials.len());
    if a < v {
        out.push(format!("{a} materials, {vanilla_name} has {v}: if the code uses a number past {}, the game reads past the end and can crash.", a.saturating_sub(1)));
    } else if a > v {
        out.push(format!("{a} materials, {vanilla_name} has {v}: the extra {} are never touched by the vanilla code (just a note).", a - v));
    }
    for (i, (x, y)) in ours.materials.iter().zip(&vanilla.materials).enumerate() {
        if x.name != y.name {
            out.push(format!("Material #{i} is named \"{}\", {vanilla_name}'s #{i} is \"{}\": code and animations that look for \"{}\" won't find it.", x.name, y.name, y.name));
        }
    }
    let shapes = shapes_per_material(ours);
    let empty: Vec<String> = shapes.iter().enumerate().filter(|(_, &n)| n == 0).map(|(i, _)| format!("#{i}")).collect();
    if !empty.is_empty() {
        out.push(format!("Materials {} have no mesh: code that shows or hides their mesh crashes.", empty.join(", ")));
    }
    out
}

/// Two materials with one name: a lookup by name finds only the first.
pub fn duplicate_names(b: &Bmd) -> Vec<String> {
    let mut first: HashMap<&str, usize> = HashMap::new();
    let mut out = Vec::new();
    let mut said = HashSet::new();
    for (i, m) in b.materials.iter().enumerate() {
        match first.get(m.name.as_str()) {
            Some(&f) if said.insert(m.name.clone()) => {
                let all: Vec<String> = b.materials.iter().enumerate().filter(|(_, x)| x.name == m.name).map(|(k, _)| format!("#{k}")).collect();
                out.push(format!("{} materials are named \"{}\" ({}): code or an animation looking for that name only finds #{f}.", all.len(), m.name, all.join(", ")));
            }
            Some(_) => {}
            None => {
                first.insert(&m.name, i);
            }
        }
    }
    out
}

/// One animation against the model it will play on.
pub fn anim_problems(b: &Bmd, a: &Anim, file: &str) -> Vec<String> {
    let names: HashSet<&str> = b.materials.iter().map(|m| m.name.as_str()).collect();
    let mut out = Vec::new();
    let mut missing = |mats: Vec<&str>| {
        let mut seen = HashSet::new();
        let miss: Vec<String> = mats.into_iter().filter(|m| !names.contains(m) && seen.insert(*m)).map(|m| format!("\"{m}\"")).collect();
        if !miss.is_empty() {
            out.push(format!("{file} animates {} which this model doesn't have: that part won't animate.", miss.join(", ")));
        }
    };
    match &a.kind {
        Kind::Btk { tracks, .. } => missing(tracks.iter().map(|t| t.mat.as_str()).collect()),
        Kind::Brk { tracks, .. } => missing(tracks.iter().map(|t| t.mat.as_str()).collect()),
        Kind::Btp { tracks } => {
            missing(tracks.iter().map(|t| t.mat.as_str()).collect());
            let n = b.textures.len();
            let max = tracks.iter().flat_map(|t| t.frames.iter().copied()).max();
            if let Some(m) = max.filter(|&m| m as usize >= n) {
                out.push(format!("{file} swaps to texture #{m} and this model has {n} textures (#0 to #{}): the swap shows garbage or crashes.", n.saturating_sub(1)));
            }
        }
        Kind::Bck { tracks, .. } => {
            if tracks.len() != b.joints.len() {
                out.push(format!("{file} moves {} joints and this model has {}: it won't fit the skeleton.", tracks.len(), b.joints.len()));
            }
        }
    }
    out
}

/// Models in bmwr / bmwe get a warp material added on load (d_resorce.cpp addWarpMaterial), which asserts on these.
pub fn warp_problems(b: &Bmd) -> Vec<String> {
    let mut out = Vec::new();
    for (i, m) in b.materials.iter().enumerate() {
        let mut why = Vec::new();
        if m.stage_count >= 4 {
            why.push(format!("{} TEV stages (3 at most)", m.stage_count));
        }
        if m.texgen_count >= 4 {
            why.push(format!("{} texture coordinate sets (3 at most)", m.texgen_count));
        }
        if m.tex_no[3].is_some() {
            why.push("uses texture slot 3 (it must stay empty)".to_string());
        }
        if !why.is_empty() {
            out.push(format!("Material #{i} \"{}\": {}. The game's warp setup for bmwr models can crash on it.", m.name, why.join(", ")));
        }
    }
    out
}

/// SuperBMD with the vanilla model as its materials file, in strict order: output material `i` is the vanilla
/// material `map[i]` exactly as Nintendo made it, or the Blender one where `map[i]` is None. `tex_names` renames the
/// vanilla textures and `tex_new` swaps a texture's picture.
pub fn lock_materials(built: &[u8], vanilla: &[u8], map: &[Option<usize>], tex_names: &[String], tex_new: &HashMap<usize, NewTexture>) -> Result<Vec<u8>, FormatError> {
    let out = matmerge::superbmd_materials(built, vanilla, map, tex_names)?;
    if tex_new.is_empty() {
        return Ok(out);
    }
    let b = crate::bmd::read(&out, "locked")?;
    crate::texedit::replace_textures(&out, &b, tex_new)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names() {
        assert!(blender_dup("Skin.001") && blender_dup("a.123") && !blender_dup("Skin") && !blender_dup("v1.01") && !blender_dup(".001"));
        assert_eq!(without_dup("Body.003"), "Body");
        assert_eq!(game_name("Body Mat.001"), "Body Mat.001");
        assert_eq!(game_name("Kéy"), "K_y");
    }

    #[test]
    fn link_models_by_file_name() {
        assert_eq!(link_model("Kmdl.arc:bmdr/al.bmd").map(|m| m.needs), Some(18));
        assert_eq!(link_model("ZL.BMD").map(|m| m.outfit), Some("Zora armour"));
        assert_eq!(link_model("ml_head.bdl").map(|m| m.needs), Some(3));
        assert!(link_model("al_face.bmd").is_none());
        for m in LINK_MODELS {
            assert!(m.uses.iter().all(|u| (u.0 as usize) < m.needs), "{}", m.file);
        }
    }
}

#[cfg(test)]
mod lock_tests {
    use super::*;
    use crate::import::{to_bmd, Image, Material, Mesh, Place, Scene, IDENT};

    fn tri(material: Option<usize>, y: f32) -> Mesh {
        Mesh { name: "m".into(), object: "o".into(), material, pos: vec![[0.0, y, 0.0], [1.0, y, 0.0], [0.0, y + 1.0, 0.0]], tris: vec![[0, 1, 2]], ..Default::default() }
    }

    #[test]
    fn a_locked_model_keeps_the_vanilla_materials_in_order() {
        let img = |n: &str| Image { name: n.into(), width: 8, height: 8, rgba: vec![200; 256] };
        let place = Place { scale: 1.0, up_z: false, align: IDENT };
        let vanilla = Scene {
            metres: 1.0,
            images: vec![img("cloth"), img("skin")],
            materials: ["tunic", "belt", "skin"].iter().enumerate().map(|(k, n)| Material { name: n.to_string(), image: Some(k.min(1)), ..Default::default() }).collect(),
            meshes: vec![tri(Some(0), 0.0), tri(Some(1), 1.0), tri(Some(2), 2.0)],
            ..Default::default()
        };
        let (vb, _) = to_bmd(&vanilla, place).unwrap();
        let v = crate::bmd::read(&vb, "vanilla").unwrap();
        let names: Vec<String> = v.materials.iter().map(|m| m.name.clone()).collect();
        // Blender: three meshes with materials named like the vanilla ones (out of order) and one of its own
        let mine = Scene {
            metres: 1.0,
            images: vec![img("hatpic")],
            materials: ["skin", "Tunic", "belt.001", "hat"].iter().enumerate().map(|(k, n)| Material { name: n.to_string(), image: if k == 3 { Some(0) } else { None }, ..Default::default() }).collect(),
            meshes: vec![tri(Some(0), 0.0), tri(Some(1), 3.0), tri(Some(2), 6.0), tri(Some(3), 9.0)],
            ..Default::default()
        };
        let (s, map) = crate::import::superbmd_scene(&mine, &names);
        assert_eq!(map, vec![Some(0), Some(1), Some(2), None]);
        let (built, _) = to_bmd(&s, place).unwrap();
        let out = lock_materials(&built, &vb, &map, &v.texture_names, &HashMap::new()).unwrap();
        let b = crate::bmd::read(&out, "locked").unwrap();
        assert_eq!(b.materials.iter().map(|m| m.name.as_str()).collect::<Vec<_>>(), ["tunic", "belt", "skin", "hat"]);
        for k in 0..3 {
            let strip = |m: &crate::bmd::Material| {
                let mut m = m.clone();
                m.index = 0;
                format!("{m:?}")
            };
            assert_eq!(strip(&b.materials[k]), strip(&v.materials[k]), "vanilla material {k} copied exactly");
        }
        assert_eq!(&b.texture_names[..2], &v.texture_names[..]);
        assert!(b.texture_names.iter().any(|t| t == "hatpic"), "{:?}", b.texture_names);
        assert_eq!(shapes_per_material(&b), vec![1, 1, 1, 1]);
        let p = order_problems(&b, &v, "vanilla.bmd");
        assert!(p.len() == 1 && p[0].contains("extra 1"), "{p:?}");
        let (_, rep) = crate::check::failsafe(&out, Some(&vb)).unwrap();
        assert!(rep.is_clean(), "{}", rep.summary());
    }

    #[test]
    fn two_meshes_on_one_vanilla_material_are_flagged() {
        let place = Place { scale: 1.0, up_z: false, align: IDENT };
        let vanilla = Scene { metres: 1.0, materials: ["a", "b"].iter().map(|n| Material { name: n.to_string(), ..Default::default() }).collect(), meshes: vec![tri(Some(0), 0.0), tri(Some(1), 1.0)], ..Default::default() };
        let (vb, _) = to_bmd(&vanilla, place).unwrap();
        let v = crate::bmd::read(&vb, "vanilla").unwrap();
        let names: Vec<String> = v.materials.iter().map(|m| m.name.clone()).collect();
        let mine = Scene { metres: 1.0, materials: vec![Material { name: "a".into(), ..Default::default() }], meshes: vec![tri(Some(0), 0.0), tri(Some(0), 3.0)], ..Default::default() };
        let (s, map) = crate::import::superbmd_scene(&mine, &names);
        let (built, _) = to_bmd(&s, place).unwrap();
        let b = crate::bmd::read(&lock_materials(&built, &vb, &map, &v.texture_names, &HashMap::new()).unwrap(), "x").unwrap();
        let p = order_problems(&b, &v, "vanilla.bmd");
        assert!(p.iter().any(|x| x.contains("Material #1 is named \"a\"")), "{p:?}");
    }

    #[test]
    fn link_flag_warns_on_a_short_body() {
        let place = Place { scale: 1.0, up_z: false, align: IDENT };
        let s = Scene { metres: 1.0, materials: vec![Material { name: "a".into(), ..Default::default() }], meshes: vec![tri(Some(0), 0.0)], ..Default::default() };
        let (d, _) = to_bmd(&s, place).unwrap();
        let b = crate::bmd::read(&d, "zl.bmd").unwrap();
        let p = link_problems("Zmdl.arc:bmdr/zl.bmd", &b);
        assert!(p.iter().any(|x| x.contains("materials 0 to 13") && x.contains("crashes")), "{p:?}");
        assert!(link_problems("some_prop.bmd", &b).is_empty());
    }
}
