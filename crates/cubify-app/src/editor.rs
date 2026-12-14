//! Meshes, materials & textures of an imported model: names and assignments as in Blender, textures from the PC,
//! and "Lock to vanilla materials", which works as SuperBMD does with a materials file in strict order: each mesh
//! keeps its own material, a Blender material named like a vanilla one gets that vanilla material exactly, and the
//! materials are put in the vanilla order. Every check here only warns.

use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;

use cubify_formats::fit;
use cubify_formats::import::{match_material, Image, Matched, Scene};
use cubify_formats::texedit::NewTexture;
use eframe::egui;

use crate::{theme, App};

const WARN: egui::Color32 = egui::Color32::from_rgb(230, 180, 70);

/// The vanilla materials a matched model is locked to.
#[derive(Clone, Default)]
pub struct Lock {
    /// The user's choice; None = the default for where the model is going (see `wanted`).
    pub user: Option<bool>,
    /// Which vanilla model the lists below were read from (archive, model).
    pub from: Option<(std::path::PathBuf, String)>,
    pub vanilla_names: Vec<String>,
    /// How many meshes each vanilla material draws in the vanilla model.
    pub vanilla_shapes: Vec<usize>,
    pub tex_names: Vec<String>,
    /// The textures each vanilla material uses (texture numbers).
    pub mat_tex: Vec<Vec<usize>>,
    pub tex_new: HashMap<usize, (String, NewTexture)>,
}

#[derive(Default)]
pub struct Edit {
    pub lock: Lock,
    /// The built model against the vanilla one (material order, Link's material numbers), from the last build.
    pub checks: Vec<String>,
    bufs: HashMap<(u8, usize), String>,
}

/// Why the lock is offered for this model, which decides its default.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Why {
    /// Replace in archive: the vanilla actor's code draws it. On by default.
    Replace,
    /// A new archive whose code is a vanilla actor's. On by default.
    VanillaCode,
    /// Matched to a vanilla model for placement only (custom actor, prop): "Borrow vanilla materials", off by default.
    Borrow,
}

/// The vanilla model the lock follows: (why, archive or file, model in it, its bytes).
pub fn source(imp: &crate::importer::Imported) -> Option<(Why, std::path::PathBuf, String, &[u8])> {
    let matched = imp.vanilla.as_ref().map(|p| (p.path.clone(), p.models[p.chosen].0.clone(), p.models[p.chosen].1.as_slice()));
    if imp.replace.is_some() {
        return matched.map(|(a, m, b)| (Why::Replace, a, m, b));
    }
    if imp.newarc.code == crate::newarc::Code::Vanilla {
        if let Some((a, m, b)) = &imp.newarc.vanilla {
            return Some((Why::VanillaCode, a.clone(), m.clone(), b.as_slice()));
        }
        return matched.map(|(a, m, b)| (Why::VanillaCode, a, m, b));
    }
    matched.map(|(a, m, b)| (Why::Borrow, a, m, b))
}

/// Is the lock on: the user's choice, else on where vanilla code draws the model.
pub fn wanted(imp: &crate::importer::Imported) -> bool {
    match source(imp) {
        Some((why, ..)) => imp.edit.lock.user.unwrap_or(why != Why::Borrow),
        None => false,
    }
}

/// Fill the lock's lists from the vanilla model (once per vanilla model).
pub fn prepare(imp: &mut crate::importer::Imported) {
    let Some((_, path, member, bytes)) = source(imp) else { return };
    let key = (path, member);
    if imp.edit.lock.from.as_ref() == Some(&key) {
        return;
    }
    let Ok(b) = cubify_formats::bmd::read(bytes, &key.1) else { return };
    let l = &mut imp.edit.lock;
    l.from = Some(key);
    l.vanilla_names = b.materials.iter().map(|m| m.name.clone()).collect();
    l.vanilla_shapes = fit::shapes_per_material(&b);
    l.tex_names = b.texture_names.clone();
    l.mat_tex = b.materials.iter().map(|m| m.tex_no.iter().flatten().map(|&t| t as usize).collect()).collect();
    l.tex_new.clear();
}

