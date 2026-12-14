use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use eframe::egui;
use serde_json::{json, Map, Value};

use crate::duskkind::{self, Kind};

pub const ICON_PATH: &str = "res/icon.png";
pub const BANNER_PATH: &str = "res/banner.png";
pub const MAX_IMAGE: usize = 16 * 1024 * 1024;

#[derive(Clone)]
pub enum Source {
    File(PathBuf),
    Bytes(std::sync::Arc<Vec<u8>>),
}

impl Source {
    pub fn read(&self) -> Result<Vec<u8>, String> {
        match self {
            Source::File(p) => std::fs::read(p).map_err(|e| format!("{}: {e}", p.display())),
            Source::Bytes(b) => Ok(b.as_ref().clone()),
        }
    }
    pub fn label(&self) -> String {
        match self {
            Source::File(p) => p.display().to_string(),
            Source::Bytes(b) => format!("(from the opened .dusk, {})", size_text(b.len() as u64)),
        }
    }
    fn size(&self) -> Option<u64> {
        match self {
            Source::File(p) => std::fs::metadata(p).ok().map(|m| m.len()),
            Source::Bytes(b) => Some(b.len() as u64),
        }
    }
}

#[derive(Clone)]
pub struct Entry {
    pub dest: String,
    pub source: Source,
    pub kind: Option<Kind>,
    /// The path was typed or cleared by hand (or set by Cubify for a known place): ticking kinds leaves it alone.
    pub custom: bool,
}

impl Entry {
    pub fn new(dest: String, source: Source) -> Entry {
        let kind = duskkind::of_dest(&dest);
        Entry { dest, source, kind, custom: false }
    }
    pub fn file_name(&self) -> String {
        match &self.source {
            Source::File(p) => p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(),
            Source::Bytes(_) => self.dest.rsplit('/').next().unwrap_or(&self.dest).to_string(),
        }
    }
    fn disk_path(&self) -> PathBuf {
        match &self.source {
            Source::File(p) => p.clone(),
            Source::Bytes(_) => PathBuf::from(self.file_name()),
        }
    }
    pub fn set_kind(&mut self, k: Kind) {
        self.kind = Some(k);
        self.dest = duskkind::dest(k, &self.disk_path());
        self.custom = false;
    }
}

#[derive(Clone)]
pub struct Image {
    pub source: Source,
    pub width: u32,
    pub height: u32,
    pub bytes: usize,
    pub rgba: Vec<u8>,
}

#[derive(Clone, Default)]
pub struct Project {
    pub id: String,
    pub name: String,
    pub version: String,
    pub author: String,
    pub description: String,
    pub icon: Option<Image>,
    pub banner: Option<Image>,
    pub files: Vec<Entry>,
    pub kinds: Vec<Kind>,
    pub extra: Map<String, Value>,
}

pub fn size_text(n: u64) -> String {
    if n >= 1 << 20 {
        format!("{:.1} MB", n as f64 / (1 << 20) as f64)
    } else if n >= 1 << 10 {
        format!("{:.0} KB", n as f64 / 1024.0)
    } else {
        format!("{n} bytes")
    }
}

pub fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && !id.starts_with('.')
        && !id.ends_with('.')
        && !id.contains("..")
        && id.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == '.')
}

pub fn safe_path(p: &str) -> bool {
    !p.is_empty() && !p.contains('\\') && p.split('/').all(|c| !c.is_empty() && c != "." && c != ".." && !c.contains(':') && !c.contains('\0'))
}

pub fn default_dest(path: &Path) -> String {
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let low = name.to_ascii_lowercase();
    if low.ends_with(".arc") || low.ends_with(".szs") {
        let is_stage = low == "stg_00.arc" || (low.len() == 10 && low.starts_with('r') && low.ends_with("_00.arc"));
        if is_stage {
            if let Some(dir) = path.parent().and_then(|d| d.file_name()).map(|d| d.to_string_lossy().into_owned()) {
                return format!("overlay/res/Stage/{dir}/{name}");
            }
        }
        return format!("overlay/res/Object/{name}");
    }
    if low.ends_with(".dll") {
        return "lib/windows-amd64/mod.dll".into();
    }
    if low.ends_with(".so") {
        return "lib/linux-x86_64/mod.so".into();
    }
    if low.ends_with(".png") || low.ends_with(".dds") {
        return format!("textures/{name}");
    }
    format!("overlay/res/{name}")
}

