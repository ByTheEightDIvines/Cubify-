use std::path::{Path, PathBuf};
use std::sync::Arc;

use cubify_formats::import::vanilla::{self, Matched, Vanilla};
use cubify_formats::import::{self, Place, Scene};
use eframe::egui;

use crate::{theme, App};

pub const LINK_HEIGHT: f32 = 163.0;

pub struct Imported {
    pub name: String,
    pub source: PathBuf,
    pub scene: Arc<Scene>,
    pub place: Place,
    pub fit: f32,
    pub notes: Vec<String>,
    pub report: String,
    pub bytes: Vec<u8>,
    pub vanilla: Option<Pick>,
    pub replace: Option<crate::replace::Replace>,
    /// Names, assignments and the lock to vanilla materials (the Meshes, materials & textures part).
    pub edit: crate::editor::Edit,
    /// The Add to .dusk as a new archive choices.
    pub newarc: crate::newarc::NewArc,
}

/// Fine-tuning on top of a vanilla match: move, turn (degrees, X then Y then Z) and scale (per axis; a negative X
/// mirrors), about the middle of the vanilla model.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tune {
    pub offset: [f32; 3],
    pub turn: [f32; 3],
    pub scale: [f32; 3],
}

impl Default for Tune {
    fn default() -> Self {
        Tune { offset: [0.0; 3], turn: [0.0; 3], scale: [1.0; 3] }
    }
}

impl Tune {
    pub fn is_identity(&self) -> bool {
        *self == Tune::default()
    }
    pub fn matrix(&self, pivot: [f32; 3]) -> import::Mat {
        let r = |a: f32| a.to_radians();
        let (x, y, z) = (r(self.turn[0]), r(self.turn[1]), r(self.turn[2]));
        let q = |ax: [f32; 3], a: f32| [ax[0] * (a / 2.0).sin(), ax[1] * (a / 2.0).sin(), ax[2] * (a / 2.0).sin(), (a / 2.0).cos()];
        let rx = import::trs([0.0; 3], q([1.0, 0.0, 0.0], x), [1.0; 3]);
        let ry = import::trs([0.0; 3], q([0.0, 1.0, 0.0], y), [1.0; 3]);
        let rz = import::trs([0.0; 3], q([0.0, 0.0, 1.0], z), [1.0; 3]);
        let s = import::trs([0.0; 3], [0.0, 0.0, 0.0, 1.0], self.scale);
        let to = import::trs([pivot[0] + self.offset[0], pivot[1] + self.offset[1], pivot[2] + self.offset[2]], [0.0, 0.0, 0.0, 1.0], [1.0; 3]);
        let back = import::trs([-pivot[0], -pivot[1], -pivot[2]], [0.0, 0.0, 0.0, 1.0], [1.0; 3]);
        import::mul(&to, &import::mul(&rz, &import::mul(&ry, &import::mul(&rx, &import::mul(&s, &back)))))
    }
}

pub struct Pick {
    pub path: PathBuf,
    pub models: Vec<(String, Vec<u8>)>,
    pub chosen: usize,
    pub model: Arc<Vanilla>,
    pub matched: Matched,
    pub rank: usize,
    pub use_skeleton: bool,
    pub ghost: bool,
    pub tune: Tune,
}

impl Pick {
    pub fn ghost_name(&self) -> String {
        format!("vanilla {}", self.models[self.chosen].0.rsplit('/').next().unwrap_or(""))
    }
}

pub(crate) fn vanilla_models(path: &Path) -> Result<Vec<(String, Vec<u8>)>, String> {
    let raw = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let data = cubify_formats::yaz0::decompress_if_needed(&raw).map_err(|e| e.to_string())?;
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let mut out = Vec::new();
    if cubify_formats::rarc::is_rarc(&data) {
        let arc = cubify_formats::rarc::read(&data).map_err(|e| e.to_string())?;
        for f in arc.files {
            let low = f.path.to_ascii_lowercase();
            if low.ends_with(".bmd") || low.ends_with(".bdl") {
                out.push((f.path, f.data));
            }
        }
    } else if data.starts_with(b"J3D2") {
        out.push((name.clone(), data));
    }
    if out.is_empty() {
        return Err(format!("{name} has no .bmd / .bdl models"));
    }
    Ok(out)
}

