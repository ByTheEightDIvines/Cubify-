//! Add to .dusk as a new archive: whose code loads it, where its animations come from, which folder the model goes in;
//! the checks for those choices (they only warn: the archive is always added), the material map for actor code, and
//! the list of every check for the Help window.

use std::path::PathBuf;
use std::sync::Arc;

use cubify_formats::{anim, bmd, fit, rarc, yaz0};
use eframe::egui;
use serde_json::{json, Value};

use crate::{theme, App};

const WARN: egui::Color32 = egui::Color32::from_rgb(230, 180, 70);

#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub enum Code {
    #[default]
    Custom,
    Vanilla,
}

#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub enum AnimSrc {
    #[default]
    None,
    Choose,
    Vanilla,
}

#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub enum Folder {
    #[default]
    Bmdr,
    Bmwr,
}

impl Folder {
    pub fn dir(self) -> &'static str {
        match self {
            Folder::Bmdr => "bmdr",
            Folder::Bmwr => "bmwr",
        }
    }
}

#[derive(Default)]
pub struct NewArc {
    pub code: Code,
    /// The vanilla model whose actor code will draw this one: (archive or file, model in it, its bytes).
    pub vanilla: Option<(PathBuf, String, Vec<u8>)>,
    pub anims: AnimSrc,
    /// Animations to put in the archive, in this order (their order sets their file numbers).
    pub chosen: Vec<(String, Vec<u8>)>,
    pub anim_arc: Option<PathBuf>,
    pub folder: Folder,
    pub report: Vec<String>,
    pub msg: String,
}

pub const ABOUT: &str = "A new archive loads alongside the game's own and replaces nothing. Use one for:\n\
• a fully custom actor, with code of your own that loads this archive\n\
• an extra prop or object that sits next to the game's models\n\
• a test model you don't want to overwrite anything with\n\
To change a model the game already has, use Replace in archive below instead.";

/// Animation files (.bck .btk .brk .btp) in the archives open in Cubify: (label, archive index, file index).
pub fn loaded_anims(app: &App) -> Vec<(String, usize, usize)> {
    let mut out = Vec::new();
    for (ai, (an, a)) in app.archives.iter().enumerate() {
        for (fi, f) in a.files.iter().enumerate() {
            if crate::anim::is_anim(&f.path) {
                out.push((format!("{an}: {}", f.path), ai, fi));
            }
        }
    }
    out
}

fn file_name(p: &str) -> String {
    p.replace('\\', "/").rsplit(['/', ':']).next().unwrap_or(p).to_string()
}

/// The animations list with Add from PC… / Add from Cubify…, ✕, and ▲ ▼ to change the order.
pub fn anim_list(ui: &mut egui::Ui, th: &theme::Theme, id: impl std::hash::Hash + Copy, loaded: &[(String, usize, usize)], list: &mut Vec<(String, Vec<u8>)>) -> Option<(usize, usize)> {
    let mut from_cubify = None;
    let (mut remove, mut up) = (None, None);
    for (k, (n, b)) in list.iter().enumerate() {
        ui.horizontal(|ui| {
            if ui.small_button("✕").on_hover_text("Take it out").clicked() {
                remove = Some(k);
            }
            if ui.add_enabled(k > 0, egui::Button::new("▲").small()).on_hover_text("Earlier in the archive (its file number goes down)").clicked() {
                up = Some(k);
            }
            ui.label(n);
            ui.colored_label(th.text_dim, crate::dusk::size_text(b.len() as u64));
        });
    }
    if let Some(k) = remove {
        list.remove(k);
    }
    if let Some(k) = up {
        list.swap(k, k - 1);
    }
    ui.horizontal_wrapped(|ui| {
        if theme::button(ui, th, "Add from PC…", "Animation files from your PC (.bck .btk .brk .btp)", false, true).clicked() {
            if let Some(ps) = rfd::FileDialog::new().add_filter("Animation", &["bck", "btk", "brk", "btp"]).pick_files() {
                for p in ps {
                    if let Ok(b) = std::fs::read(&p) {
                        list.push((p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(), b));
                    }
                }
            }
        }
        ui.add_enabled_ui(!loaded.is_empty(), |ui| {
            ui.menu_button("Add from Cubify…", |ui| {
                egui::ScrollArea::vertical().id_salt(("anims_loaded", id)).max_height(320.0).show(ui, |ui| {
                    for (label, ai, fi) in loaded {
                        if ui.button(label).clicked() {
                            from_cubify = Some((*ai, *fi));
                            ui.close_menu();
                        }
                    }
                });
            })
            .response
            .on_hover_text("Animations in the archives open in Cubify")
            .on_disabled_hover_text("Open an archive with animations first");
        });
    });
    from_cubify
}

