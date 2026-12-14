use std::collections::HashMap;

use cubify_formats::anim::{sample_keys, Anim, Kind};
use cubify_formats::bmd::Bmd;

#[derive(Clone, Debug, Default)]
pub struct AnimState {
    pub texmtx: HashMap<(usize, usize), [Option<f32>; 5]>,
    pub tc: HashMap<(usize, usize), [Option<f32>; 4]>,
    pub kc: HashMap<(usize, usize), [Option<f32>; 4]>,
    pub tex: HashMap<(usize, usize), u16>,
    pub posed: bool,
}

pub struct Player {
    pub playing: bool,
    pub frame: f32,
    pub speed: f32,
    pub list: Vec<Anim>,
    pub cloud: [f32; 2],
    /// The sky clouds' scroll (vrbox_kumo: material 0 tex 0 / 1, material 1 tex 0 / 1), as the game's d_a_vrbox2 moves them.
    pub kumo: [f32; 4],
}

impl Default for Player {
    fn default() -> Self {
        Self { playing: false, frame: 0.0, speed: 1.0, list: Vec::new(), cloud: [0.0, 0.0], kumo: [0.0; 4] }
    }
}

pub fn apply(bmd: &mut Bmd, st: &mut AnimState, a: &Anim, f: f32) {
    let t = a.time(f);
    let mat_idx = |bmd: &Bmd, nm: &str| bmd.materials.iter().position(|m| m.name == nm);
    match &a.kind {
        Kind::Btk { rot_scale, tracks, sc, ro, tr } => {
            let rs = 180.0 * rot_scale / 180.0;
            for track in tracks {
                let Some(mi) = mat_idx(bmd, &track.mat) else { continue };
                let k = &track.keys;
                let su = sample_keys(&k[0], sc, t, 1.0);
                let sv = sample_keys(&k[3], sc, t, 1.0);
                let ru = sample_keys(&k[1], ro, t, rs);
                let tu = sample_keys(&k[2], tr, t, 1.0);
                let tv = sample_keys(&k[5], tr, t, 1.0);
                st.texmtx.insert((mi, track.tm as usize), [su, sv, ru, tu, tv]);
            }
        }
        Kind::Brk { tracks, data } => {
            for track in tracks {
                let Some(mi) = mat_idx(bmd, &track.mat) else { continue };
                let mut c = [None; 4];
                for (j, kt) in track.ch.iter().enumerate() {
                    c[j] = data.get(track.base + j).and_then(|arr| sample_keys(kt, arr, t, 1.0)).map(|v| v / 255.0);
                }
                if track.konst {
                    st.kc.insert((mi, track.reg as usize), c);
                } else {
                    st.tc.insert((mi, track.reg as usize), c);
                }
            }
        }
        Kind::Btp { tracks } => {
            for track in tracks {
                let Some(mi) = mat_idx(bmd, &track.mat) else { continue };
                if track.frames.is_empty() {
                    continue;
                }
                let k = (t.floor().max(0.0) as usize).min(track.frames.len() - 1);
                st.tex.insert((mi, track.map as usize), track.frames[k]);
            }
        }
        Kind::Bck { rot_scale, tracks, sc, ro, tr } => {
            let rs = std::f32::consts::PI / 32768.0 * rot_scale;
            let pose: Vec<Option<([f32; 3], [f32; 3], [f32; 3])>> = tracks
                .iter()
                .enumerate()
                .map(|(j, k)| {
                    let jt = bmd.joints.get(j)?;
                    let g = |kt, arr: &Vec<f32>, dflt: f32, s: f32| sample_keys(kt, arr, t, s).unwrap_or(dflt);
                    Some((
                        [g(&k[0], sc, jt.scale[0], 1.0), g(&k[3], sc, jt.scale[1], 1.0), g(&k[6], sc, jt.scale[2], 1.0)],
                        [g(&k[1], ro, jt.rotation[0], rs), g(&k[4], ro, jt.rotation[1], rs), g(&k[7], ro, jt.rotation[2], rs)],
                        [g(&k[2], tr, jt.translation[0], 1.0), g(&k[5], tr, jt.translation[1], 1.0), g(&k[8], tr, jt.translation[2], 1.0)],
                    ))
                })
                .collect();
            bmd.repose(&pose);
            st.posed = true;
        }
    }
}

fn base_and_arc(name: &str) -> (String, String) {
    let base = name.rsplit(['/', ':']).next().unwrap_or(name);
    let base = base.rsplit_once('.').map(|(a, _)| a).unwrap_or(base).to_ascii_lowercase();
    let arc = name.split(':').next().unwrap_or("").to_string();
    (base, arc)
}

pub fn auto_bind(anim_name: &str, model_name: &str) -> bool {
    base_and_arc(anim_name) == base_and_arc(model_name)
}

pub fn is_anim(name: &str) -> bool {
    let n = name.to_ascii_lowercase();
    n.ends_with(".btk") || n.ends_with(".brk") || n.ends_with(".bck") || n.ends_with(".btp")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn binds_by_name_in_the_same_archive() {
        assert!(auto_bind("STG_00.arc:bmdp/vrbox_sun.btk", "STG_00.arc:bmdp/vrbox_sun.bmd"));
        assert!(!auto_bind("R00_00.arc:bmdp/vrbox_sun.btk", "STG_00.arc:bmdp/vrbox_sun.bmd"));
    }
}