pub(crate) fn likely_model(models: &[(String, Vec<u8>)], import_name: &str) -> usize {
    let stem = import_name.trim_end_matches(".bmd").to_ascii_lowercase();
    models
        .iter()
        .position(|(n, _)| n.rsplit('/').next().unwrap_or(n).to_ascii_lowercase().trim_end_matches(".bmd").trim_end_matches(".bdl") == stem)
        .unwrap_or_else(|| (0..models.len()).max_by_key(|&i| models[i].1.len()).unwrap_or(0))
}

pub fn decode(b: &[u8]) -> Option<(u32, u32, Vec<u8>)> {
    if b.starts_with(&[0x89, b'P', b'N', b'G']) {
        return crate::themewin::decode_rgba(b).ok();
    }
    if b.starts_with(&[0xFF, 0xD8]) {
        let mut dec = jpeg_decoder::Decoder::new(std::io::Cursor::new(b));
        let px = dec.decode().ok()?;
        let info = dec.info()?;
        let rgba: Vec<u8> = match info.pixel_format {
            jpeg_decoder::PixelFormat::RGB24 => px.chunks(3).flat_map(|c| [c[0], c[1], c[2], 255]).collect(),
            jpeg_decoder::PixelFormat::L8 => px.iter().flat_map(|&g| [g, g, g, 255]).collect(),
            jpeg_decoder::PixelFormat::L16 => px.chunks(2).flat_map(|c| [c[0], c[0], c[0], 255]).collect(),
            jpeg_decoder::PixelFormat::CMYK32 => px
                .chunks(4)
                .flat_map(|c| {
                    let k = 255 - c[3] as u32;
                    let f = |v: u8| ((255 - v as u32) * k / 255) as u8;
                    [f(c[0]), f(c[1]), f(c[2]), 255]
                })
                .collect(),
        };
        return Some((info.width as u32, info.height as u32, rgba));
    }
    None
}

