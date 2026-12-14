//! Replace in archive: put an imported model in place of a model in a game archive, in one guided panel.
//! "Replace from which .arc?" (picked from the game dump) -> match (as Match vanilla model) -> fine-tune on top of
//! the match -> the archive's own skeleton + automatic weights -> pose check and stress poses ->
//! "Animations from which .arc?" -> save a copy of the archive with only that model swapped, or send it to the
//! .dusk as a single-file replacement. Also the game dump folder (remembered) and Find in dump.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use cubify_formats::{bmd, rarc, yaz0};
use cubify_mesh::rig::{self, Skeleton};
use cubify_mesh::mesh::{self, V3};
use eframe::egui;
use serde_json::{json, Value};

use crate::importer::Tune;
use crate::{theme, App};

type Res = Result<Value, String>;

pub const COMMANDS: [&str; 3] = ["dump_folder", "find_in_dump", "replace"];

/// One import being put in place of a game model.
#[derive(Clone)]
pub struct Replace {
    /// The game archive (from the dump) and the model inside it.
    pub arc: PathBuf,
    pub member: String,
    pub weighted: bool,
    pub anim_arcs: Vec<PathBuf>,
    pub anims: Vec<String>,
    pub warnings: Vec<String>,
    /// Custom animations: each replaces the vanilla file with the same name (vanilla code loads files by name or number).
    pub custom: bool,
    pub custom_anims: Vec<(String, Vec<u8>)>,
}

#[derive(Default)]
pub struct ReplaceUi {
    /// Points whose weights were painted by hand (kept when weights are redone).
    pub painted: HashSet<u32>,
    /// The edited model's points when it was last weighted, to notice moves after weighting.
    reference: Option<(String, Arc<Vec<V3>>, u64)>,
    /// Points moved since the weights were made: waiting for the user's answer.
    pub question: Option<(String, Vec<u32>)>,
    pub find_query: String,
    pub find: Arc<Mutex<FindState>>,
    pub msg: String,
}

#[derive(Default, Clone)]
pub struct FindState {
    pub busy: bool,
    pub done: usize,
    pub total: usize,
    pub hits: Vec<Hit>,
    pub error: Option<String>,
}

#[derive(Clone, Debug)]
pub struct Hit {
    pub arc: PathBuf,
    pub member: String,
    pub score: f32,
    pub why: String,
}

// ---- the game dump folder (remembered in settings.json) ----

fn settings_file() -> PathBuf {
    theme::folder().parent().map(|p| p.join("settings.json")).unwrap_or_else(|| PathBuf::from("settings.json"))
}

pub fn dump_folder() -> Option<PathBuf> {
    // tests never read the user's own settings
    if cfg!(test) {
        return std::env::var_os("CUBIFY_TEST_DUMP").map(PathBuf::from).filter(|p| p.is_dir());
    }
    let t = std::fs::read_to_string(settings_file()).ok()?;
    let v: Value = serde_json::from_str(&t).ok()?;
    v.get("dump_folder").and_then(|x| x.as_str()).map(PathBuf::from).filter(|p| p.is_dir())
}

pub fn set_dump_folder(p: &Path) -> Result<PathBuf, String> {
    let res = res_dir(p).ok_or_else(|| format!("{} doesn't look like a game dump: no res folder with Object / Stage in it", p.display()))?;
    let path = settings_file();
    let mut v: Value = std::fs::read_to_string(&path).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_else(|| json!({}));
    if let Some(o) = v.as_object_mut() {
        o.insert("dump_folder".into(), p.display().to_string().into());
    }
    if let Some(d) = path.parent() {
        let _ = std::fs::create_dir_all(d);
    }
    std::fs::write(&path, serde_json::to_string_pretty(&v).unwrap_or_default()).map_err(|e| e.to_string())?;
    Ok(res)
}

/// The dump's res folder (the one holding Object and Stage), wherever in it the user pointed.
pub fn res_dir(p: &Path) -> Option<PathBuf> {
    let has = |d: &Path| d.join("Object").is_dir() || d.join("Stage").is_dir();
    for c in [p.join("files").join("res"), p.join("res"), p.to_path_buf(), p.join("DATA").join("files").join("res")] {
        if has(&c) {
            return Some(c);
        }
    }
    if p.file_name().is_some_and(|n| n.eq_ignore_ascii_case("res")) && has(p) {
        return Some(p.to_path_buf());
    }
    None
}

/// Does the game have a file at this disc path ("res/Object/Xxx.arc")? None when no dump folder is set.
pub fn dump_has(disc: &str) -> Option<bool> {
    let res = res_dir(&dump_folder()?)?;
    let rel = disc.strip_prefix("res/").unwrap_or(disc);
    let p = res.join(rel);
    if p.exists() {
        return Some(true);
    }
    // the same name with the other archive ending
    let alt = if let Some(s) = rel.strip_suffix(".arc") { format!("{s}.szs") } else if let Some(s) = rel.strip_suffix(".szs") { format!("{s}.arc") } else { return Some(false) };
    Some(res.join(alt).exists())
}

/// The game archive (disc path) an archive name would replace, if one with the same name exists anywhere in
/// the dump's res folder.
pub fn same_named_in_dump(name: &str) -> Option<String> {
    let res = res_dir(&dump_folder()?)?;
    let want = name.to_ascii_lowercase();
    let stem = want.trim_end_matches(".arc").trim_end_matches(".szs").to_string();
    let mut stack = vec![res.clone()];
    while let Some(d) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&d) else { continue };
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() {
                stack.push(p);
            } else if let Some(n) = p.file_name().map(|n| n.to_string_lossy().to_ascii_lowercase()) {
                if (n.ends_with(".arc") || n.ends_with(".szs")) && n.trim_end_matches(".arc").trim_end_matches(".szs") == stem {
                    let rel = p.strip_prefix(&res).ok()?.iter().map(|x| x.to_string_lossy().into_owned()).collect::<Vec<_>>().join("/");
                    return Some(format!("res/{rel}"));
                }
            }
        }
    }
    None
}