pub fn folder_entries(dir: &Path) -> Vec<Entry> {
    let root_name = dir.file_name().map(|n| n.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
    let prefix = match root_name.as_str() {
        "overlay" | "textures" | "lib" | "res" => root_name.clone(),
        _ => format!("overlay/{}", dir.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()),
    };
    let mut out = Vec::new();
    fn walk(d: &Path, rel: &str, prefix: &str, out: &mut Vec<Entry>) {
        let Ok(rd) = std::fs::read_dir(d) else { return };
        let mut items: Vec<_> = rd.filter_map(|e| e.ok()).collect();
        items.sort_by_key(|e| e.file_name());
        for e in items {
            let name = e.file_name().to_string_lossy().into_owned();
            let p = e.path();
            let r = if rel.is_empty() { name.clone() } else { format!("{rel}/{name}") };
            if p.is_dir() {
                walk(&p, &r, prefix, out);
            } else {
                out.push(Entry::new(format!("{prefix}/{r}"), Source::File(p)));
            }
        }
    }
    walk(dir, "", &prefix, &mut out);
    out
}

pub fn read_image(source: Source) -> Result<Image, String> {
    let bytes = source.read()?;
    if bytes.len() < 8 || &bytes[..8] != b"\x89PNG\r\n\x1a\n" {
        return Err("that file is not a PNG (Dusklight's mod menu reads PNG only)".into());
    }
    let mut dec = png::Decoder::new(std::io::Cursor::new(&bytes));
    dec.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut r = dec.read_info().map_err(|e| e.to_string())?;
    let mut buf = vec![0; r.output_buffer_size().ok_or("png too large")?];
    let info = r.next_frame(&mut buf).map_err(|e| e.to_string())?;
    let ch = match info.color_type {
        png::ColorType::Rgba => 4,
        png::ColorType::Rgb => 3,
        png::ColorType::GrayscaleAlpha => 2,
        png::ColorType::Grayscale => 1,
        _ => return Err("unsupported png colour type".into()),
    };
    let mut rgba = Vec::with_capacity((info.width * info.height * 4) as usize);
    for px in buf[..(info.width * info.height) as usize * ch].chunks(ch) {
        rgba.extend_from_slice(&match ch {
            4 => [px[0], px[1], px[2], px[3]],
            3 => [px[0], px[1], px[2], 255],
            2 => [px[0], px[0], px[0], px[1]],
            _ => [px[0], px[0], px[0], 255],
        });
    }
    Ok(Image { source, width: info.width, height: info.height, bytes: bytes.len(), rgba })
}

pub fn problems(p: &Project) -> (Vec<String>, Vec<String>) {
    let (mut e, mut w) = (Vec::new(), Vec::new());
    if p.id.is_empty() {
        e.push("Mod ID is empty (it is required).".into());
    } else if !valid_id(&p.id) {
        e.push("Mod ID: use lowercase letters, digits and _ with single dots between parts, e.g. com.yourname.my_mod.".into());
    }
    if p.name.trim().is_empty() {
        w.push("No name: Dusklight will show the .dusk file's name.".into());
    }
    if p.version.trim().is_empty() {
        w.push("No version: Dusklight will show \"?\".".into());
    }
    if p.author.trim().is_empty() {
        w.push("No author: Dusklight will show \"unknown\".".into());
    }
    for (what, img) in [("Icon", &p.icon), ("Banner", &p.banner)] {
        match img {
            Some(i) if i.bytes > MAX_IMAGE => e.push(format!("{what} is {} (the limit is 16 MB).", size_text(i.bytes as u64))),
            None => w.push(format!("No {} picture.", what.to_ascii_lowercase())),
            _ => {}
        }
    }
    if let Some(i) = &p.icon {
        if i.width != i.height {
            w.push(format!("Icon is {} x {}; a square picture fits the mod menu's icon best.", i.width, i.height));
        }
    }
    if p.files.is_empty() {
        w.push("No files: the mod would change nothing.".into());
    }
    for &k in &p.kinds {
        if !p.files.iter().any(|f| f.kind == Some(k)) {
            w.push(format!("\"{}\" is ticked but no files are that kind.", k.label()));
        }
    }
    let mut dump_unset = false;
    let reserved = ["mod.json", ICON_PATH, BANNER_PATH];
    let mut seen = std::collections::HashSet::new();
    for f in &p.files {
        if !safe_path(&f.dest) {
            e.push(format!("\"{}\": not a valid path inside the mod (use / between folders, no empty parts, \".\", \"..\" or \":\").", f.dest));
        } else if reserved.iter().any(|r| r.eq_ignore_ascii_case(&f.dest)) {
            e.push(format!("\"{}\" is made by this window; remove that file from the list.", f.dest));
        } else if !seen.insert(f.dest.to_ascii_lowercase()) {
            e.push(format!("\"{}\" is in the list twice.", f.dest));
        }
        let root = f.dest.split('/').next().unwrap_or("");
        if !["overlay", "textures", "lib", "res"].contains(&root) {
            w.push(format!("\"{}\" is outside overlay/, textures/, lib/ and res/: Dusklight won't use it.", f.dest));
        }
        if root == "lib" && f.dest.split('/').count() != 3 {
            w.push(format!("\"{}\": code goes in lib/<platform>/mod.so or mod.dll.", f.dest));
        }
        if f.dest.contains(duskkind::PICK_ARCHIVE) {
            w.push(format!("{}: pick which game archive it goes in (\"Inside archive…\"), or type the path: Dusklight won't find it under {}.", f.file_name(), duskkind::PICK_ARCHIVE));
        } else if f.dest.contains("<stage folder>") {
            w.push(format!("{}: type the stage folder in its path (e.g. F_SP102), or Dusklight won't find it.", f.file_name()));
        }
        match f.kind {
            Some(k) if !p.kinds.contains(&k) => w.push(format!("{} is set as \"{}\", which isn't ticked.", f.file_name(), k.label())),
            _ => {}
        }
        if let Source::File(path) = &f.source {
            if !path.exists() {
                e.push(format!("{} no longer exists.", path.display()));
            }
        }
        // checked against the user's game dump
        let low = f.dest.to_ascii_lowercase();
        if low.starts_with("overlay/res/") {
            let disc = &f.dest["overlay/".len()..];
            if low.ends_with(".arc") || low.ends_with(".szs") {
                match crate::replace::dump_has(disc) {
                    Some(true) => w.push(format!("{}: the game already has {disc}, so this whole archive replaces it. {}", f.file_name(), crate::replace::WHOLE_ARCHIVE_NOTE)),
                    Some(false) => {
                        let name = disc.rsplit('/').next().unwrap_or(disc);
                        if let Some(other) = crate::replace::same_named_in_dump(name) {
                            w.push(format!("{}: the game has an archive with this name at {other}. {}", f.file_name(), crate::replace::WHOLE_ARCHIVE_NOTE));
                        }
                    }
                    None => dump_unset = true,
                }
            } else if f.kind.is_some_and(|k| k.inside_archives()) && !f.dest.contains(duskkind::PICK_ARCHIVE) {
                let parts: Vec<&str> = disc.split('/').collect();
                let mut found = None;
                for k in 2..parts.len() {
                    let cand = format!("{}.arc", parts[..k].join("/"));
                    match crate::replace::dump_has(&cand) {
                        Some(true) => {
                            found = Some(true);
                            break;
                        }
                        Some(false) => found = Some(false),
                        None => {
                            dump_unset = true;
                            break;
                        }
                    }
                }
                if found == Some(false) {
                    w.push(format!("{}: no game archive in your dump matches its path ({}), so it adds a new file rather than replacing one. Pick the archive with \"Inside archive…\" if it should replace one.", f.file_name(), f.dest));
                }
            }
        }
    }
    if dump_unset {
        w.push("Set your game dump folder (Game dump → Set… at the top of this window, or Game dump… in the top bar) so Cubify can check every file's place against the game.".into());
    }
    (e, w)
}

pub fn manifest(p: &Project) -> String {
    let mut m = p.extra.clone();
    m.insert("id".into(), json!(p.id));
    for (k, v) in [("name", &p.name), ("version", &p.version), ("author", &p.author), ("description", &p.description)] {
        if v.trim().is_empty() {
            m.remove(k);
        } else {
            m.insert(k.into(), json!(v.trim()));
        }
    }
    if p.files.iter().any(|f| f.kind == Some(Kind::Scripts)) && !m.contains_key("runtime") {
        m.insert("runtime".into(), json!(duskkind::LUAU_RUNTIME));
    }
    for (k, img, path) in [("icon", &p.icon, ICON_PATH), ("banner", &p.banner, BANNER_PATH)] {
        if img.is_some() {
            m.insert(k.into(), json!(path));
        } else {
            m.remove(k);
        }
    }
    let mut out = Map::new();
    for k in ["id", "name", "version", "author", "description", "icon", "banner", "runtime"] {
        if let Some(v) = m.remove(k) {
            out.insert(k.into(), v);
        }
    }
    out.extend(m);
    serde_json::to_string_pretty(&Value::Object(out)).unwrap_or_default()
}

pub fn build(p: &Project) -> Result<Vec<u8>, String> {
    let (errors, _) = problems(p);
    if let Some(e) = errors.first() {
        return Err(e.clone());
    }
    let mut z = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let opt = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    let put = |z: &mut zip::ZipWriter<std::io::Cursor<Vec<u8>>>, name: &str, data: &[u8]| -> Result<(), String> {
        z.start_file(name, opt).map_err(|e| e.to_string())?;
        z.write_all(data).map_err(|e| e.to_string())
    };
    put(&mut z, "mod.json", manifest(p).as_bytes())?;
    if let Some(i) = &p.icon {
        put(&mut z, ICON_PATH, &i.source.read()?)?;
    }
    if let Some(i) = &p.banner {
        put(&mut z, BANNER_PATH, &i.source.read()?)?;
    }
    for f in &p.files {
        put(&mut z, &f.dest, &f.source.read()?)?;
    }
    Ok(z.finish().map_err(|e| e.to_string())?.into_inner())
}

pub fn import(bytes: &[u8]) -> Result<Project, String> {
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(bytes)).map_err(|e| format!("not a .dusk (zip): {e}"))?;
    let mut files: Vec<(String, Vec<u8>)> = Vec::new();
    for i in 0..z.len() {
        let mut f = z.by_index(i).map_err(|e| e.to_string())?;
        if f.is_dir() {
            continue;
        }
        let mut d = Vec::new();
        f.read_to_end(&mut d).map_err(|e| e.to_string())?;
        files.push((f.name().to_string(), d));
    }
    let n = files.iter().filter(|(n, _)| n == "mod.json").count();
    if n != 1 {
        return Err(format!("a .dusk needs exactly one mod.json; this one has {n}"));
    }
    let man: Value = serde_json::from_slice(&files.iter().find(|(n, _)| n == "mod.json").expect("counted").1).map_err(|e| format!("mod.json: {e}"))?;
    let mut extra = man.as_object().cloned().unwrap_or_default();
    let mut take = |k: &str| extra.remove(k).and_then(|v| v.as_str().map(|s| s.to_string())).unwrap_or_default();
    let (id, name, version, author, description) = (take("id"), take("name"), take("version"), take("author"), take("description"));
    let (icon_p, banner_p) = (take("icon"), take("banner"));
    let icon_path = if icon_p.is_empty() { ICON_PATH.to_string() } else { icon_p };
    let banner_path = if banner_p.is_empty() { BANNER_PATH.to_string() } else { banner_p };
    let mut p = Project { id, name, version, author, description, extra, ..Default::default() };
    for (name, data) in files {
        if name == "mod.json" {
            continue;
        }
        let src = Source::Bytes(std::sync::Arc::new(data));
        if name == icon_path {
            if let Ok(i) = read_image(src.clone()) {
                p.icon = Some(i);
                continue;
            }
        }
        if name == banner_path {
            if let Ok(i) = read_image(src.clone()) {
                p.banner = Some(i);
                continue;
            }
        }
        p.files.push(Entry::new(name, src));
    }
    for f in &p.files {
        if let Some(k) = f.kind {
            if !p.kinds.contains(&k) {
                p.kinds.push(k);
            }
        }
    }
    Ok(p)
}