fn build(imp: &mut Imported) -> Result<(), String> {
    crate::editor::prepare(imp);
    let mut place = imp.place;
    let mut skeleton = None;
    let mut extra = Vec::new();
    if let Some(p) = &imp.vanilla {
        place.align = p.matched.align;
        if !p.tune.is_identity() {
            let (mut lo, mut hi) = ([f32::MAX; 3], [f32::MIN; 3]);
            for q in &p.model.points {
                for a in 0..3 {
                    lo[a] = lo[a].min(q[a]);
                    hi[a] = hi[a].max(q[a]);
                }
            }
            let pivot = if lo[0] <= hi[0] { [(lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0, (lo[2] + hi[2]) / 2.0] } else { [0.0; 3] };
            place.align = import::mul(&p.tune.matrix(pivot), &place.align);
            extra.push(format!("fine-tuned: moved {:?}, turned {:?}°, scaled {:?}", p.tune.offset, p.tune.turn, p.tune.scale));
        }
        if p.matched.skeleton && p.use_skeleton {
            skeleton = Some(p.model.as_ref());
        }
        extra = p.matched.notes.clone();
        if p.matched.skeleton && !p.use_skeleton {
            extra.push("keeping the import's own skeleton (the game's animations may twist it)".into());
        }
    }
    let vanilla_bytes = crate::editor::source(imp).map(|s| s.3.to_vec());
    let (bytes, mut notes, original) = match vanilla_bytes.clone().filter(|_| crate::editor::locked(imp)) {
        Some(vb) => {
            let (b, n) = crate::editor::build_locked(&imp.scene, place, skeleton, &imp.edit.lock, &vb)?;
            (b, n, Some(vb))
        }
        None => {
            let (b, n) = import::to_bmd_on(&imp.scene, place, skeleton).map_err(|e| e.to_string())?;
            (b, n, None)
        }
    };
    let (bytes, report) = crate::shape::ship(bytes, original.as_deref())?;
    imp.edit.checks = match (crate::editor::source(imp), vanilla_bytes) {
        (Some((why, _, member, _)), Some(vb)) if why != crate::editor::Why::Borrow || crate::editor::locked(imp) => {
            let short = member.rsplit('/').next().unwrap_or(&member).to_string();
            match (cubify_formats::bmd::read(&bytes, &imp.name), cubify_formats::bmd::read(&vb, &member)) {
                (Ok(b), Ok(v)) => {
                    let mut c = cubify_formats::fit::link_problems(&member, &b);
                    c.extend(cubify_formats::fit::order_problems(&b, &v, &short));
                    c
                }
                _ => Vec::new(),
            }
        }
        _ => Vec::new(),
    };

    imp.bytes = bytes;
    extra.append(&mut notes);
    imp.notes = extra;
    imp.report = report;
    Ok(())
}

pub fn open(app: &mut App, path: &Path, raw: &[u8]) -> Result<String, String> {
    let file = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let dir = path.parent().map(|p| p.to_path_buf()).unwrap_or_default();
    let load = |n: &str| crate::read_beside(&dir.join(n));
    let scene = import::read(&file, raw, &load, &decode).map_err(|e| e.to_string())?;
    let stem: String = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "model".into());
    let stem: String = stem.chars().map(|c| if c.is_ascii_alphanumeric() || c == '_' || c == '-' { c } else { '_' }).collect();
    let taken = |n: &str| app.imports.iter().any(|i| i.name == n) || app.view.as_ref().is_some_and(|v| v.models.iter().any(|m| m.name == n));
    let mut name = format!("{stem}.bmd");
    let mut k = 2;
    while taken(&name) {
        name = format!("{stem}_{k}.bmd");
        k += 1;
    }
    let place = scene.default_place();
    let mut imp = Imported { name: name.clone(), source: path.to_path_buf(), scene: Arc::new(scene), place, fit: LINK_HEIGHT, notes: Vec::new(), report: String::new(), bytes: Vec::new(), vanilla: None, replace: None, edit: Default::default(), newarc: Default::default() };
    build(&mut imp)?;
    let tris: usize = imp.scene.meshes.iter().map(|m| m.tris.len()).sum();
    let msg = format!(
        "imported {} as {name}: {} meshes, {tris} triangles, {} textures, {} joints, {:.0} units tall. {}",
        file,
        imp.scene.meshes.len(),
        imp.scene.images.len(),
        imp.scene.joints.len(),
        imp.scene.height(imp.place.up_z) * imp.place.scale,
        imp.report
    );
    app.read_model(name, imp.bytes.clone());
    app.imports.push(imp);
    Ok(msg)
}

pub(crate) fn rebuild_pub(app: &mut App, i: usize) {
    rebuild(app, i)
}

fn rebuild(app: &mut App, i: usize) {
    let r = build(&mut app.imports[i]);
    let name = app.imports[i].name.clone();
    match r {
        Ok(()) => {
            if let Some(v) = app.view.as_mut() {
                v.models.retain(|m| m.name != name);
            }
            let bytes = app.imports[i].bytes.clone();
            app.read_model(name, bytes);
        }
        Err(e) => app.say(format!("{name}: {e}")),
    }
}

pub(crate) fn match_to(app: &mut App, i: usize, path: PathBuf, models: Vec<(String, Vec<u8>)>, chosen: usize, rank: usize) {
    let (mname, mbytes) = models[chosen].clone();
    let short = mname.rsplit('/').next().unwrap_or(&mname).to_string();
    let v = match vanilla::read_vanilla(&mbytes, &short) {
        Ok(v) => v,
        Err(e) => return app.say(format!("{short}: {e}")),
    };
    let imp = &app.imports[i];
    let matched = vanilla::match_vanilla_ranked(&imp.scene, imp.place, &v, rank);
    let (use_skeleton, ghost) = imp.vanilla.as_ref().map(|p| (p.use_skeleton, p.ghost)).unwrap_or((true, false));
    let tune = imp.vanilla.as_ref().filter(|p| p.path == path && p.chosen == chosen).map(|p| p.tune).unwrap_or_default();
    remove_ghost(app, i);
    app.imports[i].vanilla = Some(Pick { path, models, chosen, model: Arc::new(v), matched, rank, use_skeleton, ghost, tune });
    if ghost {
        show_ghost(app, i);
    }
    crate::replace::follow_pick(app, i);
    rebuild(app, i);
    let line = app.imports[i].vanilla.as_ref().and_then(|p| p.matched.notes.iter().find(|n| n.starts_with("matched")).cloned()).unwrap_or_default();
    app.say(format!("{}: {line}", app.imports[i].name));
}