pub fn locked(imp: &crate::importer::Imported) -> bool {
    wanted(imp) && !imp.edit.lock.vanilla_names.is_empty()
}

/// The vanilla material each mesh's Blender material matches by name (None = it isn't a vanilla one).
pub fn matches(imp: &crate::importer::Imported) -> Vec<Option<(usize, Matched)>> {
    let s = &imp.scene;
    s.meshes.iter().map(|m| m.material.and_then(|i| s.materials.get(i)).and_then(|mm| match_material(&mm.name, &imp.edit.lock.vanilla_names))).collect()
}

/// For each material of the built model (its game number), the mesh of the import it draws.
pub fn output_meshes(imp: &crate::importer::Imported) -> Vec<usize> {
    let n = imp.scene.meshes.len();
    if !locked(imp) {
        return (0..n).collect();
    }
    let m = matches(imp);
    let mut order: Vec<usize> = (0..n).collect();
    order.sort_by_key(|&i| (m[i].map(|x| x.0).unwrap_or(usize::MAX), i));
    order
}

/// The built model's bytes when locked: SuperBMD's strict material order with the vanilla model as the materials file.
pub fn build_locked(scene: &Scene, place: cubify_formats::import::Place, skeleton: Option<&cubify_formats::import::vanilla::Vanilla>, l: &Lock, vanilla: &[u8]) -> Result<(Vec<u8>, Vec<String>), String> {
    let (s, map) = cubify_formats::import::superbmd_scene(scene, &l.vanilla_names);
    let (bytes, notes) = cubify_formats::import::to_bmd_on(&s, place, skeleton).map_err(|e| e.to_string())?;
    let tex: HashMap<usize, NewTexture> = l.tex_new.iter().map(|(k, (_, t))| (*k, t.clone())).collect();
    let out = fit::lock_materials(&bytes, vanilla, &map, &l.tex_names, &tex).map_err(|e| e.to_string())?;
    Ok((out, notes))
}

/// The lock's own warnings: what SuperBMD's strict order would stop on, and what doesn't match vanilla.
fn lock_warnings(imp: &crate::importer::Imported) -> Vec<String> {
    let l = &imp.edit.lock;
    let s = &imp.scene;
    let m = matches(imp);
    let out_order = output_meshes(imp);
    let game_no = |mesh: usize| out_order.iter().position(|&x| x == mesh).unwrap_or(mesh);
    let mut out = Vec::new();
    for (i, mm) in s.meshes.iter().enumerate() {
        let mat = mm.material.and_then(|x| s.materials.get(x)).map(|x| x.name.as_str()).unwrap_or("(none)");
        match m[i] {
            None => out.push(format!("Mesh \"{}\": its material \"{mat}\" isn't one of the vanilla model's, so it keeps its Blender material and goes after the vanilla ones (game #{}). SuperBMD's strict order would stop here.", mm.name, game_no(i))),
            Some((k, how)) if how != Matched::Exact => out.push(format!(
                "Mesh \"{}\": material \"{mat}\" was matched to vanilla #{k} \"{}\" {}.",
                mm.name,
                l.vanilla_names[k],
                match how {
                    Matched::Case => "ignoring capitals",
                    Matched::BlenderNumber => "ignoring Blender's duplicate number",
                    _ => "by dropping leading characters, as SuperBMD does",
                }
            )),
            _ => {}
        }
    }
    for (k, vn) in l.vanilla_names.iter().enumerate() {
        let users: Vec<&str> = (0..s.meshes.len()).filter(|&i| m[i].map(|x| x.0) == Some(k)).map(|i| s.meshes[i].name.as_str()).collect();
        let vs = l.vanilla_shapes.get(k).copied().unwrap_or(1).max(1);
        if users.is_empty() {
            out.push(format!("Vanilla material #{k} \"{vn}\" has no mesh: it's left out, so every material after it moves down a number. Code that uses #{k} or later gets the wrong material, or reads past the end and crashes."));
        } else if users.len() > vs {
            out.push(format!(
                "Vanilla material #{k} \"{vn}\" draws {vs} mesh in vanilla and {} of yours use it ({}). Each gets its own copy, so every material after it moves up {} number{}: this doesn't match vanilla. Give each mesh its own vanilla material.",
                users.len(),
                users.join(", "),
                users.len() - vs,
                if users.len() - vs == 1 { "" } else { "s" }
            ));
        }
    }
    let n = s.meshes.len();
    if n != l.vanilla_names.len() {
        out.push(format!("{n} materials (one per mesh) and the vanilla model has {}: SuperBMD's strict order needs the same count.", l.vanilla_names.len()));
    }
    out
}