pub fn inside_archive(f: &mut Entry, arc_path: &Path) -> Result<String, String> {
    let raw = std::fs::read(arc_path).map_err(|e| format!("{}: {e}", arc_path.display()))?;
    let data = cubify_formats::yaz0::decompress_if_needed(&raw).map_err(|e| e.to_string())?;
    let arc = cubify_formats::rarc::read(&data).map_err(|e| format!("{}: {e}", arc_path.display()))?;
    let names: Vec<String> = arc.files.iter().map(|a| a.path.clone()).collect();
    let name = f.file_name();
    let Some(member) = duskkind::find_member(&names, &name) else {
        let ext = name.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase()).unwrap_or_default();
        let same: Vec<&str> = names.iter().filter(|n| n.to_ascii_lowercase().ends_with(&format!(".{ext}"))).map(|n| n.as_str()).take(8).collect();
        let arc_name = arc_path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        return Err(if same.is_empty() {
            format!("{arc_name} has no .{ext} files, so {name} can't replace one there.")
        } else {
            format!("{arc_name} has no file named {name}; rename yours to the one it replaces: {}", same.join(", "))
        });
    };
    let kind = f.kind.unwrap_or(Kind::Models);
    f.dest = duskkind::inside_dest(kind, arc_path, &cubify_formats::rarc::root_name(&arc), member);
    Ok(f.dest.clone())
}