fn remove_ghost(app: &mut App, i: usize) {
    if let Some(name) = app.imports[i].vanilla.as_ref().map(|p| p.ghost_name()) {
        if let Some(v) = app.view.as_mut() {
            v.models.retain(|m| m.name != name);
        }
    }
}

fn show_ghost(app: &mut App, i: usize) {
    if let Some(p) = &app.imports[i].vanilla {
        let (name, bytes) = (p.ghost_name(), p.models[p.chosen].1.clone());
        app.read_model(name, bytes);
    }
}

pub(crate) fn current(app: &App, i: usize) -> Result<Vec<u8>, String> {
    let imp = &app.imports[i];
    match app.shape.session.as_ref().filter(|s| s.model == imp.name).map(|s| s.bytes()).or_else(|| app.edited_models.get(&imp.name).cloned().map(Ok)) {
        Some(b) => crate::shape::ship(b?, Some(&imp.bytes)).map(|(b, _)| b),
        None => Ok(imp.bytes.clone()),
    }
}

fn arc_bytes(app: &App, i: usize) -> Result<(String, Vec<u8>), String> {
    let (stem, arc, _) = crate::newarc::archive(app, i)?;
    Ok((stem, arc))
}

pub fn panel(app: &mut App, ui: &mut egui::Ui) {
    if app.imports.is_empty() {
        return;
    }
    let th = app.themes.theme().clone();
    theme::section(ui, &th, "Imported models", "Models opened from OBJ, PLY, glTF / GLB or DAE files: their size, which way is up, and saving them for the game", true, |ui| {
        let mut act: Option<(usize, &str)> = None;
        for i in 0..app.imports.len() {
            let edited = app.edited_models.contains_key(&app.imports[i].name) || app.shape.session.as_ref().is_some_and(|s| s.model == app.imports[i].name);
            let matched = app.imports[i].vanilla.is_some();
            let locked = edited || matched;
            let imp = &mut app.imports[i];
            ui.separator();
            ui.label(egui::RichText::new(&imp.name).strong());
            ui.colored_label(th.text_dim, imp.source.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default());
            let h = imp.scene.height(imp.place.up_z) * imp.place.scale;
            ui.label(format!("{:.1} units tall  ({} joints)", h, imp.scene.joints.len()));
            ui.add_enabled_ui(!locked, |ui| {
                ui.horizontal(|ui| {
                    ui.label("Size ×").on_hover_text("Game units per unit in the file (100 = a file in metres)");
                    let r = ui.add(egui::DragValue::new(&mut imp.place.scale).speed(0.01).range(0.0001..=100000.0)).on_hover_text("Drag or type the scale (the model is rebuilt when you let go)");
                    if r.drag_stopped() || r.lost_focus() {
                        act = Some((i, "rebuild"));
                    }
                });
                ui.horizontal(|ui| {
                    if theme::button(ui, &th, "Auto-fit", "Scale it to the height on the right", false, true).clicked() {
                        imp.place.scale = imp.scene.fit(imp.fit, imp.place.up_z);
                        act = Some((i, "rebuild"));
                    }
                    ui.label("to");
                    ui.add(egui::DragValue::new(&mut imp.fit).speed(1.0).range(1.0..=100000.0).suffix(" units")).on_hover_text(format!("Target height; Link's body is {LINK_HEIGHT} units"));
                    if ui.small_button("Link").on_hover_text(format!("Link's height ({LINK_HEIGHT})")).clicked() {
                        imp.fit = LINK_HEIGHT;
                    }
                });
                ui.horizontal(|ui| {
                    ui.label("Up:");
                    let mut z = imp.place.up_z;
                    ui.radio_value(&mut z, false, "Y up").on_hover_text("glTF, OBJ and most files");
                    ui.radio_value(&mut z, true, "Z up").on_hover_text("Blender's own axes, PLY, many DAEs");
                    if z != imp.place.up_z {
                        imp.place.up_z = z;
                        act = Some((i, "rebuild"));
                    }
                });
            });
            if edited {
                ui.colored_label(th.text_dim, "Edited in the other tabs, so its size is set now (Scale in the Shape tab still works).");
            } else if matched {
                ui.colored_label(th.text_dim, "Placed by the vanilla match (Undo match to size it yourself).");
            }
            ui.add_enabled_ui(!edited, |ui| {
                ui.horizontal_wrapped(|ui| {
                    if theme::button(ui, &th, "Match vanilla model…", "Pick the game model this replaces (a .bmd, or the archive it's in, from your game dump): yours is moved, turned and sized to sit exactly where it does. A rigged model also gets the vanilla skeleton, so the game's animations fit", false, true).clicked() {
                        act = Some((i, "match"));
                    }
                    if let Some(p) = &imp.vanilla {
                        if !p.matched.skeleton && theme::button(ui, &th, "Try another angle", "The next best way round, if the match picked the wrong one (a symmetric shape can fit more than one way)", false, true).clicked() {
                            act = Some((i, "angle"));
                        }
                        if theme::button(ui, &th, "Undo match", "Back to your own position, size and skeleton", false, true).clicked() {
                            act = Some((i, "unmatch"));
                        }
                    }
                });
            });
            if let Some(p) = &mut imp.vanilla {
                if p.models.len() > 1 {
                    let mut c = p.chosen;
                    egui::ComboBox::from_id_salt(("vanilla_model", i)).selected_text(p.models[c].0.clone()).show_ui(ui, |ui| {
                        for (k, (n, _)) in p.models.iter().enumerate() {
                            ui.selectable_value(&mut c, k, n);
                        }
                    }).response.on_hover_text("Which model in the archive yours replaces");
                    if c != p.chosen {
                        p.chosen = c;
                        act = Some((i, "rematch"));
                    }
                }
                ui.horizontal_wrapped(|ui| {
                    if ui.checkbox(&mut p.ghost, "Show vanilla").on_hover_text("Show the vanilla model in the view too, to compare (it sits in the same place, so turn it off to see yours alone)").changed() {
                        act = Some((i, "ghost"));
                    }
                    if p.matched.skeleton && ui.checkbox(&mut p.use_skeleton, "Use vanilla skeleton").on_hover_text("The game finds Link's joints by number and turns each about its own axes: with the vanilla skeleton its animations fit. Off keeps your file's skeleton").changed() {
                        act = Some((i, "rebuild"));
                    }
                });
            }
            ui.colored_label(th.text_dim, &imp.report);
            for n in &imp.notes {
                ui.colored_label(th.text_dim, format!("• {n}"));
            }
            ui.horizontal_wrapped(|ui| {
                if theme::button(ui, &th, "Save .bmd…", "Save it as a .bmd file", false, true).clicked() {
                    act = Some((i, "bmd"));
                }
                if theme::button(ui, &th, "Save .arc…", "Save it in a new archive (the model in bmdr/), ready for the game", false, true).clicked() {
                    act = Some((i, "arc"));
                }
            });
            if act.is_none() {
                crate::editor::panel(app, ui, i, edited);
            }
            if act.is_none() {
                crate::newarc::panel(app, ui, i);
            }
            if act.is_none() {
                crate::replace::panel(app, ui, i);
            }
        }
        let Some((i, what)) = act else { return };
        match what {
            "rebuild" => rebuild(app, i),
            "match" => {
                if let Some(path) = rfd::FileDialog::new().add_filter("Game model or archive", &["bmd", "bdl", "arc", "szs"]).pick_file() {
                    match vanilla_models(&path) {
                        Ok(models) => {
                            let chosen = likely_model(&models, &app.imports[i].name);
                            match_to(app, i, path, models, chosen, 0);
                        }
                        Err(e) => app.say(e),
                    }
                }
            }
            "rematch" | "angle" => {
                if let Some(p) = app.imports[i].vanilla.as_ref() {
                    let (path, models, chosen) = (p.path.clone(), p.models.clone(), p.chosen);
                    let rank = if what == "angle" { p.rank + 1 } else { 0 };
                    match_to(app, i, path, models, chosen, rank);
                }
            }
            "unmatch" => {
                remove_ghost(app, i);
                app.imports[i].vanilla = None;
                app.imports[i].replace = None;
                rebuild(app, i);
            }
            "ghost" => {
                let on = app.imports[i].vanilla.as_ref().is_some_and(|p| p.ghost);
                remove_ghost(app, i);
                if on {
                    show_ghost(app, i);
                }
            }
            "bmd" => match current(app, i) {
                Ok(b) => {
                    if let Some(out) = rfd::FileDialog::new().set_file_name(&app.imports[i].name).add_filter("Model", &["bmd"]).save_file() {
                        let msg = match std::fs::write(&out, &b) {
                            Ok(()) => format!("Saved {}", out.display()),
                            Err(e) => format!("Save failed: {e}"),
                        };
                        app.say(msg);
                    }
                }
                Err(e) => app.say(e),
            },
            "arc" => match arc_bytes(app, i) {
                Ok((stem, arc)) => {
                    if let Some(out) = rfd::FileDialog::new().set_file_name(format!("{stem}.arc")).add_filter("Archive", &["arc"]).save_file() {
                        let msg = match std::fs::write(&out, &arc) {
                            Ok(()) => format!("Saved {}", out.display()),
                            Err(e) => format!("Save failed: {e}"),
                        };
                        app.say(msg);
                    }
                }
                Err(e) => app.say(e),
            },
            _ => {}
        }
    });
}