/// Warnings about names and assignments against Blender (cheap: from the scene alone).
pub fn warnings(imp: &crate::importer::Imported) -> Vec<String> {
    let s = &imp.scene;
    let mut out = Vec::new();
    let mut objects: Vec<(&str, Vec<&str>)> = Vec::new();
    for m in &s.meshes {
        match objects.iter_mut().find(|(o, _)| *o == m.object) {
            Some((_, v)) => v.push(&m.name),
            None => objects.push((&m.object, vec![&m.name])),
        }
    }
    for (o, parts) in &objects {
        if parts.len() > 1 {
            out.push(format!("Blender object \"{o}\" has {} materials, so it came in as {} meshes (the game draws one material per mesh): {}", parts.len(), parts.len(), parts.join(", ")));
        }
    }
    for m in &s.meshes {
        if fit::blender_dup(&m.object) {
            out.push(format!("Mesh \"{}\": the name ends in Blender's duplicate number. Rename it in Blender or here so it can't be mixed up with \"{}\".", m.name, fit::without_dup(&m.object)));
        }
        if m.material.is_none_or(|i| i >= s.materials.len()) {
            out.push(format!("Mesh \"{}\" has no material in the file: it gets Cubify's plain material (cubify_plain).", m.name));
        }
    }
    for m in &s.materials {
        if fit::blender_dup(&m.name) {
            out.push(format!("Material \"{}\": the name ends in Blender's duplicate number. Code or animations looking for \"{}\" won't find it.", m.name, fit::without_dup(&m.name)));
        }
        let g = fit::game_name(&m.name);
        if g != m.name {
            out.push(format!("Material \"{}\" is stored as \"{g}\" (the game keeps plain ASCII names).", m.name));
        }
    }
    for (i, m) in s.materials.iter().enumerate() {
        let users: Vec<usize> = s.meshes.iter().enumerate().filter(|(_, x)| x.material == Some(i)).map(|(k, _)| k).collect();
        if users.len() > 1 && !locked(imp) {
            let nums: Vec<String> = users.iter().map(|k| format!("#{k}")).collect();
            out.push(format!("Material \"{}\" is on {} meshes, so the game has {} materials with that name ({}): a lookup by name finds only {}.", m.name, users.len(), users.len(), nums.join(", "), nums[0]));
        }
    }
    for im in &s.images {
        let g = fit::game_name(&im.name);
        if g != im.name {
            out.push(format!("Texture \"{}\" is stored as \"{g}\" (the game keeps plain ASCII names).", im.name));
        }
        if fit::blender_dup(&im.name) {
            out.push(format!("Texture \"{}\": the name ends in Blender's duplicate number.", im.name));
        }
    }
    if locked(imp) {
        out.extend(lock_warnings(imp));
    }
    out
}

/// A picture from the PC as a texture (PNG or JPEG).
pub fn picture_from_pc() -> Option<Result<Image, String>> {
    let p = rfd::FileDialog::new().add_filter("Picture", &["png", "jpg", "jpeg"]).pick_file()?;
    Some(picture(&p))
}

pub fn picture(p: &Path) -> Result<Image, String> {
    let b = std::fs::read(p).map_err(|e| format!("{}: {e}", p.display()))?;
    let (w, h, rgba) = crate::importer::decode(&b).ok_or_else(|| format!("{}: not a PNG or JPEG Cubify can read", p.display()))?;
    let name = p.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "texture".into());
    Ok(Image { name, width: w, height: h, rgba })
}