pub const WHOLE_ARCHIVE_NOTE: &str = "Whole archives are for adding NEW archives to the game only. They are not for standard replacements: to change a game model, animation or texture, replace the single file inside the game's archive (\"Inside archive…\").";

// ---- Find in dump ----

fn extents(b: &bmd::Bmd) -> Option<[f32; 3]> {
    let (mut lo, mut hi) = ([f32::MAX; 3], [f32::MIN; 3]);
    if let Some(va) = b.vertex_arrays.get(&9) {
        for p in va.data.chunks(va.components.max(1)) {
            if p.len() < 3 {
                continue;
            }
            for a in 0..3 {
                lo[a] = lo[a].min(p[a]);
                hi[a] = hi[a].max(p[a]);
            }
        }
    }
    (lo[0] <= hi[0]).then(|| [hi[0] - lo[0], hi[1] - lo[1], hi[2] - lo[2]])
}

fn shape_score(a: [f32; 3], b: [f32; 3]) -> f32 {
    // proportions (sorted, relative to the biggest side) and the overall size, both on a log scale
    let n = |v: [f32; 3]| {
        let mut s = v.map(|x| x.max(1e-3));
        s.sort_by(|x, y| y.partial_cmp(x).unwrap_or(std::cmp::Ordering::Equal));
        s
    };
    let (a, b) = (n(a), n(b));
    let prop: f32 = (1..3).map(|i| ((a[i] / a[0]).ln() - (b[i] / b[0]).ln()).abs()).sum();
    let size = (a[0].ln() - b[0].ln()).abs();
    1.0 / (1.0 + 2.0 * prop + 0.5 * size)
}

/// Searches the dump in the background: by name (archive or model name containing the text) or by shape (models
/// whose proportions and size are closest to `like`).
pub fn start_find(state: Arc<Mutex<FindState>>, query: String, like: Option<[f32; 3]>, joints: Option<usize>) -> Result<(), String> {
    let dump = dump_folder().ok_or("set your game dump folder first")?;
    let res = res_dir(&dump).ok_or("the dump folder has no res folder")?;
    let mut arcs = Vec::new();
    let mut stack = vec![res.clone()];
    while let Some(d) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&d) else { continue };
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() {
                stack.push(p);
            } else if p.extension().is_some_and(|x| x.eq_ignore_ascii_case("arc") || x.eq_ignore_ascii_case("szs")) {
                arcs.push(p);
            }
        }
    }
    arcs.sort();
    {
        let mut st = state.lock().map_err(|_| "busy")?;
        if st.busy {
            return Err("a search is already running".into());
        }
        *st = FindState { busy: true, done: 0, total: arcs.len(), hits: vec![], error: None };
    }
    let q = query.to_ascii_lowercase();
    std::thread::spawn(move || {
        let mut hits = Vec::new();
        for (k, arc) in arcs.iter().enumerate() {
            let aname = arc.file_name().map(|n| n.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
            let name_hit = !q.is_empty() && aname.contains(&q);
            // a name search only opens archives whose own name doesn't already match
            if let Ok(raw) = std::fs::read(arc) {
                if let Ok(data) = yaz0::decompress_if_needed(&raw) {
                    if let Ok(a) = rarc::read(&data) {
                        for f in &a.files {
                            let low = f.path.to_ascii_lowercase();
                            if !(low.ends_with(".bmd") || low.ends_with(".bdl")) {
                                continue;
                            }
                            if like.is_none() {
                                if name_hit || low.contains(&q) {
                                    hits.push(Hit { arc: arc.clone(), member: f.path.clone(), score: if low.contains(&q) { 2.0 } else { 1.0 }, why: "name".into() });
                                }
                                continue;
                            }
                            let Ok(d) = yaz0::decompress_if_needed(&f.data) else { continue };
                            let Ok(b) = bmd::read(&d, &f.path) else { continue };
                            let Some(e) = extents(&b) else { continue };
                            let mut sc = shape_score(like.unwrap(), e);
                            if let Some(j) = joints {
                                if j > 1 && b.joints.len() == j {
                                    sc += 0.5;
                                }
                            }
                            if !q.is_empty() && (name_hit || low.contains(&q)) {
                                sc += 1.0;
                            }
                            hits.push(Hit { arc: arc.clone(), member: f.path.clone(), score: sc, why: format!("{:.0} x {:.0} x {:.0}, {} joints", e[0], e[1], e[2], b.joints.len()) });
                        }
                    }
                }
            }
            if let Ok(mut st) = state.lock() {
                st.done = k + 1;
            }
        }
        hits.sort_by(|a, b| b.score.partial_cmp(&a.score).unwrap_or(std::cmp::Ordering::Equal));
        hits.truncate(60);
        if let Ok(mut st) = state.lock() {
            st.hits = hits;
            st.busy = false;
        }
    });
    Ok(())
}

// ---- the replace steps ----

fn import_index(app: &App, b: &Value) -> Result<usize, String> {
    if app.imports.is_empty() {
        return Err("import a model first (import {path})".into());
    }
    match b.get("model").and_then(|v| v.as_str()) {
        Some(n) => app.imports.iter().position(|i| i.name == n || i.name.ends_with(n)).ok_or_else(|| format!("no imported model {n}")),
        None => Ok(app.imports.len() - 1),
    }
}