pub fn import_cmd(app: &mut App, b: &serde_json::Value) -> Result<serde_json::Value, String> {
    let path = b.get("path").and_then(|v| v.as_str()).ok_or("import needs a path (.obj .ply .gltf .glb .dae)")?;
    let raw = std::fs::read(path).map_err(|e| format!("{path}: {e}"))?;
    let msg = open(app, Path::new(path), &raw)?;
    let i = app.imports.len() - 1;
    let mut changed = false;
    if let Some(s) = b.get("scale").and_then(|v| v.as_f64()) {
        app.imports[i].place.scale = s as f32;
        changed = true;
    }
    if let Some(z) = b.get("up_z").and_then(|v| v.as_bool()) {
        app.imports[i].place.up_z = z;
        changed = true;
    }
    if let Some(f) = b.get("fit").and_then(|v| v.as_f64()) {
        let imp = &mut app.imports[i];
        imp.place.scale = imp.scene.fit(f as f32, imp.place.up_z);
        changed = true;
    }
    if changed {
        rebuild(app, i);
    }
    if let Some(vp) = b.get("vanilla").and_then(|v| v.as_str()) {
        let path = PathBuf::from(vp);
        let models = vanilla_models(&path)?;
        let chosen = match b.get("vanilla_model").and_then(|v| v.as_str()) {
            Some(n) => models.iter().position(|(m, _)| m.ends_with(n)).ok_or_else(|| format!("{vp} has no model {n}"))?,
            None => likely_model(&models, &app.imports[i].name),
        };
        match_to(app, i, path, models, chosen, 0);
    }
    let imp = &app.imports[i];
    let h = imp.scene.height(imp.place.up_z) * imp.place.scale;
    Ok(serde_json::json!({ "model": imp.name, "message": msg, "height": h, "scale": imp.place.scale, "up_z": imp.place.up_z, "joints": imp.scene.joints.len(), "checklist": imp.report, "notes": imp.notes, "matched": imp.vanilla.as_ref().map(|p| p.matched.notes.clone()), "vanilla_skeleton": imp.vanilla.as_ref().is_some_and(|p| p.matched.skeleton && p.use_skeleton) }))
}