/// Reads an animation file (Yaz0 or not).
pub fn read_anim(name: &str, b: &[u8]) -> Result<anim::Anim, String> {
    let d = yaz0::decompress_if_needed(b).map_err(|e| e.to_string())?;
    anim::read(&d, name).map_err(|e| e.to_string())?.ok_or_else(|| format!("{name}: not an animation Cubify reads (.bck .btk .brk .btp)"))
}

fn anim_dir(name: &str) -> String {
    name.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase()).unwrap_or_else(|| "anim".into())
}

/// The archive: the model in bmdr/ or bmwr/, then the chosen animations. Returns its name, bytes and each file's number.
pub fn archive(app: &App, i: usize) -> Result<(String, Vec<u8>, Vec<(usize, String)>), String> {
    let bytes = crate::importer::current(app, i)?;
    let imp = &app.imports[i];
    let name = imp.name.to_ascii_lowercase();
    let stem = name.trim_end_matches(".bmd").to_string();
    let mut files = vec![(format!("{}/{name}", imp.newarc.folder.dir()), bytes)];
    if imp.newarc.anims == AnimSrc::Choose {
        for (n, b) in &imp.newarc.chosen {
            files.push((format!("{}/{}", anim_dir(n), n.to_ascii_lowercase()), b.clone()));
        }
    }
    let arc = rarc::build(&stem, &files).map_err(|e| e.to_string())?;
    let read = rarc::read(&arc).map_err(|e| e.to_string())?;
    let numbers = read.files.iter().filter_map(|f| rarc::file_number(&read, f).map(|n| (n, f.path.clone()))).collect();
    Ok((stem, arc, numbers))
}

/// Every warning for the new archive with these choices.
pub fn checks(app: &App, i: usize) -> Vec<String> {
    let imp = &app.imports[i];
    let na = &imp.newarc;
    let mut out: Vec<String> = crate::editor::warnings(imp);
    let b = match crate::importer::current(app, i).and_then(|d| bmd::read(&d, &imp.name).map_err(|e| e.to_string())) {
        Ok(b) => b,
        Err(e) => return vec![format!("the model couldn't be read for the checks: {e}")],
    };
    match na.code {
        Code::Custom => out.extend(fit::duplicate_names(&b)),
        Code::Vanilla => {
            out.push("Vanilla actor code only loads the archive names written into it: this new archive is only used if something points that actor at it.".into());
            match &na.vanilla {
                Some((_, member, vb)) => match bmd::read(vb, member) {
                    Ok(vbmd) => {
                        out.extend(fit::order_problems(&b, &vbmd, &file_name(member)));
                        out.extend(fit::link_problems(member, &b));
                    }
                    Err(e) => out.push(format!("{member} couldn't be read: {e}")),
                },
                None => out.push("Pick the vanilla model its code was made for (Which vanilla model?), so the material order can be checked.".into()),
            }
        }
    }
    match na.anims {
        AnimSrc::None => {}
        AnimSrc::Choose => {
            if na.chosen.is_empty() {
                out.push("Choose animations is picked but none were added: the archive has no animations, which only works if its code loads none.".into());
            }
            for (n, bytes) in &na.chosen {
                match read_anim(n, bytes) {
                    Ok(a) => out.extend(fit::anim_problems(&b, &a, n)),
                    Err(e) => out.push(e),
                }
            }
        }
        AnimSrc::Vanilla => match &na.anim_arc {
            None => out.push("Use a vanilla archive's animations is picked but no archive was chosen.".into()),
            Some(p) => match std::fs::read(p).map_err(|e| e.to_string()).and_then(|raw| rarc::read(&raw).map_err(|e| e.to_string())) {
                Ok(a) => {
                    let mut found = 0;
                    let mut lines = Vec::new();
                    for f in &a.files {
                        let low = f.path.to_ascii_lowercase();
                        if !(low.ends_with(".btk") || low.ends_with(".brk") || low.ends_with(".btp") || low.ends_with(".bck")) {
                            continue;
                        }
                        found += 1;
                        if let Ok(an) = read_anim(&f.path, &f.data) {
                            lines.extend(fit::anim_problems(&b, &an, &file_name(&f.path)));
                        }
                    }
                    if found == 0 {
                        out.push(format!("{} has no animations.", p.display()));
                    }
                    let more = lines.len().saturating_sub(12);
                    out.extend(lines.into_iter().take(12));
                    if more > 0 {
                        out.push(format!("…and {more} more animation warnings."));
                    }
                }
                Err(e) => out.push(format!("{}: {e}", p.display())),
            },
        },
    }
    if na.folder == Folder::Bmwr {
        out.extend(fit::warp_problems(&b));
    }
    out
}