/// Step 1: the archive and the model in it -> the match.
pub fn start(app: &mut App, i: usize, arc: &Path, member: Option<&str>) -> Result<String, String> {
    let models = crate::importer::vanilla_models(arc)?;
    let chosen = match member {
        Some(m) => models.iter().position(|(n, _)| n == m || n.ends_with(m)).ok_or_else(|| format!("{} has no model {m} (it has: {})", arc.display(), models.iter().map(|x| x.0.as_str()).collect::<Vec<_>>().join(", ")))?,
        None => crate::importer::likely_model(&models, &app.imports[i].name),
    };
    let member = models[chosen].0.clone();
    crate::importer::match_to(app, i, arc.to_path_buf(), models, chosen, 0);
    app.imports[i].replace = Some(Replace { arc: arc.to_path_buf(), member: member.clone(), weighted: false, anim_arcs: vec![arc.to_path_buf()], anims: vec![], warnings: vec![], custom: false, custom_anims: vec![] });
    Ok(format!("{} will replace {member} in {}", app.imports[i].name, arc.file_name().map(|n| n.to_string_lossy()).unwrap_or_default()))
}

/// The model picked in the archive changed (the "which model" list, or a new match): the replacement
/// follows it, so the skeleton, Save and the .dusk entry all use the same model. Weights and animations
/// were made for the old model's skeleton, so they are cleared to be done again.
pub fn follow_pick(app: &mut App, i: usize) {
    let Some((path, now)) = app.imports[i].vanilla.as_ref().map(|p| (p.path.clone(), p.models[p.chosen].0.clone())) else { return };
    let Some(r) = app.imports[i].replace.as_mut() else { return };
    if r.arc != path {
        app.imports[i].replace = None;
        return;
    }
    if r.member == now {
        return;
    }
    let was = std::mem::replace(&mut r.member, now.clone());
    let redo = r.weighted || !r.anims.is_empty();
    r.weighted = false;
    r.anims.clear();
    r.anim_arcs = vec![r.arc.clone()];
    r.warnings = if redo { vec![format!("Now replacing {now} (was {was}): press Skeleton + automatic weights again, then load the animations again")] } else { vec![] };
    app.replace.reference = None;
    app.replace.question = None;
    app.replace.msg = format!("Now replacing {now}");
}

/// Switch to another model in the same archive (what the "which model" list does).
pub fn switch_member(app: &mut App, i: usize, m: &str) -> Result<String, String> {
    let p = app.imports[i].vanilla.as_ref().ok_or("match it first (Replace from which .arc?)")?;
    let c = p.models.iter().position(|(n, _)| n == m || n.ends_with(m)).ok_or_else(|| format!("the archive has no model {m} (it has: {})", p.models.iter().map(|x| x.0.as_str()).collect::<Vec<_>>().join(", ")))?;
    let (path, models) = (p.path.clone(), p.models.clone());
    crate::importer::match_to(app, i, path, models, c, 0);
    Ok(app.imports[i].replace.as_ref().map(|r| format!("Now replacing {}", r.member)).unwrap_or_default())
}

fn vanilla_bytes(app: &App, i: usize) -> Option<Vec<u8>> {
    app.imports[i].vanilla.as_ref().map(|p| p.models[p.chosen].1.clone())
}

/// Step 3: the archive's skeleton + automatic weights (weights on same-named joints kept).
pub fn weights(app: &mut App, i: usize) -> Result<String, String> {
    let name = app.imports[i].name.clone();
    let vb = vanilla_bytes(app, i).ok_or("match it first (Replace from which .arc?)")?;
    if app.shape.session.as_ref().is_none_or(|s| s.model != name) {
        crate::shape::begin(app, &name)?;
    }
    let msg = crate::rigtab::import_skeleton_bytes(app, &vb, "the archive's model")?;
    app.replace.painted.clear();
    remember(app);
    let warn = pose_check(app);
    if let Some(r) = app.imports[i].replace.as_mut() {
        r.weighted = true;
        r.warnings = warn.clone();
    }
    Ok(if warn.is_empty() { msg } else { format!("{msg}. Pose check: {}", warn.join("; ")) })
}

fn remember(app: &mut App) {
    if let Some(s) = app.shape.session.as_ref() {
        app.replace.reference = Some((s.model.clone(), s.mesh.points.clone(), s.revision));
        app.replace.question = None;
    }
}

/// Every frame: after weighting, notice points that moved and ask what to do with their weights.
pub fn tick(app: &mut App) {
    let Some(s) = app.shape.session.as_ref() else { return };
    let Some((model, pts, rev)) = app.replace.reference.as_ref() else { return };
    if *model != s.model || *rev == s.revision || app.replace.question.is_some() {
        return;
    }
    let now = &s.mesh.points;
    let moved: Vec<u32> = if now.len() != pts.len() {
        (0..now.len() as u32).filter(|&k| pts.get(k as usize).is_none_or(|p| mesh::len(mesh::sub(*p, now[k as usize])) > 0.01)).collect()
    } else {
        (0..now.len()).filter(|&k| mesh::len(mesh::sub(pts[k], now[k])) > 0.01).map(|k| k as u32).collect()
    };
    let (m, r) = (s.model.clone(), s.revision);
    if moved.is_empty() {
        if let Some(x) = app.replace.reference.as_mut() {
            x.2 = r;
        }
        return;
    }
    app.replace.question = Some((m, moved));
}

/// The answer: redo the automatic weights for what moved (hand-painted kept), or keep the weights.
pub fn answer(app: &mut App, redo: bool) -> Result<String, String> {
    let (_, moved) = app.replace.question.take().ok_or("no question waiting")?;
    let msg = if redo {
        let s = app.shape.session.as_mut().ok_or("edit the model first")?;
        let pts: Vec<u32> = moved.into_iter().filter(|p| !app.replace.painted.contains(p)).collect();
        crate::shape::record(s, "Automatic weights (moved)");
        let sk = Skeleton::from_bmd(&s.bmd);
        let w = rig::auto_weights(&s.mesh, &sk, Some(&pts), None);
        let n = rig::set_point_weights(&mut s.mesh, &w);
        s.changed();
        format!("Redid the automatic weights on {n} corners of {} moved points (hand-painted ones kept)", pts.len())
    } else {
        "Kept the weights as they are".to_string()
    };
    remember(app);
    if let Some(s) = app.shape.session.as_ref() {
        if let Some(x) = app.replace.reference.as_mut() {
            x.2 = s.revision + 1;
        }
    }
    Ok(msg)
}

