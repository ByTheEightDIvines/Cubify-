use cubify_formats::{bmd, bmdedit, yaz0};
use cubify_mesh::mesh::Mesh;
use cubify_mesh::rig::{self, Skeleton};
use eframe::egui;

use crate::{shape, theme, App};

pub struct LinkRigState {
    pub whole: bool,
    pub side_fix: bool,
    pub reference: Option<std::path::PathBuf>,
    pub msg: String,
}

impl Default for LinkRigState {
    fn default() -> Self {
        Self { whole: false, side_fix: true, reference: None, msg: String::new() }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Part {
    Body,
    Face,
    Head,
}

pub fn part_of(name: &str) -> Option<Part> {
    let low = name.to_ascii_lowercase();
    let file = low.rsplit(['/', '\\', ':']).next().unwrap_or(&low);
    let stem = file.trim_end_matches(".bmd").trim_end_matches(".bdl");
    match stem {
        // every outfit: Kmdl al, Zmdl zl, Mmdl ml, Bmdl bl (d_a_alink_wolf.inc picks the outfit's own models)
        "al" | "zl" | "ml" | "bl" => Some(Part::Body),
        "al_face" => Some(Part::Face),
        "al_head" | "zl_head" | "ml_head" | "bl_head" => Some(Part::Head),
        _ => None,
    }
}

fn body(app: &App) -> Option<(String, usize)> {
    let v = app.view.as_ref()?;
    let m = v.models.iter().find(|m| part_of(&m.name) == Some(Part::Body))?;
    let j = m.bmd.joints.iter().position(|j| j.name == "head")?;
    Some((m.name.clone(), j))
}

pub fn apply(app: &mut App) {
    let host = if app.linkrig.whole { body(app) } else { None };
    let editing = app.shape.session.as_ref().map(|s| s.model.clone());
    let Some(v) = app.view.as_mut() else { return };
    for m in &mut v.models {
        let p = part_of(&m.name);
        m.attach = match (&host, p) {
            (Some(h), Some(Part::Face | Part::Head)) if editing.as_deref() != Some(m.name.as_str()) => Some(h.clone()),
            _ => None,
        };
    }
}

fn reference_bytes(app: &App, part: Part, model: &str) -> Result<Vec<u8>, String> {
    let _ = part;
    // the vanilla file with the model's own name (al.bmd, zl.bmd, ml_head.bmd…)
    let low = model.to_ascii_lowercase();
    let own = low.rsplit(['/', '\\', ':']).next().unwrap_or(&low).replace(".bdl", ".bmd");
    let want = own.as_str();
    if let Some(p) = &app.linkrig.reference {
        let raw = std::fs::read(p).map_err(|e| format!("{}: {e}", p.display()))?;
        if cubify_formats::rarc::is_rarc(&yaz0::decompress_if_needed(&raw).map_err(|e| e.to_string())?) {
            let arc = cubify_formats::rarc::read(&raw).map_err(|e| e.to_string())?;
            let f = arc.files.iter().find(|f| f.path.to_ascii_lowercase().ends_with(&format!("/{want}")) || f.path.eq_ignore_ascii_case(want)).ok_or_else(|| format!("{} has no {want}", p.display()))?;
            return Ok(f.data.clone());
        }
        return yaz0::decompress_if_needed(&raw).map_err(|e| e.to_string());
    }
    let (arc, path) = model.split_once(':').ok_or("the model isn't from an archive: choose a vanilla Link file")?;
    let (_, a) = app.archives.iter().find(|(n, _)| n == arc).ok_or("its archive isn't open")?;
    let f = a.files.iter().find(|f| f.path == path).ok_or("not found in its archive")?;
    Ok(f.data.clone())
}

pub fn auto_rig(app: &mut App) -> Result<String, String> {
    let s = app.shape.session.as_ref().ok_or("click one of Link's models first")?;
    let part = part_of(&s.model).ok_or("this isn't one of Link's models (al / zl / ml / bl .bmd, al_face.bmd, or a _head.bmd)")?;
    let model = s.model.clone();
    let rb = reference_bytes(app, part, &model)?;
    let rbmd = bmd::read(&rb, "reference").map_err(|e| e.to_string())?;
    let redit = bmdedit::EditModel::from_bmd(&rbmd).map_err(|e| e.to_string())?;
    let reference = Mesh::from_edit(&redit);
    let s = app.shape.session.as_mut().expect("session");
    let ours: Vec<String> = s.bmd.joints.iter().map(|j| j.name.clone()).collect();
    let theirs: Vec<String> = rbmd.joints.iter().map(|j| j.name.clone()).collect();
    let remap = |j: u16| -> Option<u16> { theirs.get(j as usize).and_then(|n| ours.iter().position(|o| o == n)).map(|i| i as u16) };
    let picked = s.mesh.selected();
    let only = if picked.is_empty() { None } else { Some(picked.as_slice()) };
    shape::record(s, "Auto-rig to Link");
    let mut w = rig::transfer_weights(&s.mesh, &reference, &remap, only);
    let sk = Skeleton::from_bmd(&s.bmd);
    let mut fixed = 0;
    if app.linkrig.side_fix {
        for (i, wt) in w.iter_mut().enumerate() {
            let Some(v) = wt.as_mut() else { continue };
            let x = s.mesh.points[i][0];
            if x.abs() < 1.0 {
                continue;
            }
            for e in v.iter_mut() {
                let name = &sk.joints[e.0 as usize].name;
                let wrong = if x > 0.0 { name.ends_with('R') || name.contains("R1") || name.contains("R2") } else { name.ends_with('L') || name.contains("L1") || name.contains("L2") };
                if wrong {
                    if let Some(m) = rig::mirror_joint(&sk, e.0 as usize).or_else(|| mirror_numbered(&sk, e.0 as usize)) {
                        e.0 = m as u16;
                        fixed += 1;
                    }
                }
            }
            *v = rig::tidy(v);
        }
    }
    let n = rig::set_point_weights(&mut s.mesh, &w);
    s.changed();
    let done = w.iter().filter(|x| x.is_some()).count();
    Ok(format!("Copied vanilla Link's weights onto {done} points ({n} corners){}", if fixed > 0 { format!(", {fixed} moved to their own side") } else { String::new() }))
}

fn mirror_numbered(sk: &Skeleton, j: usize) -> Option<usize> {
    let n = &sk.joints[j].name;
    let swapped: String = {
        let b = n.as_bytes();
        let pos = b.iter().rposition(|&c| c == b'L' || c == b'R')?;
        let mut s = n.clone();
        s.replace_range(pos..pos + 1, if b[pos] == b'L' { "R" } else { "L" });
        s
    };
    sk.joints.iter().position(|o| o.name == swapped)
}

pub fn make_rigid(app: &mut App) -> Result<String, String> {
    let s = app.shape.session.as_mut().ok_or("click a model first")?;
    let picked = s.mesh.selected();
    if picked.is_empty() {
        return Err("pick the piece's points in the Shape tab first".into());
    }
    shape::record(s, "Solid piece");
    let cur = rig::point_weights(&s.mesh);
    let mut acc: Vec<(u16, f32)> = Vec::new();
    for &p in &picked {
        acc.extend(cur[p as usize].iter().copied());
    }
    let avg = rig::tidy(&acc);
    let mut w = vec![None; cur.len()];
    for &p in &picked {
        w[p as usize] = Some(avg.clone());
    }
    rig::set_point_weights(&mut s.mesh, &w);
    s.changed();
    let names: Vec<String> = avg.iter().map(|(j, v)| format!("{} {:.2}", s.bmd.joints.get(*j as usize).map(|j| j.name.as_str()).unwrap_or("?"), v)).collect();
    Ok(format!("{} points now move together: {}", picked.len(), names.join(", ")))
}

pub fn panel_entry(app: &mut App, ui: &mut egui::Ui) {
    let has_link = app.view.as_ref().is_some_and(|v| v.models.iter().any(|m| part_of(&m.name).is_some()));
    if !has_link {
        return;
    }
    let th = app.themes.theme().clone();
    let flag = app.shape.session.as_ref().and_then(|s| cubify_formats::fit::link_model(&s.model).map(|l| (l, cubify_formats::fit::link_problems(&s.model, &s.bmd), s.bmd.materials.iter().map(|m| m.name.clone()).collect::<Vec<_>>())));
    theme::section(ui, &th, "Link auto-rigger", "For Twilight Princess Link: every outfit's body (al / zl / ml / bl .bmd), face al_face.bmd, hat + hair (_head.bmd)", true, |ui| {
        if let Some((l, problems, names)) = &flag {
            egui::Frame::group(ui.style()).show(ui, |ui| {
                ui.colored_label(th.accent, format!("Link material flag: {} {} ({}, {})", l.outfit, l.part, l.file, l.archive));
                ui.label(format!("Link's code uses materials 0 to {} of this model by number. This model has {}.", l.needs - 1, names.len()));
                egui::CollapsingHeader::new("Material slots Link's code uses").id_salt("link_slots").show(ui, |ui| {
                    egui::Grid::new("link_slots_grid").num_columns(3).striped(true).show(ui, |ui| {
                        for k in 0..l.needs {
                            ui.label(format!("#{k}"));
                            ui.label(names.get(k).cloned().unwrap_or_else(|| "— missing —".into()));
                            let why = l.uses.iter().find(|u| u.0 as usize == k).map(|u| u.1).unwrap_or(if l.all_shown_hidden { "shown / hidden (hookshot aim, hand poses)" } else { "" });
                            ui.colored_label(th.text_dim, why);
                            ui.end_row();
                        }
                    });
                });
                for p in problems {
                    ui.colored_label(egui::Color32::from_rgb(230, 180, 70), format!("⚠ {p}"));
                }
                if problems.is_empty() {
                    ui.colored_label(th.text_dim, "Every slot Link's code uses is here and has a mesh.");
                }
            });
        }
        if ui.checkbox(&mut app.linkrig.whole, "Show Link whole").on_hover_text("Put the face and the hat on the body's head, as the game does (they follow its animations)").changed() {
            apply(app);
        }
        ui.checkbox(&mut app.linkrig.side_fix, "Keep each side on its own bones").on_hover_text("A point on Link's left uses left bones, on his right right bones");
        let editing = app.shape.session.as_ref().and_then(|s| part_of(&s.model));
        match editing {
            Some(p) => {
                ui.colored_label(th.text_dim, format!("Editing Link's {}", match p {
                    Part::Body => "body",
                    Part::Face => "face",
                    Part::Head => "hat and hair",
                }));
                if theme::button(ui, &th, "Auto-rig to Link", "Copy the weights of vanilla Link onto this model: every point takes the weights of the nearest point of the real Link (only the picked points if some are picked)", false, true).clicked() {
                    app.linkrig.msg = auto_rig(app).unwrap_or_else(|e| e);
                }
                if theme::button(ui, &th, "Picked = one solid piece", "The picked points move together (their average weights): for armour plates and buckles that must not bend", false, true).clicked() {
                    app.linkrig.msg = make_rigid(app).unwrap_or_else(|e| e);
                }
            }
            None => {
                ui.colored_label(th.text_dim, "Click Link's body, face or hat to rig it.");
            }
        }
        let r = app.linkrig.reference.as_ref().map(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()).unwrap_or_else(|| "the model's own archive".into());
        ui.horizontal_wrapped(|ui| {
            ui.colored_label(th.text_dim, format!("Vanilla Link: {r}"));
            if theme::button(ui, &th, "Choose…", "A vanilla Link file to copy weights from: the outfit's archive (Kmdl, Zmdl, Mmdl or Bmdl .arc) or the model itself (al.bmd, zl.bmd…). Use this when your archive's Link is already modded: Cubify can't tell modded from vanilla", false, true).clicked() {
                if let Some(p) = rfd::FileDialog::new().add_filter("Link", &["arc", "bmd", "bdl"]).pick_file() {
                // Kmdl / Zmdl / Mmdl / Bmdl .arc, or the model itself
                    app.linkrig.reference = Some(p);
                }
            }
        });
        if !app.linkrig.msg.is_empty() {
            ui.colored_label(th.text_dim, &app.linkrig.msg);
        }
    });
}