/// What actor code needs to know: each material's number, name, meshes and textures, and each file's number.
pub fn material_map(app: &App, i: usize) -> Result<Value, String> {
    let imp = &app.imports[i];
    let d = crate::importer::current(app, i)?;
    let b = bmd::read(&d, &imp.name).map_err(|e| e.to_string())?;
    let (stem, _, files) = archive(app, i)?;
    let order = crate::editor::output_meshes(imp);
    let mats: Vec<Value> = b
        .materials
        .iter()
        .enumerate()
        .map(|(k, m)| {
            let meshes: Vec<Value> = order.get(k).and_then(|&x| imp.scene.meshes.get(x)).map(|x| vec![json!({ "mesh": x.name, "blender_object": x.object })]).unwrap_or_default();
            let tex: Vec<Value> = m.tex_no.iter().flatten().map(|&t| json!({ "number": t, "name": b.texture_names.get(t as usize) })).collect();
            json!({ "number": k, "name": m.name, "meshes": meshes, "textures": tex })
        })
        .collect();
    Ok(json!({
        "archive": format!("{stem}.arc"),
        "load_with": format!("dComIfG_getObjectRes(\"{stem}\", file number) — or by file name"),
        "note": "One material per mesh, as Blender exports them (and SuperBMD writes them). With Lock to vanilla materials they're in the vanilla order. Mesh names are Cubify's (the game file has none).",
        "materials": mats,
        "textures": b.texture_names.iter().enumerate().map(|(k, n)| json!({ "number": k, "name": n })).collect::<Vec<_>>(),
        "files": files.iter().map(|(n, p)| json!({ "number": n, "path": p })).collect::<Vec<_>>(),
    }))
}

fn add_to_dusk(app: &mut App, i: usize) -> Result<String, String> {
    let (stem, arc, _) = archive(app, i)?;
    let report = checks(app, i);
    let dest = format!("overlay/res/Object/{stem}.arc");
    app.dusk.project.files.retain(|e| e.dest != dest);
    app.dusk.project.files.push(crate::dusk::Entry::new(dest.clone(), crate::dusk::Source::Bytes(Arc::new(arc))));
    if !app.dusk.project.kinds.contains(&crate::duskkind::Kind::Models) {
        app.dusk.project.kinds.push(crate::duskkind::Kind::Models);
    }
    app.dusk.open = true;
    let n = report.len();
    app.imports[i].newarc.report = report;
    Ok(if n == 0 { format!("{dest} added to the .dusk") } else { format!("{dest} added to the .dusk with {n} warnings (below)") })
}