/// Warns where the mesh round a joint doesn't sit along its bone: a sign that the model's pose differs from the
/// skeleton's rest pose (e.g. arms down against a T-pose).
pub fn pose_check(app: &App) -> Vec<String> {
    let Some(s) = app.shape.session.as_ref() else { return vec![] };
    let sk = Skeleton::from_bmd(&s.bmd);
    let w = rig::point_weights(&s.mesh);
    let mut out = Vec::new();
    for j in 0..sk.joints.len() {
        if sk.children(j).is_empty() {
            continue;
        }
        let (h, t) = sk.bone(j);
        let axis = mesh::sub(t, h);
        let len = mesh::len(axis);
        if len < 8.0 {
            continue;
        }
        let dir = mesh::scale(axis, 1.0 / len);
        let mut ds = Vec::new();
        let mut beyond = 0usize;
        for (pi, wt) in w.iter().enumerate() {
            let Some(top) = wt.iter().max_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal)) else { continue };
            if top.0 as usize != j || top.1 < 0.6 {
                continue;
            }
            let d = mesh::sub(s.mesh.points[pi], h);
            let along = mesh::dot(d, dir);
            let off = mesh::len(mesh::sub(d, mesh::scale(dir, along)));
            ds.push(off / len);
            if along < -0.3 * len || along > 1.5 * len {
                beyond += 1;
            }
        }
        if ds.len() < 8 {
            continue;
        }
        ds.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        let med = ds[ds.len() / 2];
        if med > 0.9 || beyond * 3 > ds.len() {
            out.push(format!("the mesh on {} doesn't lie along its bone ({:.0}% of the bone's length off it) - is the model in the same pose as the skeleton?", sk.joints[j].name, med * 100.0));
        }
    }
    out.truncate(8);
    out
}

/// A stress pose on every joint (the Rig tab shows it): bend, twist, arms/legs out, or back to rest.
pub fn stress(app: &mut App, kind: &str) -> Result<String, String> {
    let s = app.shape.session.as_ref().ok_or("edit the model first")?;
    let sk = Skeleton::from_bmd(&s.bmd);
    app.rig.pose.clear();
    let deg = |d: f32| d.to_radians();
    for (j, jt) in sk.joints.iter().enumerate().skip(1) {
        let n = jt.name.to_ascii_lowercase();
        let r = match kind {
            "bend" => [0.0, 0.0, deg(35.0)],
            "twist" => [deg(35.0), 0.0, 0.0],
            "spread" => {
                if n.contains("arm") || n.contains("ude") || n.contains("shoulder") || n.contains("kata") {
                    [0.0, 0.0, deg(if n.contains('r') && !n.contains('l') { -60.0 } else { 60.0 })]
                } else if n.contains("leg") || n.contains("ashi") || n.contains("thigh") || n.contains("momo") {
                    [0.0, deg(30.0), 0.0]
                } else {
                    continue;
                }
            }
            "rest" => continue,
            k => return Err(format!("stress pose \"{k}\": use bend, twist, spread or rest")),
        };
        app.rig.pose.insert(j, r);
    }
    app.tab = crate::Tab::Rig;
    Ok(match kind {
        "rest" => "Back to the rest pose".into(),
        k => format!("Stress pose \"{k}\" on {} joints (Rig tab): look for stretched or torn parts", app.rig.pose.len()),
    })
}

/// Step 6: animations from an archive (only those that fit the skeleton), bound to the model.
pub fn anims_from(app: &mut App, i: usize, arc: &Path) -> Result<String, String> {
    let name = app.imports[i].name.clone();
    let joints = app.shape.session.as_ref().filter(|s| s.model == name).map(|s| s.bmd.joints.len()).or_else(|| app.imports[i].vanilla.as_ref().map(|p| p.model.joints.len())).ok_or("match it first")?;
    let raw = std::fs::read(arc).map_err(|e| format!("{}: {e}", arc.display()))?;
    let data = yaz0::decompress_if_needed(&raw).map_err(|e| e.to_string())?;
    let a = rarc::read(&data).map_err(|e| e.to_string())?;
    let mut fit = Vec::new();
    let mut skipped = 0;
    let aname = arc.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    for f in &a.files {
        if !f.path.to_ascii_lowercase().ends_with(".bck") {
            continue;
        }
        let Ok(d) = yaz0::decompress_if_needed(&f.data) else { continue };
        let Ok(Some(an)) = cubify_formats::anim::read(&d, &format!("{aname}:{}", f.path)) else { continue };
        let n = match &an.kind {
            cubify_formats::anim::Kind::Bck { tracks, .. } => tracks.len(),
            _ => 0,
        };
        if n != joints {
            skipped += 1;
            continue;
        }
        // Only the first one starts playing; the rest are listed in the View tab to pick with ▶.
        let bound = if fit.is_empty() && !app.view.as_ref().is_some_and(|v| v.models.iter().any(|m| m.name == name && !m.playing.is_empty())) { vec![name.clone()] } else { vec![] };
        fit.push(an.name.clone());
        app.pending_anims.push((an, bound));
    }
    if let Some(r) = app.imports[i].replace.as_mut() {
        if !r.anim_arcs.contains(&arc.to_path_buf()) {
            r.anim_arcs.push(arc.to_path_buf());
        }
        r.anims.extend(fit.iter().cloned());
    }
    Ok(format!("{} animations fit the skeleton ({joints} joints; {skipped} others left out). The first is playing; pick another with ▶ in the View tab's Animations", fit.len()))
}

