//! Meshes, materials & textures of an imported model: names and assignments as in Blender, textures from the PC,
//! and "Lock to vanilla materials" (SuperBMD style: the vanilla model's own materials, in its order, with each mesh
//! given one of them). Every check here only warns.

use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;

use cubify_formats::fit;
use cubify_formats::import::{Image, Scene};
use cubify_formats::texedit::NewTexture;
use eframe::egui;

use crate::{theme, App};

const WARN: egui::Color32 = egui::Color32::from_rgb(230, 180, 70);

/// The vanilla materials a matched model is locked to.
#[derive(Clone, Default)]
pub struct Lock {
    pub on: bool,
    /// Which vanilla model the lists below were read from (archive, model).
    pub from: Option<(std::path::PathBuf, String)>,
    /// The vanilla material each mesh of the import is drawn with (None = left out).
    pub slots: Vec<Option<usize>>,
    pub names: Vec<String>,
    pub vanilla_names: Vec<String>,
    pub tex_names: Vec<String>,
    /// The textures each vanilla material uses (texture numbers).
    pub mat_tex: Vec<Vec<usize>>,
    pub tex_new: HashMap<usize, (String, NewTexture)>,
}

#[derive(Default)]
pub struct Edit {
    pub lock: Lock,
    bufs: HashMap<(u8, usize), String>,
}

/// Fill the lock's lists from the vanilla model (once per vanilla model), giving each mesh the vanilla material with
/// its material's name (Blender's .001 ignored, any case).
pub fn prepare(imp: &mut crate::importer::Imported) {
    let Some(p) = &imp.vanilla else { return };
    let key = (p.path.clone(), p.models[p.chosen].0.clone());
    if imp.edit.lock.from.as_ref() == Some(&key) {
        return;
    }
    let bytes = &p.models[p.chosen].1;
    let Ok(b) = cubify_formats::bmd::read(bytes, &key.1) else { return };
    let l = &mut imp.edit.lock;
    l.from = Some(key);
    l.vanilla_names = b.materials.iter().map(|m| m.name.clone()).collect();
    l.names = l.vanilla_names.clone();
    l.tex_names = b.texture_names.clone();
    l.mat_tex = b.materials.iter().map(|m| m.tex_no.iter().flatten().map(|&t| t as usize).collect()).collect();
    l.tex_new.clear();
    let low = |s: &str| fit::without_dup(s).to_ascii_lowercase();
    l.slots = imp
        .scene
        .meshes
        .iter()
        .map(|m| {
            let mat = m.material.and_then(|i| imp.scene.materials.get(i)).map(|x| x.name.as_str()).unwrap_or("");
            l.names.iter().position(|n| n == mat).or_else(|| l.names.iter().position(|n| low(n) == low(mat)))
        })
        .collect();
}