fn pow2_tex(img: &Image) -> NewTexture {
    let fit = |n: u32| {
        let mut p = 8;
        while p < 1024 && p * 2 <= n {
            p *= 2;
        }
        p
    };
    let (w, h) = (fit(img.width), fit(img.height));
    let mut rgba = vec![0u8; (w * h * 4) as usize];
    for y in 0..h {
        for x in 0..w {
            let sx = (x * img.width / w).min(img.width - 1);
            let sy = (y * img.height / h).min(img.height - 1);
            let s = ((sy * img.width + sx) * 4) as usize;
            let d = ((y * w + x) * 4) as usize;
            rgba[d..d + 4].copy_from_slice(&img.rgba[s..s + 4]);
        }
    }
    NewTexture { width: w, height: h, rgba, format: None }
}

/// A name box that changes the name when you press Enter or click away.
fn name_box(ui: &mut egui::Ui, bufs: &mut HashMap<(u8, usize), String>, key: (u8, usize), now: &str, enabled: bool) -> Option<String> {
    let buf = bufs.entry(key).or_insert_with(|| now.to_string());
    let r = ui.add_enabled(enabled, egui::TextEdit::singleline(buf).desired_width(150.0));
    if r.lost_focus() {
        let v = buf.trim().to_string();
        bufs.remove(&key);
        if !v.is_empty() && v != now {
            return Some(v);
        }
    } else if !r.has_focus() && buf != now {
        *buf = now.to_string();
    }
    None
}

enum Change {
    MeshName(usize, String),
    MeshMat(usize, Option<usize>),
    MatName(usize, String),
    MatTex(usize, Option<usize>),
    MatTexPc(usize),
    TexName(usize, String),
    TexPc(usize),
    LockOn(bool),
    MeshVanilla(usize, usize),
    LockTexName(usize, String),
    LockTexPc(usize),
}