/// Step 7a: a copy of the archive with only the model swapped (every other file byte for byte the same).
pub fn save_copy(app: &App, i: usize, out: &Path) -> Result<String, String> {
    let r = app.imports[i].replace.as_ref().ok_or("pick the archive first")?;
    let bytes = crate::importer::current(app, i)?;
    let raw = std::fs::read(&r.arc).map_err(|e| format!("{}: {e}", r.arc.display()))?;
    let data = yaz0::decompress_if_needed(&raw).map_err(|e| e.to_string())?;
    let arc = rarc::read(&data).map_err(|e| e.to_string())?;
    let mut rep = std::collections::HashMap::new();
    rep.insert(r.member.clone(), bytes);
    if r.custom {
        for ((_, b), t) in r.custom_anims.iter().zip(custom_targets(r)) {
            if let Some((p, _, member)) = t.filter(|t| t.0 == r.arc) {
                let _ = p;
                rep.insert(member, b.clone());
            }
        }
    }
    let outb = rarc::write(&arc, &rep).map_err(|e| e.to_string())?;
    if out.canonicalize().ok() == r.arc.canonicalize().ok() {
        return Err("that is the archive from your dump: save the copy somewhere else (the dump is never overwritten)".into());
    }
    std::fs::write(out, &outb).map_err(|e| format!("{}: {e}", out.display()))?;
    Ok(format!("Saved {} with only {} replaced", out.display(), r.member))
}

/// Where each custom animation goes: the vanilla file with its name in the replaced archive or an animations archive
/// (archive path, its root folder, the file's path in it). None = no vanilla file has that name.
fn custom_targets(r: &Replace) -> Vec<Option<(PathBuf, String, String)>> {
    let mut arcs: Vec<(PathBuf, rarc::Archive)> = Vec::new();
    for p in std::iter::once(&r.arc).chain(r.anim_arcs.iter()) {
        if arcs.iter().any(|(q, _)| q == p) {
            continue;
        }
        if let Ok(a) = std::fs::read(p).map_err(|e| e.to_string()).and_then(|raw| rarc::read(&raw).map_err(|e| e.to_string())) {
            arcs.push((p.clone(), a));
        }
    }
    r.custom_anims
        .iter()
        .map(|(n, _)| {
            arcs.iter().find_map(|(p, a)| {
                let names: Vec<String> = a.files.iter().map(|f| f.path.clone()).collect();
                crate::duskkind::find_member(&names, n).map(|m| (p.clone(), rarc::root_name(a), m.clone()))
            })
        })
        .collect()
}

/// The warnings for a replacement: Link's fixed materials, the vanilla material order (when not locked), custom
/// animations. They only warn.
pub fn checks(app: &App, i: usize) -> Vec<String> {
    let Some(r) = app.imports[i].replace.as_ref() else { return vec![] };
    let imp = &app.imports[i];
    let mut out = crate::editor::warnings(imp);
    let b = match crate::importer::current(app, i).and_then(|d| bmd::read(&d, &imp.name).map_err(|e| e.to_string())) {
        Ok(b) => b,
        Err(e) => return vec![format!("the model couldn't be read for the checks: {e}")],
    };
    out.extend(cubify_formats::fit::link_problems(&r.member, &b));
    if !crate::editor::locked(imp) {
        if let Some(vb) = vanilla_bytes(app, i).and_then(|v| bmd::read(&v, &r.member).ok()) {
            let short = r.member.rsplit('/').next().unwrap_or(&r.member).to_string();
            out.extend(cubify_formats::fit::order_problems(&b, &vb, &short));
        }
    }
    if r.custom {
        if r.custom_anims.is_empty() {
            out.push("Choose animations is picked but none were added: the vanilla animations play as they are.".into());
        }
        for ((n, bytes), t) in r.custom_anims.iter().zip(custom_targets(r)) {
            if t.is_none() {
                out.push(format!("{n}: no vanilla file has this name in the replaced archive or the animation archives, so the vanilla code never loads it. Rename it to the file it replaces (or add the archive it's in with Animations from which .arc?)."));
            }
            match crate::newarc::read_anim(n, bytes) {
                Ok(a) => out.extend(cubify_formats::fit::anim_problems(&b, &a, n)),
                Err(e) => out.push(e),
            }
        }
    }
    out
}

/// Step 7b: into the .dusk as a single-file replacement inside the game's archive.
pub fn to_dusk(app: &mut App, i: usize) -> Result<String, String> {
    let r = app.imports[i].replace.clone().ok_or("pick the archive first")?;
    let bytes = crate::importer::current(app, i)?;
    let raw = std::fs::read(&r.arc).map_err(|e| format!("{}: {e}", r.arc.display()))?;
    let data = yaz0::decompress_if_needed(&raw).map_err(|e| e.to_string())?;
    let arc = rarc::read(&data).map_err(|e| e.to_string())?;
    let dest = crate::duskkind::inside_dest(crate::duskkind::Kind::Models, &r.arc, &rarc::root_name(&arc), &r.member);
    app.dusk.project.files.retain(|e| e.dest != dest);
    app.dusk.project.files.push(crate::dusk::Entry::new(dest.clone(), crate::dusk::Source::Bytes(Arc::new(bytes))));
    let mut anims = 0;
    if r.custom {
        for ((n, b), t) in r.custom_anims.iter().zip(custom_targets(&r)) {
            if let Some((p, root, member)) = t {
                let d = crate::duskkind::inside_dest(crate::duskkind::Kind::Models, &p, &root, &member);
                app.dusk.project.files.retain(|e| e.dest != d);
                let mut e = crate::dusk::Entry::new(d, crate::dusk::Source::Bytes(Arc::new(b.clone())));
                e.custom = true;
                let _ = n;
                app.dusk.project.files.push(e);
                anims += 1;
            }
        }
    }
    if !app.dusk.project.kinds.contains(&crate::duskkind::Kind::Models) {
        app.dusk.project.kinds.push(crate::duskkind::Kind::Models);
    }
    app.dusk.open = true;
    let warn = checks(app, i);
    let n = warn.len();
    if let Some(rr) = app.imports[i].replace.as_mut() {
        rr.warnings = warn;
    }
    let a = if anims > 0 { format!(" and {anims} animations") } else { String::new() };
    Ok(format!("{dest}{a} added to the .dusk (only those files are swapped in game){}", if n > 0 { format!(", with {n} warnings (below)") } else { String::new() }))
}