/// Something open in Cubify that can go in the mod.
#[derive(Clone, Debug, PartialEq)]
pub enum Loc {
    /// A file inside an open archive (archive number, file number).
    Arc(usize, usize),
    /// An imported model, as it is now.
    Import(usize),
    /// A model edited in the other tabs.
    Edited(String),
}

#[derive(Default)]
pub struct DuskWindow {
    pub open: bool,
    pub project: Project,
    pub status: String,
    /// What's open in Cubify (filled by the app while this window is open) and the one picked in Add from Cubify….
    pub items: Vec<(String, Loc)>,
    pub picked: Option<Loc>,
    icon_tex: Option<egui::TextureHandle>,
    banner_tex: Option<egui::TextureHandle>,
}

fn texture(ctx: &egui::Context, name: &str, img: &Image) -> egui::TextureHandle {
    let ci = egui::ColorImage::from_rgba_unmultiplied([img.width as usize, img.height as usize], &img.rgba);
    ctx.load_texture(name, ci, egui::TextureOptions::LINEAR)
}

impl DuskWindow {
    /// Adds something from Cubify: its bytes under a path suggested from its kind.
    pub fn add_bytes(&mut self, name: &str, bytes: Vec<u8>) {
        let file = name.replace('\\', "/").rsplit(['/', ':']).next().unwrap_or(name).to_string();
        let mut e = Entry::new(default_dest(Path::new(&file)), Source::Bytes(std::sync::Arc::new(bytes)));
        if let Some(k) = duskkind::pick(&file, &self.project.kinds) {
            let dest = duskkind::dest(k, Path::new(&file));
            e.kind = Some(k);
            e.dest = dest;
        }
        self.status = format!("{file} added from Cubify → {}", e.dest);
        self.project.files.push(e);
    }

    pub fn show(&mut self, ctx: &egui::Context) {
        if !self.open {
            return;
        }
        let mut open = self.open;
        egui::Window::new("Build a Dusklight mod (.dusk)").open(&mut open).default_width(580.0).default_height(760.0).resizable(true).show(ctx, |ui| {
            egui::ScrollArea::vertical().max_height(ctx.screen_rect().height() - 140.0).show(ui, |ui| self.body(ui, ctx));
        });
        self.open = open;
    }