/// The "Meshes, materials & textures" part of an imported model's panel.
pub fn panel(app: &mut App, ui: &mut egui::Ui, i: usize, edited: bool) {
    let th = app.themes.theme().clone();
    prepare(&mut app.imports[i]);
    let mut ch: Vec<Change> = Vec::new();
    let imp = &mut app.imports[i];
    let open_id = ui.id().with(("editor_open", i));
    egui::CollapsingHeader::new("Meshes, materials & textures").id_salt(open_id).default_open(false).show(ui, |ui| {
        if edited {
            ui.colored_label(th.text_dim, "Edited in the Shape or other tabs: names and assignments are set now (changing them rebuilds the model from the file, which would throw those edits away).");
        }
        ui.colored_label(th.text_dim, "Names and assignments come from Blender. Rename here or in Blender; the game numbers are what code uses.");
        let src = source(imp).map(|(w, _, m, _)| (w, m));
        let lockable = src.is_some();
        let link = src.as_ref().and_then(|(_, m)| fit::link_model(m));
        if let Some((why, member)) = &src {
            let short = member.rsplit('/').next().unwrap_or(member).to_string();
            let mut on = wanted(imp);
            let (label, about) = match why {
                Why::Replace => ("Lock to vanilla materials", format!("On by default: {short}'s own actor code will draw this model and finds its materials by number.")),
                Why::VanillaCode => ("Lock to vanilla materials", format!("On by default: you picked a vanilla actor's code, which finds {short}'s materials by number.")),
                Why::Borrow => ("Borrow vanilla materials (optional)", format!("Off by default: your own code draws this model, so its materials don't have to match {short}. Turn it on only to use {short}'s exact materials and textures.")),
            };
            if ui.add_enabled(!edited, egui::Checkbox::new(&mut on, label)).on_hover_text("Works like SuperBMD with a materials file in strict order, the vanilla model being the file: each mesh keeps its own material, a material named like a vanilla one (as in Blender) gets that vanilla material exactly, and the materials go in the vanilla order. Anything that doesn't line up is flagged below.").changed() {
                ch.push(Change::LockOn(on));
            }
            ui.colored_label(th.text_dim, about);
        }
        if let Some(l) = link {
            egui::Frame::group(ui.style()).show(ui, |ui| {
                ui.colored_label(th.accent, format!("Link material flag: {} {} ({}, {})", l.outfit, l.part, l.file, l.archive));
                ui.label(format!("Link's code uses materials 0 to {} of this model by number{}. Turn on Lock to vanilla materials and name your Blender materials like the vanilla ones.", l.needs - 1, if l.all_shown_hidden { ", and shows or hides every one of their meshes" } else { "" }));
                if imp.edit.checks.is_empty() {
                    ui.colored_label(th.text_dim, "The built model lines up with the vanilla one.");
                }
                for c in &imp.edit.checks {
                    ui.colored_label(WARN, format!("⚠ {c}"));
                }
            });
        } else if lockable && !imp.edit.checks.is_empty() {
            ui.label(egui::RichText::new("Compared with the vanilla model").strong());
            for c in &imp.edit.checks {
                ui.colored_label(WARN, format!("⚠ {c}"));
            }
        }
        let lock = locked(imp);
        let slot_label = |l: &Lock, k: usize| -> String {
            let why = link.and_then(|x| x.uses.iter().find(|u| u.0 as usize == k)).map(|u| format!(" ({})", u.1)).unwrap_or_default();
            format!("#{k} {}{why}", l.vanilla_names.get(k).cloned().unwrap_or_default())
        };
        let found = if lock { matches(imp) } else { Vec::new() };
        let order = output_meshes(imp);
        let game_no = |mesh: usize| order.iter().position(|&x| x == mesh).unwrap_or(mesh);

        ui.label(egui::RichText::new("Meshes").strong());
        let mut objects: Vec<String> = Vec::new();
        for m in &imp.scene.meshes {
            if !objects.contains(&m.object) {
                objects.push(m.object.clone());
            }
        }
        egui::Grid::new(("editor_meshes", i)).num_columns(3).striped(true).show(ui, |ui| {
            for o in &objects {
                let parts: Vec<usize> = (0..imp.scene.meshes.len()).filter(|&k| imp.scene.meshes[k].object == *o).collect();
                if parts.len() > 1 {
                    ui.colored_label(th.text_dim, format!("Blender object {o}"));
                    ui.colored_label(th.text_dim, format!("{} materials → {} meshes", parts.len(), parts.len()));
                    ui.end_row();
                }
                for k in parts {
                    let m = &imp.scene.meshes[k];
                    if let Some(n) = name_box(ui, &mut imp.edit.bufs, (0, k), &m.name, !edited) {
                        ch.push(Change::MeshName(k, n));
                    }
                    if lock {
                        let cur = found.get(k).copied().flatten().map(|x| x.0);
                        let mat = m.material.and_then(|x| imp.scene.materials.get(x)).map(|x| x.name.clone()).unwrap_or_else(|| "(none)".into());
                        let mut pick = cur;
                        ui.add_enabled_ui(!edited, |ui| {
                            egui::ComboBox::from_id_salt(("vmat", i, k)).width(220.0).selected_text(cur.map(|s| slot_label(&imp.edit.lock, s)).unwrap_or_else(|| format!("{mat} (not vanilla)"))).show_ui(ui, |ui| {
                                for s in 0..imp.edit.lock.vanilla_names.len() {
                                    ui.selectable_value(&mut pick, Some(s), slot_label(&imp.edit.lock, s));
                                }
                            });
                        })
                        .response
                        .on_hover_text(format!("Its Blender material is \"{mat}\". Picking a vanilla material gives the mesh a material with that name, as naming it so in Blender would"));
                        if let Some(p) = pick.filter(|p| Some(*p) != cur) {
                            ch.push(Change::MeshVanilla(k, p));
                        }
                        ui.colored_label(th.text_dim, format!("game #{}", game_no(k)));
                    } else {
                        let cur = m.material.filter(|&x| x < imp.scene.materials.len());
                        let mut pick = cur;
                        ui.add_enabled_ui(!edited, |ui| {
                            egui::ComboBox::from_id_salt(("mat", i, k)).width(200.0).selected_text(cur.map(|x| imp.scene.materials[x].name.clone()).unwrap_or_else(|| "(plain)".into())).show_ui(ui, |ui| {
                                ui.selectable_value(&mut pick, None, "(plain)");
                                for (x, mm) in imp.scene.materials.iter().enumerate() {
                                    ui.selectable_value(&mut pick, Some(x), &mm.name);
                                }
                            });
                        });
                        if pick != cur {
                            ch.push(Change::MeshMat(k, pick));
                        }
                        ui.colored_label(th.text_dim, format!("game #{k}")).on_hover_text("Cubify writes one material per mesh, so the game's material number is the mesh's place in this list");
                    }
                    ui.end_row();
                }
            }
        });

        ui.label(egui::RichText::new("Materials").strong());
        if lock {
            let l = &imp.edit.lock;
            ui.colored_label(th.text_dim, "The vanilla model's materials, in its order. Each is used by the meshes whose Blender material has its name.");
            egui::Grid::new(("editor_lockmats", i)).num_columns(4).striped(true).show(ui, |ui| {
                for k in 0..l.vanilla_names.len() {
                    ui.label(format!("#{k}"));
                    ui.label(&l.vanilla_names[k]);
                    let users: Vec<&str> = (0..imp.scene.meshes.len()).filter(|&x| found.get(x).copied().flatten().map(|y| y.0) == Some(k)).map(|x| imp.scene.meshes[x].name.as_str()).collect();
                    let vs = l.vanilla_shapes.get(k).copied().unwrap_or(1).max(1);
                    if users.is_empty() {
                        ui.colored_label(WARN, "⚠ no mesh");
                    } else if users.len() > vs {
                        ui.colored_label(WARN, format!("⚠ {} meshes (vanilla {vs}): {}", users.len(), users.join(", ")));
                    } else {
                        ui.label(users.join(", "));
                    }
                    let tex: Vec<String> = l.mat_tex.get(k).map(|v| v.iter().map(|&t| l.tex_names.get(t).cloned().unwrap_or_default()).collect()).unwrap_or_default();
                    let why = link.and_then(|x| x.uses.iter().find(|u| u.0 as usize == k)).map(|u| format!("{}; ", u.1)).unwrap_or_default();
                    ui.colored_label(th.text_dim, format!("{why}textures: {}", if tex.is_empty() { "none".into() } else { tex.join(", ") }));
                    ui.end_row();
                }
            });
        } else {
            egui::Grid::new(("editor_mats", i)).num_columns(3).striped(true).show(ui, |ui| {
                for (k, m) in imp.scene.materials.iter().enumerate() {
                    if let Some(n) = name_box(ui, &mut imp.edit.bufs, (1, k), &m.name, !edited) {
                        ch.push(Change::MatName(k, n));
                    }
                    let mut pick = m.image.filter(|&x| x < imp.scene.images.len());
                    let cur = pick;
                    ui.add_enabled_ui(!edited, |ui| {
                        egui::ComboBox::from_id_salt(("tex", i, k)).width(150.0).selected_text(cur.map(|x| imp.scene.images[x].name.clone()).unwrap_or_else(|| "(no texture)".into())).show_ui(ui, |ui| {
                            ui.selectable_value(&mut pick, None, "(no texture)");
                            for (x, im) in imp.scene.images.iter().enumerate() {
                                ui.selectable_value(&mut pick, Some(x), &im.name);
                            }
                        });
                    });
                    if pick != cur {
                        ch.push(Change::MatTex(k, pick));
                    }
                    if ui.add_enabled(!edited, egui::Button::new("From PC…")).on_hover_text("Give this material a picture from your PC (PNG or JPEG)").clicked() {
                        ch.push(Change::MatTexPc(k));
                    }
                    ui.end_row();
                }
            });
        }

        ui.label(egui::RichText::new("Textures").strong());
        if lock {
            let l = &imp.edit.lock;
            egui::Grid::new(("editor_locktex", i)).num_columns(3).striped(true).show(ui, |ui| {
                for k in 0..l.tex_names.len() {
                    if let Some(n) = name_box(ui, &mut imp.edit.bufs, (4, k), &l.tex_names[k], !edited) {
                        ch.push(Change::LockTexName(k, n));
                    }
                    ui.colored_label(th.text_dim, l.tex_new.get(&k).map(|(f, t)| format!("{f} ({}×{})", t.width, t.height)).unwrap_or_else(|| "vanilla picture".into()));
                    if ui.add_enabled(!edited, egui::Button::new("Replace from PC…")).on_hover_text("Swap this texture's picture for one from your PC (PNG or JPEG). Every material using it changes").clicked() {
                        ch.push(Change::LockTexPc(k));
                    }
                    ui.end_row();
                }
            });
        } else {
            egui::Grid::new(("editor_tex", i)).num_columns(3).striped(true).show(ui, |ui| {
                for (k, im) in imp.scene.images.iter().enumerate() {
                    if let Some(n) = name_box(ui, &mut imp.edit.bufs, (2, k), &im.name, !edited) {
                        ch.push(Change::TexName(k, n));
                    }
                    ui.colored_label(th.text_dim, format!("{}×{}", im.width, im.height));
                    if ui.add_enabled(!edited, egui::Button::new("Replace from PC…")).clicked() {
                        ch.push(Change::TexPc(k));
                    }
                    ui.end_row();
                }
            });
            if imp.scene.images.is_empty() {
                ui.colored_label(th.text_dim, "No textures yet: give a material one with From PC….");
            }
        }
        for w in warnings(imp) {
            ui.colored_label(WARN, format!("⚠ {w}"));
        }
        if theme::button(ui, &th, "Checks & flags help", "What each warning means and how to fix it", false, true).clicked() {
            app.help.open = true;
            app.help.page = crate::help::Page::Checks;
        }
    });
    if ch.is_empty() {
        return;
    }
    let mut errs: Vec<String> = Vec::new();
    let imp = &mut app.imports[i];
    for c in ch {
        match c {
            Change::LockOn(on) => imp.edit.lock.user = Some(on),
            Change::LockTexName(k, n) => imp.edit.lock.tex_names[k] = n,
            Change::LockTexPc(k) => match picture_from_pc() {
                Some(Ok(img)) => {
                    imp.edit.lock.tex_new.insert(k, (img.name.clone(), pow2_tex(&img)));
                }
                Some(Err(e)) => errs.push(e),
                None => {}
            },
            c => {
                let s = Arc::make_mut(&mut imp.scene);
                match c {
                    Change::MeshName(k, n) => s.meshes[k].name = n,
                    Change::MeshVanilla(k, v) => {
                        let want = imp.edit.lock.vanilla_names[v].clone();
                        let at = match s.materials.iter().position(|x| x.name == want) {
                            Some(x) => x,
                            None => {
                                s.materials.push(cubify_formats::import::Material { name: want, ..Default::default() });
                                s.materials.len() - 1
                            }
                        };
                        s.meshes[k].material = Some(at);
                    }
                    Change::MeshMat(k, m) => s.meshes[k].material = m,
                    Change::MatName(k, n) => s.materials[k].name = n,
                    Change::MatTex(k, t) => s.materials[k].image = t,
                    Change::TexName(k, n) => s.images[k].name = n,
                    Change::MatTexPc(k) => match picture_from_pc() {
                        Some(Ok(img)) => {
                            s.images.push(img);
                            s.materials[k].image = Some(s.images.len() - 1);
                        }
                        Some(Err(e)) => errs.push(e),
                        None => {}
                    },
                    Change::TexPc(k) => match picture_from_pc() {
                        Some(Ok(img)) => {
                            let name = s.images[k].name.clone();
                            s.images[k] = Image { name, ..img };
                        }
                        Some(Err(e)) => errs.push(e),
                        None => {}
                    },
                    _ => {}
                }
            }
        }
    }
    for e in errs {
        app.say(e);
    }
    crate::importer::rebuild_pub(app, i);
}