pub fn set_tune(app: &mut App, i: usize, b: &Value) -> Result<(), String> {
    let p = app.imports[i].vanilla.as_mut().ok_or("match it first")?;
    let v3 = |v: Option<&Value>| -> Option<[f32; 3]> {
        let a = v?.as_array()?;
        Some([a.first()?.as_f64()? as f32, a.get(1)?.as_f64()? as f32, a.get(2)?.as_f64()? as f32])
    };
    if b.get("reset").and_then(|v| v.as_bool()) == Some(true) {
        p.tune = Tune::default();
    }
    if let Some(m) = v3(b.get("move")) {
        p.tune.offset = m;
    }
    if let Some(t) = v3(b.get("turn")) {
        p.tune.turn = t;
    }
    match b.get("scale") {
        Some(Value::Number(n)) => p.tune.scale = [n.as_f64().unwrap_or(1.0) as f32; 3],
        Some(v) => {
            if let Some(s) = v3(Some(v)) {
                p.tune.scale = s;
            }
        }
        None => {}
    }
    if b.get("mirror").and_then(|v| v.as_bool()) == Some(true) {
        p.tune.scale[0] = -p.tune.scale[0];
    }
    crate::importer::rebuild_pub(app, i);
    Ok(())
}

pub fn run(app: &mut App, cmd: &str, b: &Value) -> Res {
    match cmd {
        "dump_folder" => {
            if let Some(p) = b.get("path").and_then(|v| v.as_str()) {
                let res = set_dump_folder(Path::new(p))?;
                return Ok(json!({ "dump_folder": p, "res": res.display().to_string() }));
            }
            Ok(json!({ "dump_folder": dump_folder().map(|p| p.display().to_string()) }))
        }
        "find_in_dump" => {
            let st = app.replace.find.clone();
            if b.get("results").and_then(|v| v.as_bool()) == Some(true) {
                let s = st.lock().map_err(|_| "busy")?.clone();
                return Ok(json!({ "busy": s.busy, "done": s.done, "total": s.total, "hits": s.hits.iter().map(|h| json!({ "arc": h.arc.display().to_string(), "model": h.member, "score": (h.score * 100.0).round() / 100.0, "why": h.why })).collect::<Vec<_>>() }));
            }
            let q = b.get("name").and_then(|v| v.as_str()).unwrap_or("").to_string();
            let (like, joints) = match b.get("shape_of").and_then(|v| v.as_str()) {
                Some(m) => {
                    let i = app.imports.iter().position(|x| x.name == m || x.name.ends_with(m)).ok_or_else(|| format!("no imported model {m}"))?;
                    let imp = &app.imports[i];
                    let b2 = bmd::read(&imp.bytes, &imp.name).map_err(|e| e.to_string())?;
                    (extents(&b2), Some(imp.scene.joints.len()))
                }
                None => (None, None),
            };
            if q.is_empty() && like.is_none() {
                return Err("give \"name\" (part of an archive or model name) and/or \"shape_of\" (an imported model)".into());
            }
            start_find(st, q, like, joints)?;
            Ok(json!({ "started": true, "note": "running in the background: ask again with results: true" }))
        }
        "replace" => {
            let i = import_index(app, b)?;
            let mut done = Vec::new();
            if let Some(a) = b.get("arc").and_then(|v| v.as_str()) {
                done.push(start(app, i, Path::new(a), b.get("member").and_then(|v| v.as_str()))?);
            } else if let Some(m) = b.get("member").and_then(|v| v.as_str()) {
                done.push(switch_member(app, i, m)?);
            }
            if let Some(t) = b.get("tune") {
                set_tune(app, i, t)?;
                done.push("fine-tuned".into());
            }
            if b.get("weights").and_then(|v| v.as_bool()) == Some(true) {
                done.push(weights(app, i)?);
            }
            if let Some(a) = b.get("weights_answer").and_then(|v| v.as_str()) {
                done.push(answer(app, a == "redo")?);
            }
            if let Some(k) = b.get("stress").and_then(|v| v.as_str()) {
                done.push(stress(app, k)?);
            }
            if b.get("pose_check").and_then(|v| v.as_bool()) == Some(true) {
                let w = pose_check(app);
                done.push(if w.is_empty() { "pose check: fine".into() } else { format!("pose check: {}", w.join("; ")) });
            }
            if let Some(a) = b.get("anims_from").and_then(|v| v.as_str()) {
                done.push(anims_from(app, i, Path::new(a))?);
            }
            if let Some(p) = b.get("save_copy").and_then(|v| v.as_str()) {
                done.push(save_copy(app, i, Path::new(p))?);
            }
            if b.get("to_dusk").and_then(|v| v.as_bool()) == Some(true) {
                done.push(to_dusk(app, i)?);
            }
            let imp = &app.imports[i];
            Ok(json!({
                "model": imp.name, "done": done,
                "replaces": imp.replace.as_ref().map(|r| json!({ "arc": r.arc.display().to_string(), "model": r.member, "weighted": r.weighted, "animations": r.anims.len(), "warnings": r.warnings })),
                "tune": imp.vanilla.as_ref().map(|p| json!({ "move": p.tune.offset, "turn": p.tune.turn, "scale": p.tune.scale })),
                "matched": imp.vanilla.as_ref().map(|p| p.matched.notes.clone()),
                "weights_question": app.replace.question.as_ref().map(|(_, m)| json!({ "moved_points": m.len(), "answer_with": "weights_answer: redo | keep" })),
                "checklist": imp.report,
            }))
        }
        _ => Err(format!("unknown command {cmd}")),
    }
}