fn pick_vanilla(app: &mut App, i: usize) -> Result<String, String> {
    let mut dlg = rfd::FileDialog::new().add_filter("Game model or archive", &["bmd", "bdl", "arc", "szs"]);
    if let Some(d) = crate::replace::dump_folder().and_then(|d| crate::replace::res_dir(&d)) {
        dlg = dlg.set_directory(d);
    }
    let Some(p) = dlg.pick_file() else { return Ok(String::new()) };
    let models = crate::importer::vanilla_models(&p)?;
    let k = crate::importer::likely_model(&models, &app.imports[i].name);
    let (m, b) = models[k].clone();
    app.imports[i].newarc.vanilla = Some((p.clone(), m.clone(), b));
    Ok(format!("Checking against {m} in {}", p.file_name().map(|n| n.to_string_lossy()).unwrap_or_default()))
}

fn radio<T: PartialEq + Copy>(ui: &mut egui::Ui, th: &theme::Theme, v: &mut T, x: T, label: &str, why: &str) -> bool {
    let r = ui.radio_value(v, x, label).changed();
    ui.indent(label, |ui| {
        ui.colored_label(th.text_dim, why);
    });
    r
}

/// The new-archive part of an imported model's panel.
pub fn panel(app: &mut App, ui: &mut egui::Ui, i: usize) {
    let th = app.themes.theme().clone();
    let loaded = loaded_anims(app);
    let mut act: Option<&str> = None;
    let mut from_cubify = None;
    egui::CollapsingHeader::new("Add to .dusk as a new archive").id_salt(("newarc", i)).default_open(false).show(ui, |ui| {
        ui.colored_label(th.text_dim, ABOUT);
        let matched = app.imports[i].vanilla.as_ref().map(|p| (p.path.clone(), p.models[p.chosen].0.clone(), p.models[p.chosen].1.clone()));
        let na = &mut app.imports[i].newarc;

        ui.label(egui::RichText::new("Whose code loads it?").strong());
        ui.colored_label(th.text_dim, "Asked because code that finds materials by number needs them in a fixed order.");
        let before = (na.code, na.vanilla.as_ref().map(|v| v.1.clone()));
        radio(ui, &th, &mut na.code, Code::Custom, "Fully custom actor (your own code)", "Names and order are yours: no vanilla code reads them, so Lock to vanilla materials is off (Borrow vanilla materials is there if you want a vanilla model's exact look). Save the material map so your code knows each number.");
        if radio(ui, &th, &mut na.code, Code::Vanilla, "A vanilla actor's code", "That actor's code finds materials by number, so Lock to vanilla materials turns on (in Meshes, materials & textures) and the count and order are checked against its vanilla model.") && na.vanilla.is_none() {
            na.vanilla = matched;
        }
        if before != (na.code, na.vanilla.as_ref().map(|v| v.1.clone())) {
            act = Some("rebuild");
        }
        if na.code == Code::Vanilla {
            ui.horizontal_wrapped(|ui| {
                ui.label(na.vanilla.as_ref().map(|v| format!("Vanilla model: {}", v.1)).unwrap_or_else(|| "Vanilla model: not picked".into()));
                if theme::button(ui, &th, "Which vanilla model?", "The game model (or archive) the actor's code was made for", false, true).clicked() {
                    act = Some("vanilla");
                }
            });
        }

        ui.label(egui::RichText::new("Animations").strong());
        ui.colored_label(th.text_dim, "Asked because animations find materials by name and joints by number, and actor code loads them from its own archive.");
        radio(ui, &th, &mut na.anims, AnimSrc::None, "No custom animations", "Nothing is checked.");
        radio(ui, &th, &mut na.anims, AnimSrc::Choose, "Choose animations", "They go in this archive; each is checked against the model. Their order sets their file numbers.");
        radio(ui, &th, &mut na.anims, AnimSrc::Vanilla, "Use a vanilla archive's animations", "Your material names must match the ones those animations look for.");
        match na.anims {
            AnimSrc::Choose => from_cubify = anim_list(ui, &th, ("newarc_anims", i), &loaded, &mut na.chosen),
            AnimSrc::Vanilla => {
                ui.horizontal_wrapped(|ui| {
                    ui.label(na.anim_arc.as_ref().map(|p| format!("Archive: {}", p.display())).unwrap_or_else(|| "Archive: not picked".into()));
                    if theme::button(ui, &th, "Which archive?", "The game archive whose animations this model will play", false, true).clicked() {
                        act = Some("anim_arc");
                    }
                });
            }
            AnimSrc::None => {}
        }

        ui.label(egui::RichText::new("Archive folder").strong());
        ui.colored_label(th.text_dim, "Asked because the game treats models differently by folder when it loads them.");
        radio(ui, &th, &mut na.folder, Folder::Bmdr, "bmdr (normal)", "Most models.");
        radio(ui, &th, &mut na.folder, Folder::Bmwr, "bmwr (warp-in prop)", "The game adds a warp-in effect to these on load, so each material must have under 4 TEV stages and texture coordinate sets, with texture slot 3 empty.");

        ui.horizontal_wrapped(|ui| {
            if theme::button(ui, &th, "Check", "Run the checks for these choices (nothing is blocked)", false, true).clicked() {
                act = Some("check");
            }
            if theme::button(ui, &th, "Add to .dusk as a new archive", "Put it in the .dusk as a NEW archive (overlay/res/Object/). Warnings never stop it being added", false, true).clicked() {
                act = Some("dusk");
            }
            if theme::button(ui, &th, "Save material map…", "A JSON file with each material's number, name, meshes and textures, and each file's number in the archive, for your actor code", false, true).clicked() {
                act = Some("map");
            }
            if theme::button(ui, &th, "Checks & flags help", "What each warning means", false, true).clicked() {
                act = Some("help");
            }
        });
        for w in &na.report {
            ui.colored_label(WARN, format!("⚠ {w}"));
        }
        if !na.msg.is_empty() {
            ui.colored_label(th.text_dim, &na.msg);
        }
    });
    if let Some((ai, fi)) = from_cubify {
        if let Some(f) = app.archives.get(ai).and_then(|(_, a)| a.files.get(fi)) {
            let data = yaz0::decompress_if_needed(&f.data).unwrap_or_else(|_| f.data.clone());
            app.imports[i].newarc.chosen.push((file_name(&f.path), data));
        }
    }
    let msg = match act {
        Some("vanilla") => {
            let r = pick_vanilla(app, i);
            crate::importer::rebuild_pub(app, i);
            r
        }
        Some("rebuild") => {
            crate::importer::rebuild_pub(app, i);
            Ok(String::new())
        }
        Some("anim_arc") => {
            let mut dlg = rfd::FileDialog::new().add_filter("Game archive", &["arc", "szs"]);
            if let Some(d) = crate::replace::dump_folder().and_then(|d| crate::replace::res_dir(&d)) {
                dlg = dlg.set_directory(d);
            }
            if let Some(p) = dlg.pick_file() {
                app.imports[i].newarc.anim_arc = Some(p);
            }
            Ok(String::new())
        }
        Some("check") => {
            let r = checks(app, i);
            let n = r.len();
            app.imports[i].newarc.report = r;
            Ok(if n == 0 { "No warnings.".into() } else { format!("{n} warnings") })
        }
        Some("dusk") => add_to_dusk(app, i),
        Some("map") => match material_map(app, i) {
            Ok(v) => {
                let stem = app.imports[i].name.trim_end_matches(".bmd").to_string();
                match rfd::FileDialog::new().set_file_name(format!("{stem}_material_map.json")).add_filter("JSON", &["json"]).save_file() {
                    Some(p) => std::fs::write(&p, serde_json::to_string_pretty(&v).unwrap_or_default()).map(|_| format!("Saved {}", p.display())).map_err(|e| e.to_string()),
                    None => Ok(String::new()),
                }
            }
            Err(e) => Err(e),
        },
        Some("help") => {
            app.help.open = true;
            app.help.page = crate::help::Page::Checks;
            Ok(String::new())
        }
        _ => return,
    };
    let m = msg.unwrap_or_else(|e| e);
    if !m.is_empty() {
        app.imports[i].newarc.msg = m;
    }
}