/// The built model's bytes when locked: one shape per vanilla material, the vanilla MAT3 / TEX1.
pub fn build_locked(scene: &Scene, place: cubify_formats::import::Place, skeleton: Option<&cubify_formats::import::vanilla::Vanilla>, l: &Lock, vanilla: &[u8]) -> Result<(Vec<u8>, Vec<String>), String> {
    let (s, empty) = cubify_formats::import::locked_scene(scene, &l.slots, &l.names);
    let (bytes, mut notes) = cubify_formats::import::to_bmd_on(&s, place, skeleton).map_err(|e| e.to_string())?;
    let tex: HashMap<usize, NewTexture> = l.tex_new.iter().map(|(k, (_, t))| (*k, t.clone())).collect();
    let out = fit::lock_materials(&bytes, vanilla, &l.names, &l.tex_names, &tex).map_err(|e| e.to_string())?;
    if !empty.is_empty() {
        let list: Vec<String> = empty.iter().map(|&k| format!("#{k} {}", l.names[k])).collect();
        notes.push(format!("vanilla materials with none of your meshes: {} (each got a hidden placeholder so the game doesn't crash)", list.join(", ")));
    }
    let left = l.slots.iter().zip(&scene.meshes).filter(|(s, _)| s.is_none()).map(|(_, m)| m.name.clone()).collect::<Vec<_>>();
    if !left.is_empty() {
        notes.push(format!("not given a vanilla material, so left out: {}", left.join(", ")));
    }
    Ok((out, notes))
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
        if users.len() > 1 && !imp.edit.lock.on {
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
    if imp.edit.lock.on {
        for (k, (n, v)) in imp.edit.lock.names.iter().zip(&imp.edit.lock.vanilla_names).enumerate() {
            if n != v {
                out.push(format!("Vanilla material #{k} renamed \"{v}\" → \"{n}\": vanilla code and animations look for \"{v}\"."));
            }
        }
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
    Slot(usize, Option<usize>),
    LockName(usize, String),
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
        let lockable = imp.vanilla.is_some();
        let link = imp.vanilla.as_ref().and_then(|p| fit::link_model(&p.models[p.chosen].0));
        if lockable {
            let mut on = imp.edit.lock.on;
            if ui.add_enabled(!edited, egui::Checkbox::new(&mut on, "Lock to vanilla materials")).on_hover_text("Use the vanilla model's own materials, in its order (as SuperBMD does with its materials file). The vanilla actor's code finds materials by number and its animations by name, so a different count or order can crash the game. Give each of your meshes one of them below.").changed() {
                ch.push(Change::LockOn(on));
            }
        }
        if let Some(l) = link {
            egui::Frame::group(ui.style()).show(ui, |ui| {
                ui.colored_label(th.accent, format!("Link material flag: {} {} ({}, {})", l.outfit, l.part, l.file, l.archive));
                ui.label(format!("Link's code uses materials 0 to {} of this model by number{}. Turn on Lock to vanilla materials to keep them.", l.needs - 1, if l.all_shown_hidden { ", and shows or hides every one of their meshes" } else { "" }));
            });
        }
        let lock = imp.edit.lock.on && lockable;
        let slot_label = |l: &Lock, k: usize| -> String {
            let why = link.and_then(|x| x.uses.iter().find(|u| u.0 as usize == k)).map(|u| format!(" ({})", u.1)).unwrap_or_default();
            format!("#{k} {}{why}", l.names.get(k).cloned().unwrap_or_default())
        };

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
                        let cur = imp.edit.lock.slots.get(k).copied().flatten();
                        let mut pick = cur;
                        ui.add_enabled_ui(!edited, |ui| {
                            egui::ComboBox::from_id_salt(("slot", i, k)).width(200.0).selected_text(cur.map(|s| slot_label(&imp.edit.lock, s)).unwrap_or_else(|| "— left out —".into())).show_ui(ui, |ui| {
                                ui.selectable_value(&mut pick, None, "— left out —");
                                for s in 0..imp.edit.lock.names.len() {
                                    ui.selectable_value(&mut pick, Some(s), slot_label(&imp.edit.lock, s));
                                }
                            });
                        });
                        if pick != cur {
                            ch.push(Change::Slot(k, pick));
                        }
                        ui.colored_label(th.text_dim, cur.map(|s| format!("game #{s}")).unwrap_or_default());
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
            egui::Grid::new(("editor_lockmats", i)).num_columns(3).striped(true).show(ui, |ui| {
                for k in 0..l.names.len() {
                    ui.label(format!("#{k}"));
                    if let Some(n) = name_box(ui, &mut imp.edit.bufs, (3, k), &l.names[k], !edited) {
                        ch.push(Change::LockName(k, n));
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
            Change::LockOn(on) => imp.edit.lock.on = on,
            Change::Slot(k, s) => {
                if let Some(x) = imp.edit.lock.slots.get_mut(k) {
                    *x = s;
                }
            }
            Change::LockName(k, n) => imp.edit.lock.names[k] = n,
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