    fn body(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        ui.horizontal(|ui| {
            if ui.button("New").on_hover_text("Start a new, empty mod").clicked() {
                self.project = Project { version: "1.0.0".into(), ..Default::default() };
                self.icon_tex = None;
                self.banner_tex = None;
                self.status.clear();
            }
            if ui.button("Open .dusk…").on_hover_text("Load an existing mod to change it (its code and files are kept)").clicked() {
                if let Some(path) = rfd::FileDialog::new().add_filter("Dusklight mod", &["dusk"]).pick_file() {
                    match std::fs::read(&path).map_err(|e| e.to_string()).and_then(|b| import(&b)) {
                        Ok(p) => {
                            self.project = p;
                            self.icon_tex = None;
                            self.banner_tex = None;
                            self.status = format!("Opened {}", path.display());
                        }
                        Err(e) => self.status = format!("Could not open it: {e}"),
                    }
                }
            }
        });
        ui.separator();
        let p = &mut self.project;
        egui::Grid::new("dusk_fields").num_columns(2).spacing([10.0, 6.0]).show(ui, |ui| {
            ui.label("Mod ID").on_hover_text("Required. Lowercase letters, digits and _, with single dots between parts.");
            let ok = valid_id(&p.id);
            let r = ui.add(egui::TextEdit::singleline(&mut p.id).hint_text("com.yourname.mod_name").desired_width(320.0));
            if !p.id.is_empty() && !ok {
                r.on_hover_text("Lowercase letters, digits and _, with single dots between parts");
            }
            ui.end_row();
            ui.label("Name");
            ui.add(egui::TextEdit::singleline(&mut p.name).hint_text("Shown in the mod menu").desired_width(320.0));
            ui.end_row();
            ui.label("Version");
            ui.add(egui::TextEdit::singleline(&mut p.version).hint_text("1.0.0").desired_width(120.0));
            ui.end_row();
            ui.label("Author");
            ui.add(egui::TextEdit::singleline(&mut p.author).hint_text("Your name").desired_width(320.0));
            ui.end_row();
            ui.label("Description");
            ui.add(egui::TextEdit::multiline(&mut p.description).hint_text("What the mod does").desired_rows(4).desired_width(320.0));
            ui.end_row();
        });
        ui.separator();
        for which in [0, 1] {
            let (label, hint) = if which == 0 { ("Icon", "Square works best. PNG, up to 16 MB.") } else { ("Banner", "A wide picture for the mod's page. PNG, up to 16 MB.") };
            ui.horizontal(|ui| {
                ui.strong(label);
                if ui.button("Choose PNG…").on_hover_text(hint).clicked() {
                    if let Some(path) = rfd::FileDialog::new().add_filter("PNG image", &["png"]).pick_file() {
                        match read_image(Source::File(path)) {
                            Ok(img) => {
                                if which == 0 {
                                    self.project.icon = Some(img);
                                    self.icon_tex = None;
                                } else {
                                    self.project.banner = Some(img);
                                    self.banner_tex = None;
                                }
                            }
                            Err(e) => self.status = e,
                        }
                    }
                }
                let slot = if which == 0 { &mut self.project.icon } else { &mut self.project.banner };
                if slot.is_some() && ui.button("Remove").on_hover_text("Take this picture out of the mod").clicked() {
                    *slot = None;
                }
            });
            let img = if which == 0 { self.project.icon.clone() } else { self.project.banner.clone() };
            if let Some(img) = img {
                let tex = if which == 0 { &mut self.icon_tex } else { &mut self.banner_tex };
                let t = tex.get_or_insert_with(|| texture(ctx, label, &img));
                let max = if which == 0 { egui::vec2(96.0, 96.0) } else { egui::vec2(360.0, 120.0) };
                let s = (max.x / img.width as f32).min(max.y / img.height as f32).min(1.0);
                ui.horizontal(|ui| {
                    ui.image((t.id(), egui::vec2(img.width as f32 * s, img.height as f32 * s)));
                    ui.weak(format!("{} x {}, {}\n{}", img.width, img.height, size_text(img.bytes as u64), img.source.label()));
                });
            }
        }
        ui.separator();
        ui.strong("What kind of mod is this?");
        ui.weak("The kind only fills in a suggested path for where Dusklight looks for that kind of file. Change it or clear it if your mod puts it somewhere else: nothing here stops a file being added.");
        egui::Grid::new("dusk_kinds").num_columns(2).spacing([16.0, 2.0]).show(ui, |ui| {
            for (i, k) in duskkind::ALL.iter().copied().enumerate() {
                let mut on = self.project.kinds.contains(&k);
                if ui.checkbox(&mut on, k.label()).on_hover_text(k.help()).changed() {
                    if on {
                        self.project.kinds.push(k);
                        for f in self.project.files.iter_mut() {
                            if !f.custom && f.kind.is_none_or(|fk| !self.project.kinds.contains(&fk)) && duskkind::pick(&f.file_name(), &self.project.kinds) == Some(k) {
                                f.set_kind(k);
                            }
                        }
                    } else {
                        self.project.kinds.retain(|&x| x != k);
                    }
                }
                if i % 2 == 1 {
                    ui.end_row();
                }
            }
        });
        ui.separator();
        ui.horizontal(|ui| {
            ui.strong("Game dump");
            match crate::replace::dump_folder() {
                Some(p) => ui.label(p.display().to_string()),
                None => ui.colored_label(egui::Color32::from_rgb(230, 180, 70), "not set"),
            };
            if ui.button("Set…").on_hover_text("Your extracted game files (the folder with files/res, or res itself). Every file's place in the mod is checked against it").clicked() {
                if let Some(d) = rfd::FileDialog::new().pick_folder() {
                    self.status = match crate::replace::set_dump_folder(&d) {
                        Ok(r) => format!("Game dump set (res = {})", r.display()),
                        Err(e) => e,
                    };
                }
            }
        });
        ui.separator();
        let can_add = true;
        let add_hint = "";
        ui.horizontal(|ui| {
            ui.strong("Files in the mod");
            if ui.add_enabled(can_add, egui::Button::new("Add files…")).on_hover_text("Add files to the mod (models, archives, textures, sounds, code…)").on_disabled_hover_text(add_hint).clicked() {
                if let Some(paths) = rfd::FileDialog::new().pick_files() {
                    for path in paths {
                        let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                        let low = name.to_ascii_lowercase();
                        if low.ends_with(".arc") || low.ends_with(".szs") {
                            if let Some(game) = crate::replace::same_named_in_dump(&name) {
                                self.status = format!("{name} added, but note: the game already has {game}, so it replaces that whole archive. {}", crate::replace::WHOLE_ARCHIVE_NOTE);
                            }
                        }
                        let mut e = Entry::new(default_dest(&path), Source::File(path));
                        match duskkind::pick(&name, &self.project.kinds) {
                            Some(k) => e.set_kind(k),
                            None => e.kind = None,
                        }
                        self.project.files.push(e);
                    }
                }
            }
            let items = &self.items;
            let mut picked = None;
            ui.add_enabled_ui(!items.is_empty(), |ui| {
                ui.menu_button("Add from Cubify…", |ui| {
                    egui::ScrollArea::vertical().id_salt("dusk_from_cubify").max_height(360.0).show(ui, |ui| {
                        for (label, loc) in items {
                            if ui.button(label).clicked() {
                                picked = Some(loc.clone());
                                ui.close_menu();
                            }
                        }
                    });
                })
                .response
                .on_hover_text("Anything open in Cubify: imported and edited models, and the files inside open archives")
                .on_disabled_hover_text("Nothing is open in Cubify yet");
            });
            if picked.is_some() {
                self.picked = picked;
            }
            if ui.add_enabled(can_add, egui::Button::new("Add folder…")).on_hover_text("Every file in it, keeping its folders (a folder named overlay, textures or lib keeps that name as the root)").on_disabled_hover_text(add_hint).clicked() {
                if let Some(dir) = rfd::FileDialog::new().pick_folder() {
                    self.project.files.extend(folder_entries(&dir));
                }
            }
        });
        ui.weak("Each file's kind picks its place. To change something the game already has, add the single file (a model, an animation, a picture) and pick the game archive it goes in with \"Inside archive…\": only that file is swapped. To change several files in one archive, add each of them.");
        ui.colored_label(egui::Color32::from_rgb(230, 180, 70), format!("⚠ {}", crate::replace::WHOLE_ARCHIVE_NOTE));
        let mut remove = None;
        let mut status = None;
        for (i, f) in self.project.files.iter_mut().enumerate() {
            ui.horizontal(|ui| {
                if ui.small_button("✕").on_hover_text("Remove from the mod").clicked() {
                    remove = Some(i);
                }
                let shown = f.kind.map(|k| k.label()).unwrap_or("Other");
                let mut chosen = f.kind;
                egui::ComboBox::from_id_salt(("dusk_kind", i)).width(170.0).selected_text(shown).show_ui(ui, |ui| {
                    for k in duskkind::ALL {
                        ui.selectable_value(&mut chosen, Some(k), k.label()).on_hover_text(k.help());
                    }
                    ui.selectable_value(&mut chosen, None, "Other (type the path)");
                });
                if chosen != f.kind {
                    match chosen {
                        Some(k) => f.set_kind(k),
                        None => f.kind = None,
                    }
                }
                if ui.add(egui::TextEdit::singleline(&mut f.dest).desired_width(300.0)).on_hover_text("Path inside the .dusk: the suggestion from its kind. Change or clear it as you like").changed() {
                    f.custom = true;
                }
                let name = f.file_name();
                if f.kind.is_some_and(|k| k.inside_archives()) && !name.to_ascii_lowercase().ends_with(".arc") {
                    if ui.small_button("Inside archive…").on_hover_text("Pick the game archive (from your game dump) this file replaces a file in; only that one file is replaced").clicked() {
                        let mut dlg = rfd::FileDialog::new().add_filter("Game archive", &["arc", "szs"]);
                        if let Some(d) = crate::replace::dump_folder().and_then(|d| crate::replace::res_dir(&d)) {
                            dlg = dlg.set_directory(d);
                        }
                        if let Some(arc_path) = dlg.pick_file() {
                            status = Some(match inside_archive(f, &arc_path) {
                                Ok(d) => format!("{name} → {d}"),
                                Err(e) => e,
                            });
                        }
                    }
                }
                let size = f.source.size().map(size_text).unwrap_or_else(|| "missing".into());
                ui.weak(format!("{size}  ←  {}", f.source.label()));
            });
        }
        if let Some(s) = status {
            self.status = s;
        }
        if let Some(i) = remove {
            self.project.files.remove(i);
        }
        ui.separator();
        let (errors, warnings) = problems(&self.project);
        for e in &errors {
            ui.colored_label(egui::Color32::from_rgb(235, 90, 80), format!("✖ {e}"));
        }
        for w in &warnings {
            ui.colored_label(egui::Color32::from_rgb(230, 180, 70), format!("⚠ {w}"));
        }
        ui.collapsing("mod.json that will be written", |ui| {
            ui.monospace(manifest(&self.project));
        });
        ui.horizontal(|ui| {
            let can = errors.is_empty();
            if ui.add_enabled(can, egui::Button::new("Save .dusk…")).clicked() {
                let default = if self.project.name.trim().is_empty() { "mod.dusk".to_string() } else { format!("{}.dusk", self.project.name.trim().replace(['/', '\\', ':'], "_")) };
                if let Some(out) = rfd::FileDialog::new().add_filter("Dusklight mod", &["dusk"]).set_file_name(&default).save_file() {
                    self.status = match build(&self.project).and_then(|b| std::fs::write(&out, &b).map(|_| b.len()).map_err(|e| e.to_string())) {
                        Ok(n) => format!("Saved {} ({})", out.display(), size_text(n as u64)),
                        Err(e) => format!("Not saved: {e}"),
                    };
                }
            }
            if !can {
                ui.weak("Fix the problems in red to save.");
            }
        });
        if !self.status.is_empty() {
            ui.label(&self.status);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Run with CUBIFY_TEST_DUMP set to a dump holding files/res/Object/PsrBar.arc (skipped otherwise).
    #[test]
    fn whole_archives_the_game_has_are_refused() {
        let Some(dump) = crate::replace::dump_folder() else { return };
        let arc = dump.join("files/res/Object/PsrBar.arc");
        if !arc.exists() {
            return;
        }
        let mut p = Project { id: "a.b".into(), kinds: vec![Kind::Models], ..Default::default() };
        p.files.push(Entry::new("overlay/res/Object/PsrBar.arc".into(), Source::File(arc.clone())));
        let (e, w) = problems(&p);
        assert!(e.is_empty(), "a whole archive the game has is only a warning now: {e:?}");
        assert!(w.iter().any(|x| x.contains("already has res/Object/PsrBar.arc") && x.contains("NEW archives")), "{w:?}");
        p.files[0].dest = "overlay/res/Stage/PsrBar.arc".into();
        assert!(problems(&p).1.iter().any(|x| x.contains("archive with this name")));
        p.files[0].dest = "overlay/res/Object/BrandNew.arc".into();
        assert!(problems(&p).0.is_empty(), "{:?}", problems(&p).0);
        p.files[0] = Entry::new("overlay/res/Object/PsrBar/PsrBar/bmdr/psr_barkeep.bmd".into(), Source::Bytes(Default::default()));
        assert!(problems(&p).0.is_empty(), "{:?}", problems(&p).0);
        p.files[0] = Entry::new("overlay/res/Object/NotThere/x/bmdr/a.bmd".into(), Source::Bytes(Default::default()));
        assert!(problems(&p).1.iter().any(|x| x.contains("no game archive")), "{:?}", problems(&p).1);
    }

    #[test]
    fn mod_kinds_place_files() {
        let dir = std::env::temp_dir().join(format!("cubify_dusk_kinds_{}", std::process::id()));
        let res = dir.join("files/res/Object");
        std::fs::create_dir_all(&res).unwrap();
        let arc = cubify_formats::rarc::build("archive", &[("bmdr/al_pend.bmd".into(), vec![1, 2, 3]), ("bck/wait.bck".into(), vec![4])]).unwrap();
        let arc_path = res.join("AlAnm.arc");
        std::fs::write(&arc_path, &arc).unwrap();
        let mine = dir.join("al_pend.bmd");
        std::fs::write(&mine, [9u8]).unwrap();
        let mut e = Entry::new(String::new(), Source::File(mine.clone()));
        e.set_kind(Kind::Models);
        assert!(e.dest.contains(duskkind::PICK_ARCHIVE));
        let mut p = Project { id: "a.b".into(), kinds: vec![Kind::Models], files: vec![e], ..Default::default() };
        assert!(problems(&p).0.is_empty() && problems(&p).1.iter().any(|x| x.contains("pick which game archive")));
        assert_eq!(inside_archive(&mut p.files[0], &arc_path).unwrap(), "overlay/res/Object/AlAnm/archive/bmdr/al_pend.bmd");
        assert!(problems(&p).0.is_empty(), "{:?}", problems(&p).0);
        let other = dir.join("pend2.bmd");
        std::fs::write(&other, [9u8]).unwrap();
        let mut e2 = Entry::new(String::new(), Source::File(other));
        e2.set_kind(Kind::Models);
        assert!(inside_archive(&mut e2, &arc_path).unwrap_err().contains("bmdr/al_pend.bmd"));
        p.files.push(Entry::new("res/main.luau".into(), Source::Bytes(Default::default())));
        assert!(manifest(&p).contains(duskkind::LUAU_RUNTIME));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn nothing_but_broken_paths_blocks() {
        let mut p = Project { id: "a.b".into(), kinds: vec![Kind::Models, Kind::Sound], ..Default::default() };
        let mut e = Entry::new("overlay/res/Object/<pick the archive>/bmdr/x.bmd".into(), Source::Bytes(Default::default()));
        e.kind = Some(Kind::Models);
        p.files.push(e);
        let (errors, warnings) = problems(&p);
        assert!(errors.is_empty(), "{errors:?}");
        assert!(warnings.iter().any(|w| w.contains("\"Sound & music\" is ticked but no files")), "{warnings:?}");
        p.files.push(Entry::new("overlay/../x".into(), Source::Bytes(Default::default())));
        assert!(!problems(&p).0.is_empty());
    }

    #[test]
    fn a_typed_path_is_kept_when_kinds_are_ticked() {
        let mut w = DuskWindow::default();
        w.add_bytes("Kmdl.arc:bmdr/al.bmd", vec![1]);
        assert_eq!(w.project.files[0].kind, Some(Kind::Models));
        w.project.files[0].dest = "overlay/res/Object/Mine/bmdr/al.bmd".into();
        w.project.files[0].custom = true;
        assert_eq!(w.project.files[0].file_name(), "al.bmd");
    }

    #[test]
    fn ids_follow_dusklight() {
        for ok in ["com.example.passer", "a", "a_b.c1", "mod"] {
            assert!(valid_id(ok), "{ok}");
        }
        for bad in ["", ".a", "a.", "a..b", "Com.example", "a-b", "a b", "a/b"] {
            assert!(!valid_id(bad), "{bad}");
        }
    }

    #[test]
    fn paths() {
        assert!(safe_path("overlay/res/Object/A.arc"));
        for bad in ["", "/a", "a//b", "a/./b", "../a", "a/..", "c:/x", "a\\b"] {
            assert!(!safe_path(bad), "{bad}");
        }
        assert_eq!(default_dest(Path::new("/x/PsrTent.arc")), "overlay/res/Object/PsrTent.arc");
        assert_eq!(default_dest(Path::new("/x/F_SP103/R00_00.arc")), "overlay/res/Stage/F_SP103/R00_00.arc");
        assert_eq!(default_dest(Path::new("/x/mod.dll")), "lib/windows-amd64/mod.dll");
    }

    fn png_bytes(w: u32, h: u32) -> Vec<u8> {
        let mut out = Vec::new();
        {
            let mut e = png::Encoder::new(&mut out, w, h);
            e.set_color(png::ColorType::Rgba);
            e.set_depth(png::BitDepth::Eight);
            let mut wr = e.write_header().unwrap();
            wr.write_image_data(&vec![128u8; (w * h * 4) as usize]).unwrap();
        }
        out
    }

    #[test]
    fn builds_a_package_dusklight_accepts_and_reopens_it() {
        let icon = read_image(Source::Bytes(std::sync::Arc::new(png_bytes(64, 64)))).unwrap();
        let mut extra = Map::new();
        extra.insert("runtime".into(), json!("dev.example.lua@1"));
        let p = Project {
            id: "com.example.test_mod".into(),
            name: "Test Mod".into(),
            version: "1.2.0".into(),
            author: "Example".into(),
            description: "Line one\nLine two".into(),
            icon: Some(icon),
            banner: None,
            kinds: vec![Kind::Models],
            files: vec![Entry::new("overlay/res/Object/Thing.arc".into(), Source::Bytes(std::sync::Arc::new(b"RARC....".to_vec())))],
            extra,
        };
        let bytes = build(&p).unwrap();
        let mut z = zip::ZipArchive::new(std::io::Cursor::new(&bytes)).unwrap();
        let names: Vec<String> = (0..z.len()).map(|i| z.by_index(i).unwrap().name().to_string()).collect();
        assert_eq!(names.iter().filter(|n| *n == "mod.json").count(), 1);
        assert!(names.contains(&ICON_PATH.to_string()) && names.contains(&"overlay/res/Object/Thing.arc".to_string()));
        let mut s = String::new();
        z.by_name("mod.json").unwrap().read_to_string(&mut s).unwrap();
        let m: Value = serde_json::from_str(&s).unwrap();
        assert_eq!(m["id"], "com.example.test_mod");
        assert_eq!(m["icon"], ICON_PATH);
        assert_eq!(m["runtime"], "dev.example.lua@1");
        assert!(m.get("banner").is_none());
        let q = import(&bytes).unwrap();
        assert_eq!(q.id, p.id);
        assert_eq!(q.description, p.description);
        assert!(q.icon.is_some());
        assert_eq!(q.files.len(), 1);
        assert_eq!(q.extra.get("runtime"), Some(&json!("dev.example.lua@1")));
    }

    #[test]
    fn refuses_bad_packages() {
        let mut p = Project { id: "Bad ID".into(), ..Default::default() };
        assert!(build(&p).is_err());
        p.id = "ok.id".into();
        p.files.push(Entry::new("mod.json".into(), Source::Bytes(Default::default())));
        assert!(build(&p).is_err());
        p.files[0].dest = "overlay/../x".into();
        assert!(build(&p).is_err());
        p.files[0].dest = "overlay/x".into();
        assert!(build(&p).is_ok());
    }
}

#[cfg(test)]
mod real_file {
    #[test]
    fn reopens_a_real_dusk() {
        let Ok(path) = std::env::var("DUSK_SAMPLE") else { return };
        let bytes = std::fs::read(&path).unwrap();
        let p = super::import(&bytes).unwrap();
        println!("id {} name {} version {} author {} files {}", p.id, p.name, p.version, p.author, p.files.len());
        for f in &p.files {
            println!("  {}", f.dest);
        }
        println!("kept keys: {:?}", p.extra.keys().collect::<Vec<_>>());
        let out = super::build(&p).unwrap();
        let q = super::import(&out).unwrap();
        assert_eq!(q.files.len(), p.files.len());
        for (a, b) in p.files.iter().zip(&q.files) {
            assert_eq!(a.dest, b.dest);
            assert_eq!(a.source.read().unwrap(), b.source.read().unwrap());
        }
        println!("rebuilt: {} bytes (original {})", out.len(), bytes.len());
    }
}