/// The question after moving weighted points, shown in the Shape and Rig tabs.
pub fn question_ui(app: &mut App, ui: &mut egui::Ui) {
    let Some((_, moved)) = app.replace.question.as_ref() else { return };
    let th = app.themes.theme().clone();
    let n = moved.len();
    let mut pick = None;
    egui::Frame::group(ui.style()).show(ui, |ui| {
        ui.colored_label(th.accent, format!("You moved {n} points after the weights were made."));
        ui.label("Their weights were worked out for where they were.");
        ui.horizontal_wrapped(|ui| {
            if theme::button(ui, &th, "Redo weights for what moved", "Automatic weights again for the moved points (weights you painted by hand are kept)", false, true).clicked() {
                pick = Some(true);
            }
            if theme::button(ui, &th, "Keep weights", "Leave the weights as they are", false, true).clicked() {
                pick = Some(false);
            }
        });
    });
    if let Some(redo) = pick {
        app.replace.msg = answer(app, redo).unwrap_or_else(|e| e);
    }
}

/// The Replace in archive part of an imported model's panel.
pub fn panel(app: &mut App, ui: &mut egui::Ui, i: usize) {
    let th = app.themes.theme().clone();
    ui.label(egui::RichText::new("Replace in archive").strong());
    let mut act: Option<&str> = None;
    let has = app.imports[i].replace.clone();
    ui.horizontal_wrapped(|ui| {
        if theme::button(ui, &th, "Replace from which .arc?", "Pick the game archive (from your dump) that holds the model yours replaces; then pick the model", false, true).clicked() {
            act = Some("pick");
        }
        if theme::button(ui, &th, "Find in dump…", "Search your game dump for the archive", false, true).clicked() {
            act = Some("find");
        }
    });
    if let Some(r) = &has {
        ui.colored_label(th.text_dim, format!("Replaces {} in {}", r.member, r.arc.display()));
        ui.colored_label(th.text_dim, if crate::editor::locked(&app.imports[i]) {
            "Lock to vanilla materials is on (Meshes, materials & textures above): the game's own code draws this model and finds its materials by number, so name your Blender materials like the vanilla ones."
        } else {
            "Lock to vanilla materials is off: the game's own code draws this model and finds its materials by number, so turn it on in Meshes, materials & textures above unless you know they line up."
        });
        if let Some(p) = app.imports[i].vanilla.as_mut() {
            ui.label("Fine-tune (on top of the match)");
            let mut ch = false;
            for (lab, v, sp) in [("Move", &mut p.tune.offset, 1.0f64), ("Turn °", &mut p.tune.turn, 0.5)] {
                ui.horizontal(|ui| {
                    ui.label(lab);
                    for x in v.iter_mut() {
                        ch |= ui.add(egui::DragValue::new(x).speed(sp)).drag_stopped();
                    }
                });
            }
            ui.horizontal(|ui| {
                ui.label("Scale");
                for x in p.tune.scale.iter_mut() {
                    ch |= ui.add(egui::DragValue::new(x).speed(0.005).range(-100.0..=100.0)).drag_stopped();
                }
                if ui.small_button("Mirror").on_hover_text("Flip left and right").clicked() {
                    p.tune.scale[0] = -p.tune.scale[0];
                    ch = true;
                }
                if ui.small_button("Reset to match").clicked() {
                    p.tune = Tune::default();
                    ch = true;
                }
            });
            if ch {
                act = Some("tune");
            }
        }
        ui.horizontal_wrapped(|ui| {
            if theme::button(ui, &th, "Skeleton + automatic weights", "Give it the archive's own skeleton (so the game's animations fit) and work out the weights", r.weighted, true).clicked() {
                act = Some("weights");
            }
            if theme::button(ui, &th, "Animations from which .arc?", "Load the animations to test with (the same archive by default; Link's are kept in other archives). Only ones that fit the skeleton are added", false, true).clicked() {
                act = Some("anims");
            }
        });
        ui.label(egui::RichText::new("Custom animations").strong());
        ui.colored_label(th.text_dim, "Asked because the vanilla code loads its animations by file name or number: yours must take the name of the vanilla file each one replaces.");
        let mut custom = r.custom;
        ui.horizontal_wrapped(|ui| {
            ui.radio_value(&mut custom, false, "No custom animations").on_hover_text("The vanilla animations play as they are");
            ui.radio_value(&mut custom, true, "Choose animations").on_hover_text("Each replaces the vanilla file with the same name (in this archive or an animations archive)");
        });
        if custom != r.custom {
            if let Some(rr) = app.imports[i].replace.as_mut() {
                rr.custom = custom;
            }
        }
        if custom {
            let loaded = crate::newarc::loaded_anims(app);
            let picked = match app.imports[i].replace.as_mut() {
                Some(rr) => crate::newarc::anim_list(ui, &th, ("replace_anims", i), &loaded, &mut rr.custom_anims),
                None => None,
            };
            if let Some((ai, fi)) = picked {
                if let Some(f) = app.archives.get(ai).and_then(|(_, a)| a.files.get(fi)) {
                    let data = yaz0::decompress_if_needed(&f.data).unwrap_or_else(|_| f.data.clone());
                    let n = f.path.rsplit('/').next().unwrap_or(&f.path).to_string();
                    if let Some(rr) = app.imports[i].replace.as_mut() {
                        rr.custom_anims.push((n, data));
                    }
                }
            }
            ui.colored_label(th.text_dim, "Link's animations are in other archives: add the one they're in with Animations from which .arc? so names can be matched there.");
        }
        if theme::button(ui, &th, "Check", "Link's material flag, the vanilla material order and the custom animations (nothing is blocked)", false, true).clicked() {
            act = Some("check");
        }
        ui.horizontal_wrapped(|ui| {
            ui.label("Stress pose:");
            for k in ["bend", "twist", "spread", "rest"] {
                if ui.small_button(k).clicked() {
                    app.replace.msg = stress(app, k).unwrap_or_else(|e| e);
                }
            }
        });
        for w in &r.warnings {
            ui.colored_label(egui::Color32::from_rgb(230, 180, 70), format!("⚠ {w}"));
        }
        ui.horizontal_wrapped(|ui| {
            if theme::button(ui, &th, "Save archive copy…", "A copy of the archive with only this model swapped (your dump is never overwritten)", false, true).clicked() {
                act = Some("copy");
            }
            if theme::button(ui, &th, "Send to .dusk", "Add it to the mod as a single-file replacement inside the game's archive", false, true).clicked() {
                act = Some("dusk");
            }
        });
    }
    if !app.replace.msg.is_empty() {
        ui.colored_label(th.text_dim, &app.replace.msg);
    }
    let start_dir = dump_folder().and_then(|d| res_dir(&d));
    let r = match act {
        Some("pick") => {
            let mut dlg = rfd::FileDialog::new().add_filter("Game archive", &["arc", "szs"]);
            if let Some(d) = &start_dir {
                dlg = dlg.set_directory(d);
            }
            dlg.pick_file().map(|p| start(app, i, &p, None))
        }
        Some("find") => {
            app.replace.find_query = app.imports[i].name.trim_end_matches(".bmd").to_string();
            app.gui.find_open = true;
            None
        }
        Some("tune") => {
            crate::importer::rebuild_pub(app, i);
            None
        }
        Some("weights") => Some(weights(app, i)),
        Some("anims") => {
            let mut dlg = rfd::FileDialog::new().add_filter("Game archive", &["arc", "szs"]);
            if let Some(d) = &start_dir {
                dlg = dlg.set_directory(d);
            }
            dlg.pick_file().map(|p| anims_from(app, i, &p))
        }
        Some("copy") => {
            let n = has.as_ref().and_then(|r| r.arc.file_name().map(|n| n.to_string_lossy().into_owned())).unwrap_or_else(|| "archive.arc".into());
            rfd::FileDialog::new().set_file_name(n).add_filter("Archive", &["arc"]).save_file().map(|p| save_copy(app, i, &p))
        }
        Some("dusk") => Some(to_dusk(app, i)),
        Some("check") => {
            let w = checks(app, i);
            let n = w.len();
            if let Some(rr) = app.imports[i].replace.as_mut() {
                rr.warnings = w;
            }
            Some(Ok(if n == 0 { "No warnings.".to_string() } else { format!("{n} warnings (below)") }))
        }
        _ => None,
    };
    if let Some(r) = r {
        app.replace.msg = r.unwrap_or_else(|e| e);
    }
}