/// Every picker option, flag and warning, for Help → Checks & flags: (heading, [(what, what it means / how to fix)]).
pub const HELP: &[(&str, &[(&str, &str)])] = &[
    (
        "Nothing here blocks",
        &[("Warnings", "Every check only warns. Cubify still builds the model, adds the archive and saves the .dusk; the warnings say what may go wrong in game and how to fix it.")],
    ),
    (
        "Names from Blender",
        &[
            ("…ends in Blender's duplicate number", "A name like Skin.001 or Body.003 is usually a leftover copy from Blender. Code or animations looking for \"Skin\" won't find \"Skin.001\". Rename it in Blender or in Meshes, materials & textures."),
            ("Blender object … came in as N meshes", "One Blender object with several materials is split into one mesh per material, because the game draws one material per mesh. The editor groups them under the object's name."),
            ("…is stored as …", "The game keeps plain ASCII names: other letters become _. Rename it if code or animations need the exact name."),
            ("Mesh … has no material", "The file gave it none, so it gets Cubify's plain grey material (cubify_plain). Give it a material in Blender or in the editor."),
            ("Material … is on N meshes", "Cubify writes one material per mesh, so the game gets N materials with that name. A lookup by name only finds the first. Give each mesh its own material if code looks them up by name."),
        ],
    ),
    (
        "Lock to vanilla materials (works like SuperBMD)",
        &[
            ("What it does", "Works like SuperBMD with a materials file in strict order, the vanilla model being the file. Each mesh keeps its own material, as Blender exports it. A Blender material with a vanilla material's name gets that vanilla material exactly as Nintendo made it: its settings and all its textures. The materials are then put in the vanilla order. Nothing is merged and nothing is made up."),
            ("When it's on", "Replace in archive, and a new archive with \"A vanilla actor's code\": that code finds materials by number, so they must line up. On by default there."),
            ("When it's off", "A fully custom actor or a prop: your own code draws it, so its materials don't have to match anything. The lock is then \"Borrow vanilla materials (optional)\", off by default: turn it on only to use a vanilla model's exact look."),
            ("Assigning a mesh", "Name its material in Blender like the vanilla one, or pick the vanilla material in the mesh's list (which does the same). One mesh per vanilla material, as in vanilla."),
            ("…was matched … ignoring capitals / Blender's duplicate number / by dropping leading characters", "The name wasn't exact, so it was matched the way SuperBMD does (including its trim of exporter prefixes such as m_). Just a note: check it's the material you meant."),
            ("…isn't one of the vanilla model's", "That material keeps its Blender settings and goes after the vanilla ones. SuperBMD's strict order would stop here."),
            ("Vanilla material #N … has no mesh", "It's left out, so every material after it moves down a number: code using #N or later gets the wrong material, or reads past the end and crashes. Give it a mesh."),
            ("Vanilla material #N … draws 1 mesh in vanilla and 2 of yours use it", "Each mesh gets its own copy, so every material after it moves up: the model no longer matches vanilla. Give each mesh its own vanilla material."),
            ("…materials and the vanilla model has …", "The counts differ. SuperBMD's strict order needs the same count."),
            ("Replace from PC (textures)", "Swaps a vanilla texture's picture. Every material using that texture changes. A material can't be moved to a different vanilla texture."),
            ("One UV set", "Your meshes carry one set of texture coordinates. A vanilla material that reads a second set maps its textures wrong on your mesh (it doesn't crash)."),
        ],
    ),
    (
        "Materials without the lock",
        &[
            ("One material per mesh", "As Blender exports them: the game's material numbers follow the mesh order (shown as game #N)."),
            ("One texture per material", "A material made from your Blender file gets one texture (its first). Vanilla materials under the lock keep all of theirs."),
        ],
    ),
    (
        "Link material flag",
        &[
            ("What it is", "Link's code uses fixed material numbers on each of his models: tinting when he's wet, showing and hiding pieces (hookshot aim, boots, the Zora mask) and hand poses. Cubify knows them for every outfit: Kmdl al.bmd (18), Zmdl zl.bmd (14), Mmdl ml.bmd (13), Bmdl bl.bmd (8), the hats (al_head 1, zl_head 2, ml_head 3, bl_head 1), the hands (al_hands, bl_hands: 11) and the wolf (wl.bmd: 6)."),
            ("…reads past the end, which crashes", "The model has fewer materials than Link's code uses. Turn on Lock to vanilla materials and give every vanilla material a mesh."),
            ("…have no mesh", "Link's code shows and hides those materials' meshes, so each needs one."),
            ("Material #N is named …, vanilla's #N is …", "The materials don't line up with vanilla: usually a vanilla material with no mesh, or two meshes on one. Link's code would tint or hide the wrong piece."),
            ("Where vanilla comes from", "Your game dump or the file you pick. Cubify can't tell a modded file from a vanilla one, so check against a clean dump."),
        ],
    ),
    (
        "Whose code loads it? (new archive)",
        &[
            ("Fully custom actor (your own code)", "Names and order are yours, so the lock is off (Borrow vanilla materials is optional). Checked: two materials with one name. Save the material map for your code."),
            ("A vanilla actor's code", "Turns on Lock to vanilla materials. Checked against the vanilla model you pick: fewer materials (can crash), a different name at a number, more materials (just a note), materials with no mesh. Vanilla code only loads the archive names written into it."),
            ("Two or more materials are named …", "A lookup by name only finds the first."),
        ],
    ),
    (
        "Animations",
        &[
            ("No custom animations", "Nothing is checked."),
            ("Choose animations", "Your files go in the archive (bck/, btk/, brk/, btp/) in the listed order, which sets their file numbers. Picked but none added: a warning, and the archive has none."),
            ("Use a vanilla archive's animations", "Checked: every material those animations look for exists in your model."),
            ("…animates … which this model doesn't have", "That part won't animate (the game skips it without crashing). Rename the material to the name the animation uses."),
            ("…swaps to texture #N", "A texture-swap animation (.btp) points at texture numbers, so the model needs at least that many textures, in the order the animation expects."),
            ("…moves N joints", "A skeleton animation (.bck) has a track per joint; a different joint count won't fit."),
            ("Replace in archive: custom animations", "Vanilla code loads its files by name or number, so each of yours must have the name of the vanilla file it replaces. One with no vanilla file of that name is never loaded."),
        ],
    ),
    (
        "Archive folder",
        &[
            ("bmdr (normal)", "Most models."),
            ("bmwr (warp-in prop)", "The game adds a warp-in effect to every material when it loads these: each material needs under 4 TEV stages and texture coordinate sets, and texture slot 3 empty, or it can crash."),
        ],
    ),
    (
        "Material map",
        &[("Save material map…", "A JSON file for your actor code: each material's number, name, meshes (and Blender object) and textures, every texture's number, and every file's number in the archive (the number dComIfG_getObjectRes takes). Mesh names are Cubify's: the game file has none.")],
    ),
    (
        "Dusk builder",
        &[
            ("What kind of mod is this?", "Only suggests a path for each file, where Dusklight looks for that kind. Change or clear the path; Cubify won't put the suggestion back."),
            ("Add from Cubify…", "Anything open in Cubify: imported or edited models and the files inside open archives. Add files… and Add folder… take anything from your PC."),
            ("…is ticked but no files are that kind", "Just a note: nothing in the mod uses that kind."),
            ("Still errors", "Only things that would make a broken .dusk: no mod ID, a path with .. or :, a file listed twice, a file that no longer exists, an icon or banner over 16 MB."),
        ],
    ),
];