/// The Find in dump window.
pub fn find_window(app: &mut App, ctx: &egui::Context) {
    if !app.gui.find_open {
        return;
    }
    let mut open = true;
    let th = app.themes.theme().clone();
    let mut chosen: Option<Hit> = None;
    egui::Window::new("Find in dump").open(&mut open).default_width(520.0).show(ctx, |ui| {
        ui.horizontal(|ui| {
            ui.label("Game dump:");
            ui.label(dump_folder().map(|p| p.display().to_string()).unwrap_or_else(|| "not set".into()));
            if ui.button("Set…").on_hover_text("Your extracted game files (the folder with files/res, or res itself)").clicked() {
                if let Some(d) = rfd::FileDialog::new().pick_folder() {
                    app.replace.msg = match set_dump_folder(&d) {
                        Ok(r) => format!("Dump folder set (res = {})", r.display()),
                        Err(e) => e,
                    };
                }
            }
        });
        ui.horizontal(|ui| {
            ui.label("Name");
            ui.add(egui::TextEdit::singleline(&mut app.replace.find_query).desired_width(180.0).hint_text("archive or model name"));
            if ui.button("Search by name").clicked() {
                let st = app.replace.find.clone();
                app.replace.msg = start_find(st, app.replace.find_query.clone(), None, None).err().unwrap_or_default();
            }
            let last = app.imports.last().map(|x| (x.bytes.clone(), x.name.clone(), x.scene.joints.len()));
            if ui.add_enabled(last.is_some(), egui::Button::new("…by my model's shape")).on_hover_text("Models in the dump with the closest proportions and size to your last imported model (a name, if typed, counts too)").clicked() {
                if let Some((b, n, j)) = last {
                    let like = bmd::read(&b, &n).ok().and_then(|m| extents(&m));
                    let st = app.replace.find.clone();
                    app.replace.msg = start_find(st, app.replace.find_query.clone(), like, Some(j)).err().unwrap_or_default();
                }
            }
        });
        let s = app.replace.find.lock().map(|s| s.clone()).unwrap_or_default();
        if s.busy {
            ui.label(format!("Searching… {} of {} archives", s.done, s.total));
            ctx.request_repaint_after(std::time::Duration::from_millis(200));
        }
        egui::ScrollArea::vertical().max_height(360.0).show(ui, |ui| {
            for h in &s.hits {
                let label = format!("{}  :  {}   ({})", h.arc.file_name().map(|n| n.to_string_lossy()).unwrap_or_default(), h.member, h.why);
                if ui.selectable_label(false, label).on_hover_text(h.arc.display().to_string()).clicked() {
                    chosen = Some(h.clone());
                }
            }
        });
        if !app.imports.is_empty() {
            ui.colored_label(th.text_dim, "Click a result to replace that model with your last imported one.");
        }
        if !app.replace.msg.is_empty() {
            ui.label(&app.replace.msg);
        }
    });
    if let Some(h) = chosen {
        if !app.imports.is_empty() {
            let i = app.imports.len() - 1;
            app.replace.msg = start(app, i, &h.arc, Some(&h.member)).unwrap_or_else(|e| e);
        }
    }
    app.gui.find_open = open;
}
