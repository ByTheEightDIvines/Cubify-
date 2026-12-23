#[cfg(target_arch = "wasm32")]
extern crate rfd_web as rfd;

mod console;
mod gpt;
mod mcp;
mod shape;
mod shapex;
mod uvtab;
mod painttab;
mod projtab;
mod sculpttab;
mod rigtab;
mod scenery;
mod linkrig;
mod stand;
mod theme;
mod icons;
mod importer;
mod help;
mod numpad;
mod icons_list;
mod themewin;
mod anim;
mod bloom;
mod build;
mod camera;
mod coledit;
mod dzexport;
mod crashlog;
mod replace;
mod editor;
mod create;
mod grid;
mod newarc;
mod uictl;
mod colview;
mod commands;
mod dusk;
mod duskkind;
mod env;
mod export;
mod fx;
mod guide;
mod gui;
mod image;
mod link;
mod marks;
mod place;
mod sky;
mod viewport;
mod weather;
#[cfg(target_arch = "wasm32")]
mod web;

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use cubify_formats::{bmd, gxtex, rarc, yaz0};
use eframe::egui;

use camera::Camera;
use viewport::Viewport;

/// The web viewer (web.rs): looking only, no editing and nothing that needs a disk.
pub const WEB: bool = cfg!(target_arch = "wasm32");

/// A page starts the web viewer itself: web::start.
#[cfg(target_arch = "wasm32")]
fn main() {}

/// Reads a file that lies next to an opened model (a .mtl, a picture).
pub fn read_beside(path: &Path) -> Option<Vec<u8>> {
    #[cfg(target_arch = "wasm32")]
    return web::read_beside(path);
    #[cfg(not(target_arch = "wasm32"))]
    std::fs::read(path).ok()
}

#[cfg(not(target_arch = "wasm32"))]
fn main() -> eframe::Result {
    if std::env::args().skip(1).any(|a| a == "--mcp") {
        mcp::serve();
        return Ok(());
    }
    crashlog::install();
    let link = link::Link::open(link::folder()).ok();
    let options = eframe::NativeOptions {
        viewport: {
            let vb = egui::ViewportBuilder::default().with_title("Cubify").with_inner_size([1400.0, 900.0]);
            match themewin::window_icon() {
                Some(icon) => vb.with_icon(std::sync::Arc::new(icon)),
                None => vb,
            }
        },
        renderer: eframe::Renderer::Wgpu,
        ..Default::default()
    };
    eframe::run_native("Cubify", options, Box::new(|_cc| {
        let mut app = App { link, ..Default::default() };
        if let Some(m) = crashlog::last_run() {
            app.say(m);
        }
        Ok(Box::new(app))
    }))
}

struct OpenedFile {
    path: PathBuf,
    entries: Vec<String>,
}

#[derive(Default)]
struct App {
    files: Vec<OpenedFile>,
    status: String,
    log: Vec<String>,
    view: Option<Viewport>,
    camera: Camera,
    pending: Vec<(String, bmd::Bmd, Vec<u8>)>,
    texc: HashMap<String, gxtex::Texture>,
    frame_next: bool,
    link: Option<link::Link>,
    last_snapshot: Option<[u32; 2]>,
    env: env::Env,
    hide_sky: bool,
    no_bloom: bool,
    wsim: sky::Wsim,
    btis: HashMap<String, gxtex::Texture>,
    cols: Vec<weather::Collision>,
    player: anim::Player,
    pending_anims: Vec<(cubify_formats::anim::Anim, Vec<String>)>,
    place_dirty: bool,
    archives: Vec<(String, rarc::Archive)>,
    gui: gui::GuiState,
    shop: Option<cubify_formats::workshop::Workshop>,
    dusk: dusk::DuskWindow,
    themes: themewin::Themes,
    tab: Tab,
    console: console::Console,
    shape: shape::ShapeState,
    uv: uvtab::UvState,
    paint: painttab::PaintState,
    project: projtab::ProjectState,
    sculpt: sculpttab::SculptState,
    rig: rigtab::RigState,
    linkrig: linkrig::LinkRigState,
    stand: stand::StandState,
    hide_panels: bool,
    split: f32,
    edited_models: HashMap<String, Vec<u8>>,
    numpad: numpad::Numpad,
    help: help::HelpState,
    imports: Vec<importer::Imported>,
    pieces: Vec<cubify_formats::scenery::Piece>,
    scen: scenery::ScenUi,
    coledit: coledit::ColEdit,
    uictl: uictl::UiCtl,
    replace: replace::ReplaceUi,
    create: create::CreateState,
}

#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub enum Tab {
    #[default]
    View,
    Shape,
    Sculpt,
    Uv,
    Paint,
    Project,
    Rig,
}

impl Tab {
    pub const ALL: [Tab; 7] = [Tab::View, Tab::Shape, Tab::Sculpt, Tab::Uv, Tab::Paint, Tab::Project, Tab::Rig];
    pub fn label(self) -> &'static str {
        match self {
            Tab::View => "View",
            Tab::Shape => "Shape",
            Tab::Sculpt => "Sculpt",
            Tab::Uv => "UV",
            Tab::Paint => "Paint",
            Tab::Project => "Project",
            Tab::Rig => "Rig",
        }
    }
    pub fn icon(self) -> icons::Icon {
        match self {
            Tab::View => icons::Icon::TabView,
            Tab::Shape => icons::Icon::TabShape,
            Tab::Sculpt => icons::Icon::TabSculpt,
            Tab::Uv => icons::Icon::TabUv,
            Tab::Paint => icons::Icon::TabPaint,
            Tab::Project => icons::Icon::TabProject,
            Tab::Rig => icons::Icon::TabRig,
        }
    }
    pub fn help(self) -> &'static str {
        match self {
            Tab::View => "Look around: open files, time and weather, animations, placements",
            Tab::Shape => "Edit the mesh: select vertices, edges or faces and move, extrude, bevel, cut (like Blender's Edit Mode)",
            Tab::Sculpt => "Push and pull the surface with brushes, like clay (like Blender sculpt or ZBrush)",
            Tab::Uv => "Lay the model's surface flat to decide where its texture goes",
            Tab::Paint => "Paint straight onto the model in layers, like Photoshop or Substance Painter",
            Tab::Project => "Pick a picture, place it in front of the view and Stamp it onto the model",
            Tab::Rig => "Give the model a skeleton and weights so it can move (and the Link auto-rigger)",
        }
    }
}

pub struct FrameEnv {
    pub state: Option<env::EnvState>,
    pub sky: Option<sky::SkyState>,
    pub fx_sky: Vec<fx::FxBatch>,
    pub fx_world: Vec<fx::FxBatch>,
    pub lens_at: usize,
    pub raw: Option<env::EnvState>,
}

impl FrameEnv {
    pub fn look<'a>(&'a self, app_env: &'a env::Env, camera: &'a Camera, show_sky: bool, bloom_on: bool, btis: &'a HashMap<String, gxtex::Texture>, cloud: [f32; 2], kumo: [f32; 4]) -> viewport::Look<'a> {
        viewport::Look {
            camera,
            env: app_env,
            state: self.state.as_ref(),
            show_sky,
            sky: self.sky.as_ref(),
            bloom: self.raw.as_ref().filter(|_| bloom_on).map(bloom::params),
            cloud,
            kumo,
            fx_sky: if show_sky { self.fx_sky.clone() } else { Vec::new() },
            fx_world: if show_sky { self.fx_world.clone() } else { self.fx_world[..self.lens_at.min(self.fx_world.len())].to_vec() },
            btis,
            grid: None,
        }
    }
}

fn frame_env_full(env: &env::Env, cols: &[weather::Collision], wsim: &mut sky::Wsim, view: Option<&Viewport>, camera: &Camera, size: [u32; 2]) -> FrameEnv {
    let (state, k) = frame_env(env, cols, wsim, view, camera, size);
    let fx_sky = match (&k, env.state()) {
        (Some(k), Some(raw)) if env.skyfx => fx::sky_fx(
            k,
            &fx::SkyFxIn {
                eye: camera.eye(),
                at: camera.target,
                view: camera.view(),
                vp: camera.view_proj(size[0].max(1) as f32 / size[1].max(1) as f32),
                size: [size[0].max(1) as f32, size[1].max(1) as f32],
                fov_deg: camera.fovy.to_degrees(),
                hour: env.hour,
                date: env.date,
                stage_name: &env.stage_name,
                moon: raw.moon,
            },
        ),
        _ => Vec::new(),
    };
    let f = |v: [f32; 3]| [v[0] as f64, v[1] as f64, v[2] as f64];
    let frame = wsim.frame;
    let mut fx_world = wsim.weather.draw(
        &env.weather,
        env,
        &weather::DrawIn {
            eye: f(camera.eye()),
            at: f(camera.target),
            view: camera.view(),
            fov_deg: camera.fovy.to_degrees() as f64,
            frame,
            twilight: env.twilight,
            pal: state.as_ref().map(|s| &s.p),
            hour: env.hour as f64,
        },
    );
    let lens_at = fx_world.len();
    if let (Some(k), true) = (&k, env.lens) {
        fx_world.extend(fx::lens_flare(k, wsim.rot1, wsim.rot2, camera.eye(), camera.target, &camera.view()));
    }
    FrameEnv { state, sky: k, fx_sky, fx_world, lens_at, raw: env.state().map(|r| env.senses_env(&r)) }
}

fn frame_env(env: &env::Env, cols: &[weather::Collision], wsim: &mut sky::Wsim, view: Option<&Viewport>, camera: &Camera, size: [u32; 2]) -> (Option<env::EnvState>, Option<sky::SkyState>) {
    let Some(raw) = env.state() else { return (None, None) };
    let eye = camera.eye();
    let at = camera.target;
    let (w, h) = (size[0].max(1) as f32, size[1].max(1) as f32);
    let r = |v: [f32; 3]| [v[0].round() as i64, v[1].round() as i64, v[2].round() as i64];
    let key = format!(
        "{:?}{:?}{}{}{}{}{}{}{}{}x{}{}{:?}{}{}",
        r(eye), r(at), env.stage_name, env.room, env.layer, env.hour, env.pat, env.twilight,
        view.map_or(0, |v| v.models.len()), size[0], size[1], camera.fovy, env.weather, env.lens, cols.len()
    );
    // The web viewer lets the weather and sky run on while time passes and the camera moves; the program works each
    // still picture out afresh, so the same view always gives the same picture.
    let place = format!("{}{}{}{}{}{:?}{}", env.stage_name, env.room, env.layer, env.pat, env.twilight, env.weather, view.map_or(0, |v| v.models.len()));
    let runs_on = WEB && !wsim.key.is_empty() && wsim.place == place;
    let steps = if runs_on { (wsim.due as usize).min(4) } else if key != wsim.key { sky::WARM } else { 0 };
    if steps > 0 {
        if runs_on {
            wsim.key = key;
            wsim.due = 0.0;
        } else {
            *wsim = sky::Wsim { key, place, ..Default::default() };
        }
        let vp = camera.view_proj(w / h);
        let f = |v: [f32; 3]| [v[0] as f64, v[1] as f64, v[2] as f64];
        let roofs = weather::roofs(cols, &env.weather, &env.stage_name, env.room, f(eye), f(at));
        let world = sky::World {
            at, env, cols, roofs: &roofs,
            eye, vp, size: [w, h], hour: env.hour, stage_name: &env.stage_name, twilight: env.twilight,
            pat: env.pat, stage_type: env.stage_type(), stag_arg0: env.stag_arg0(), lens: env.lens,
            rain: env.weather.rain, snow: env.weather.snow,
        };
        let mut cache: std::collections::HashMap<(i32, i32), bool> = std::collections::HashMap::new();
        let mut occ = |x: f32, y: f32| -> bool {
            *cache.entry((x.round() as i32, y.round() as i32)).or_insert_with(|| {
                let wf = 448.0 * (w / h);
                let min_x = (608.0 - wf) / 2.0;
                let (cx, cy) = ((x - min_x) / wf * w, y / 448.0 * h);
                let (o, d) = camera.ray(cx, cy, w, h);
                view.is_none_or(|v| v.pick(o, d).is_none())
            })
        };
        for _ in 0..steps {
            wsim.step(&world, Some(&raw), &mut occ);
        }
    }
    let k = sky::sky_state(
        &sky::SkyInputs { eye, hour: env.hour, twilight: env.twilight, pat: env.pat, stage_name: &env.stage_name, stag_arg0: env.stag_arg0(), room_vrbox: env.room_vrbox_switch() },
        &raw,
        wsim,
    );
    (Some(sky::glare_env(&env.senses_env(&raw), &wsim.now)), Some(k))
}

fn is_model(name: &str) -> bool {
    let n = name.to_ascii_lowercase();
    n.ends_with(".bmd") || n.ends_with(".bdl")
}

fn is_archive(name: &str) -> bool {
    let n = name.to_ascii_lowercase();
    n.ends_with(".arc") || n.ends_with(".szs") || n.ends_with(".rarc")
}

fn is_wanted(name: &str) -> bool {
    is_model(name) || is_archive(name) || name.to_ascii_lowercase().ends_with(".bti") || cubify_formats::import::is_importable(name)
}

fn file_name(p: &Path) -> String {
    p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}

fn collect(p: &Path, out: &mut Vec<PathBuf>) {
    if p.is_dir() {
        let mut kids: Vec<PathBuf> = std::fs::read_dir(p).map(|r| r.filter_map(|e| e.ok()).map(|e| e.path()).collect()).unwrap_or_default();
        kids.sort();
        for k in kids {
            if k.is_dir() || is_wanted(&file_name(&k)) {
                collect(&k, out);
            }
        }
    } else {
        out.push(p.to_path_buf());
    }
}

fn texc_name(path: &str) -> String {
    let base = path.rsplit(['/', '\\', ':']).next().unwrap_or(path);
    base[..base.len().saturating_sub(4)].to_ascii_lowercase()
}

impl App {
    fn open_paths(&mut self, paths: &[PathBuf]) {
        let mut files = Vec::new();
        for p in paths {
            collect(p, &mut files);
        }
        files.sort_by_key(|p| !file_name(p).to_ascii_lowercase().contains("stg"));
        let first = self.files.is_empty() && self.view.as_ref().is_none_or(|v| v.models.is_empty());
        for f in &files {
            self.open(f);
        }
        if first {
            self.frame_next = true;
        }
    }

    fn open(&mut self, path: &Path) {
        let raw = match std::fs::read(path) {
            Ok(r) => r,
            Err(e) => return self.say(format!("could not open {}: {e}", path.display())),
        };
        self.open_bytes(path, raw);
    }

    fn open_bytes(&mut self, path: &Path, raw: Vec<u8>) {
        let data = match yaz0::decompress_if_needed(&raw) {
            Ok(d) => d,
            Err(e) => return self.say(format!("could not decompress {}: {e}", path.display())),
        };
        let name = file_name(path);
        if let Some(dir) = path.parent().and_then(|d| d.file_name()).map(|d| d.to_string_lossy().to_ascii_uppercase()) {
            let low = name.to_ascii_lowercase();
            let is_stage_arc = low == "stg_00.arc" || (low.len() == 10 && low.starts_with('r') && low.ends_with("_00.arc"));
            let b = dir.as_bytes();
            if is_stage_arc && b.len() > 2 && b[0].is_ascii_alphabetic() && b[1] == b'_' && dir[2..].chars().all(|c| c.is_ascii_alphanumeric()) {
                self.env.stage_name = dir;
            }
        }
        let mut entries = Vec::new();
        let mut models = 0;
        if rarc::is_rarc(&data) {
            if let Err(e) = self.open_archive(&name, &data, &mut entries, &mut models) {
                return self.say(format!("could not read {}: {e}", path.display()));
            }
        } else if is_model(&name) {
            entries.push(name.clone());
            self.read_model(name.clone(), data);
            models += 1;
        } else if name.to_ascii_lowercase().ends_with(".bti") {
            entries.push(name.clone());
            if path.to_string_lossy().to_ascii_lowercase().contains("texc") {
                match gxtex::read_bti(&data, &texc_name(&name)) {
                    Ok(t) => {
                        self.texc.insert(texc_name(&name), t);
                    }
                    Err(e) => self.say(format!("could not read {}: {e}", path.display())),
                }
            }
        } else if cubify_formats::import::is_importable(&name) {
            match importer::open(self, path, &raw) {
                Ok(msg) => {
                    entries.push(name.clone());
                    self.files.push(OpenedFile { path: path.to_path_buf(), entries });
                    return self.say(msg);
                }
                Err(e) => return self.say(format!("could not import {}: {e}", path.display())),
            }
        } else {
            return self.say(format!("{}: not an archive or a model Cubify can draw yet", path.display()));
        }
        self.say(format!("opened {} ({} files, {models} models)", path.display(), entries.len()));
        self.files.push(OpenedFile { path: path.to_path_buf(), entries });
    }

    fn open_archive(&mut self, name: &str, data: &[u8], entries: &mut Vec<String>, models: &mut usize) -> Result<(), String> {
        let arc = rarc::read(data).map_err(|e| e.to_string())?;
        self.place_dirty = true;
        self.archives.push((name.to_string(), arc.clone()));
        for f in &arc.files {
            let low = f.path.to_ascii_lowercase();
            if low.ends_with("stage.dzs") {
                let dz = env::parse_dz(f.data.clone(), &format!("{name}:{}", f.path));
                if let Some(old) = self.env.stage.replace(dz) {
                    self.env.other_dz.push(old);
                }
            } else if low.ends_with(".dzs") {
                self.env.other_dz.push(env::parse_dz(f.data.clone(), &format!("{name}:{}", f.path)));
            } else if low.ends_with(".dzr") {
                let b = name.as_bytes();
                let room = b.windows(6).find(|w| w[0] == b'R' && w[1].is_ascii_digit() && w[2].is_ascii_digit() && w[3] == b'_').map(|w| ((w[1] - b'0') * 10 + (w[2] - b'0')) as usize).unwrap_or(0);
                if let Some(old) = self.env.rooms.insert(room, env::parse_dz(f.data.clone(), &format!("{name}:{}", f.path))) {
                    self.env.other_dz.push(old);
                }
            }
            if low.contains("vrbox_sun") {
                self.env.has_sun = true;
            }
            if low.ends_with(".kcl") {
                self.cols.push(weather::parse_kcl(&f.data, &format!("{name}:{}", f.path)));
                if let Some(c) = self.cols.last() {
                    self.env.collision.add(c);
                }
            } else if low.ends_with(".dzb") {
                self.cols.push(weather::parse_dzb(&f.data, &format!("{name}:{}", f.path)));
                if let Some(c) = self.cols.last() {
                    self.env.collision.add(c);
                }
            }
            if low.ends_with(".bti") {
                if let Ok(t) = gxtex::read_bti(&f.data, &texc_name(&f.path)) {
                    self.btis.insert(texc_name(&f.path), t);
                }
            }
        }
        for f in &arc.files {
            let low = f.path.to_ascii_lowercase();
            if low.ends_with(".bti") && (low.starts_with("texc/") || low.contains("/texc/")) {
                match gxtex::read_bti(&f.data, &texc_name(&f.path)) {
                    Ok(t) => {
                        self.texc.insert(texc_name(&f.path), t);
                    }
                    Err(e) => self.say(format!("{name}:{}: {e}", f.path)),
                }
            }
        }
        for f in &arc.files {
            entries.push(format!("{}  {} B{}", f.path, f.data.len(), if f.compressed { " (Yaz0)" } else { "" }));
            if is_model(&f.path) {
                self.read_model(format!("{name}:{}", f.path), f.data.clone());
                *models += 1;
            } else if anim::is_anim(&f.path) {
                match yaz0::decompress_if_needed(&f.data).map_err(|e| e.to_string()).and_then(|d| cubify_formats::anim::read(&d, &format!("{name}:{}", f.path)).map_err(|e| e.to_string())) {
                    Ok(Some(a)) => {
                        let loaded = self.view.iter().flat_map(|v| v.models.iter().map(|m| m.name.clone()));
                        let bound = loaded.chain(self.pending.iter().map(|p| p.0.clone())).filter(|m| anim::auto_bind(&a.name, m)).collect();
                        self.pending_anims.push((a, bound));
                    }
                    Ok(None) => {}
                    Err(e) => self.say(format!("could not read {name}:{}: {e}", f.path)),
                }
            } else if is_archive(&f.path) && rarc::is_rarc(&f.data) {
                let inner = format!("{name}:{}", f.path);
                if let Err(e) = self.open_archive(&inner, &f.data, entries, models) {
                    self.say(format!("could not read {inner}: {e}"));
                }
            }
        }
        Ok(())
    }

    fn save_archive(&self, name: &str, out: &Path) -> Result<(usize, Vec<String>), String> {
        let (_, arc) = self.archives.iter().find(|(n, _)| n == name).ok_or_else(|| format!("no archive {name}"))?;
        let mut rep = HashMap::new();
        for dz in self.env.all_dz() {
            if let Some(path) = dz.name.strip_prefix(&format!("{name}:")) {
                if dz.dirty && !path.contains(':') {
                    rep.insert(path.to_string(), dz.d.clone());
                }
            }
        }
        let mut lines = Vec::new();
        for (model, bytes) in &self.edited_models {
            if let Some(path) = model.strip_prefix(&format!("{name}:")) {
                if !path.contains(':') {
                    let original = arc.files.iter().find(|f| f.path == path).map(|f| f.data.as_slice());
                    let (fixed, line) = shape::ship(bytes.clone(), original).map_err(|e| format!("{path}: {e}"))?;
                    lines.push(format!("{path}: {line}"));
                    rep.insert(path.to_string(), fixed);
                }
            }
        }
        for (path, bytes) in coledit::changed_files(self, name)? {
            lines.push(format!("{path}: collision written ({} bytes)", bytes.len()));
            rep.insert(path, bytes);
        }
        let bytes = rarc::write(arc, &rep).map_err(|e| e.to_string())?;
        std::fs::write(out, &bytes).map_err(|e| format!("{}: {e}", out.display()))?;
        Ok((rep.len(), lines))
    }

    fn read_model(&mut self, name: String, data: Vec<u8>) {
        match bmd::read(&data, &name) {
            Ok(m) => self.pending.push((name, m, data)),
            Err(e) => self.say(format!("could not read {name}: {e}")),
        }
    }

    fn flush(&mut self, rs: &eframe::egui_wgpu::RenderState) {
        let view = self.view.get_or_insert_with(|| Viewport::new(rs));
        let loaded = !self.pending.is_empty() || !self.pending_anims.is_empty() || self.place_dirty;
        self.place_dirty = false;
        for (name, model, data) in self.pending.drain(..) {
            for w in view.add_model(rs, &name, model, &data, &self.texc) {
                self.log.push(w);
            }
        }
        if loaded {
            self.env.read_placements();
        }
        let mut applied = false;
        let mut scenery = false;
        for (a, bound) in self.pending_anims.drain(..) {
            // the game runs a stage's and a room's texture animations all the time (water, mist, sun, scrolling
            // grass): start those playing as soon as they load, the way the game shows them
            if matches!(a.kind, cubify_formats::anim::Kind::Btk { .. } | cubify_formats::anim::Kind::Brk { .. } | cubify_formats::anim::Kind::Btp { .. })
                && bound.iter().any(|n| n.contains("bmdr/") || n.contains("bmdp/"))
            {
                scenery = true;
            }
            let ai = self.player.list.len();
            for m in &mut view.models {
                if bound.contains(&m.name) {
                    m.playing.push(ai);
                }
            }
            self.player.list.push(a);
            applied = true;
        }
        if scenery && !self.player.playing {
            self.player.playing = true;
            if self.player.speed == 0.0 {
                self.player.speed = 1.0;
            }
        }
        if applied {
            let f = self.player.frame;
            for m in &mut view.models {
                for &ai in &m.playing {
                    anim::apply(&mut m.bmd, &mut m.anim, &self.player.list[ai], f);
                }
            }
        }
        if self.frame_next {
            if let Some((min, max)) = view.bounds() {
                self.camera.frame(min, max);
            }
            self.frame_next = false;
        }
    }

    fn close_all(&mut self) {
        self.files.clear();
        self.texc.clear();
        self.pending.clear();
        self.env = env::Env::default();
        self.btis.clear();
        self.cols.clear();
        self.player = Default::default();
        self.pending_anims.clear();
        self.archives.clear();
        self.coledit = Default::default();
        self.gui.sel = None;
        if let Some(v) = self.view.as_mut() {
            v.models.clear();
        }
        self.status.clear();
    }

    fn set_frame(&mut self, f: f32) {
        self.player.frame = f;
        if let Some(v) = self.view.as_mut() {
            for m in &mut v.models {
                for &ai in &m.playing {
                    anim::apply(&mut m.bmd, &mut m.anim, &self.player.list[ai], f);
                }
            }
        }
    }

    fn export_to(&self, path: &Path, only: Option<&str>) -> Result<Vec<PathBuf>, String> {
        let v = self.view.as_ref().ok_or("nothing is open")?;
        let mut scene = export::Scene::default();
        for m in v.models.iter().filter(|m| m.drawn()) {
            if only.is_some_and(|o| m.name != o && !m.name.to_ascii_lowercase().ends_with(&o.to_ascii_lowercase())) {
                continue;
            }
            export::add_model(&mut scene, &m.name, &m.bmd, &m.file);
        }
        export::write(&scene, path)
    }

    /// What's open in Cubify, for the .dusk window's Add from Cubify….
    fn dusk_items(&mut self) {
        let n = self.archives.iter().map(|(_, a)| a.files.len()).sum::<usize>() + self.imports.len() + self.edited_models.len();
        if self.dusk.items.len() == n {
            return;
        }
        let mut items = Vec::with_capacity(n);
        for (k, imp) in self.imports.iter().enumerate() {
            items.push((format!("Imported: {}", imp.name), dusk::Loc::Import(k)));
        }
        let mut edited: Vec<&String> = self.edited_models.keys().collect();
        edited.sort();
        for name in edited {
            items.push((format!("Edited: {name}"), dusk::Loc::Edited(name.clone())));
        }
        for (ai, (an, a)) in self.archives.iter().enumerate() {
            for (fi, f) in a.files.iter().enumerate() {
                items.push((format!("{an}: {}", f.path), dusk::Loc::Arc(ai, fi)));
            }
        }
        self.dusk.items = items;
    }

    fn dusk_add(&mut self, loc: dusk::Loc) {
        let got = match &loc {
            dusk::Loc::Import(k) if *k < self.imports.len() => importer::current(self, *k).map(|b| (self.imports[*k].name.clone(), b)),
            dusk::Loc::Edited(n) => self.edited_models.get(n).cloned().map(|b| (n.clone(), b)).ok_or_else(|| format!("{n} is no longer open")),
            dusk::Loc::Arc(ai, fi) => self.archives.get(*ai).and_then(|(_, a)| a.files.get(*fi)).map(|f| (f.path.clone(), yaz0::decompress_if_needed(&f.data).unwrap_or_else(|_| f.data.clone()))).ok_or_else(|| "that file is no longer open".to_string()),
            _ => Err("that model is no longer open".to_string()),
        };
        match got {
            Ok((name, bytes)) => self.dusk.add_bytes(&name, bytes),
            Err(e) => self.dusk.status = e,
        }
    }

    fn say(&mut self, s: String) {
        self.status = s.clone();
        self.log.push(s);
    }
}

impl eframe::App for App {
    fn raw_input_hook(&mut self, _ctx: &egui::Context, raw: &mut egui::RawInput) {
        self.uictl.inject(raw);
    }

    fn update(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        self.themes.apply(ctx);
        let th = self.themes.theme().clone();
        if !WEB {
            self.console.keys(ctx);
        }
        self.numpad.poll(ctx);
        if !WEB {
            help::keys(self, ctx);
        }
        #[cfg(target_arch = "wasm32")]
        web::tick(self, ctx);
        let dropped: Vec<PathBuf> = ctx.input(|i| i.raw.dropped_files.iter().filter_map(|f| f.path.clone()).collect());
        if !dropped.is_empty() {
            self.open_paths(&dropped);
        }

        if self.player.playing {
            let dt = ctx.input(|i| i.stable_dt).min(0.1);
            self.set_frame(self.player.frame + dt * 30.0 * self.player.speed.max(0.0));
            let k = 0.7 * 0.5 * 0.0014 * dt * 30.0 * self.player.speed;
            self.player.cloud = self.player.cloud.map(|x| (x + k) - (x + k).floor());
            // d_a_vrbox2: the clouds drift across the view with the wind: tx += cross(-wind, camera forward) * 0.0005 * wind power
            let (wv, wp) = weather::wind_target(&self.env);
            let (e, t) = (self.camera.eye(), self.camera.target);
            let (fx, fz) = (t[0] - e[0], t[2] - e[2]);
            let fl = (fx * fx + fz * fz).sqrt().max(1e-6);
            let cross = (-wv[0] as f32) * (fz / fl) - (-wv[2] as f32) * (fx / fl);
            let step = cross * 0.0005 * wp as f32 * dt * 30.0 * self.player.speed.max(0.0);
            for (i, mul) in [1.0f32, 1.75, 4.4, 2.2].into_iter().enumerate() {
                let v = self.player.kumo[i] + step * mul;
                self.player.kumo[i] = v - v.floor();
            }
            #[cfg(target_arch = "wasm32")]
            web::time_passes(self, dt);
            ctx.request_repaint();
        }
        if let Some(rs) = frame.wgpu_render_state() {
            self.flush(rs);
            shape::refresh(self, rs);
            scenery::run_pending(self, rs);
            coledit::run_pending(self);
            replace::tick(self);
            if let Some(mut link) = self.link.take() {
                uictl::tick(self, ctx, &link);
                if !self.uictl.busy() {
                    if let Some(cmd) = link.poll() {
                        let name = cmd.body.get("cmd").and_then(|c| c.as_str()).unwrap_or("");
                        if uictl::COMMANDS.contains(&name) {
                            if let Some(answer) = uictl::start(self, ctx, &cmd) {
                                link.answer(&cmd.id, &answer);
                            }
                        } else {
                            let answer = commands::run(self, rs, &link, &cmd);
                            link.answer(&cmd.id, &answer);
                        }
                    }
                }
                if let Some(body) = self.console.pending.take() {
                    self.console.count += 1;
                    let cmd = link::Command { id: format!("console_{:05}", self.console.count), body };
                    let answer = commands::run(self, rs, &link, &cmd);
                    let ok = answer.get("ok").and_then(|o| o.as_bool()).unwrap_or(false);
                    let shown = answer.get(if ok { "result" } else { "error" }).cloned().unwrap_or(answer.clone());
                    self.console.print(ok, serde_json::to_string_pretty(&shown).unwrap_or_default());
                    if let Some(imgs) = answer.get("images").and_then(|i| i.as_array()) {
                        for name in imgs.iter().filter_map(|x| x.as_str()) {
                            let p = link.dir.join("out").join(name);
                            self.console.print(true, format!("picture: {}", p.display()));
                            self.console.show_image(ctx, &p);
                        }
                    }
                }
                self.link = Some(link);
                ctx.request_repaint_after(link::POLL);
            }
        }

        #[cfg(target_arch = "wasm32")]
        web::bars(self, ctx);
        #[cfg(not(target_arch = "wasm32"))]
        egui::TopBottomPanel::top("menu").frame(theme::panel_frame(&th)).show(ctx, |ui| {
            ui.horizontal_wrapped(|ui| {
                if theme::button(ui, &th, "Open…", "Open models and archives (.arc .bmd .bdl …)", false, true).clicked() {
                    if let Some(paths) = rfd::FileDialog::new()
                        .add_filter("Models and archives", &["arc", "szs", "rarc", "bmd", "bdl", "obj", "ply", "gltf", "glb", "dae"])
                        .add_filter("All files", &["*"])
                        .pick_files()
                    {
                        self.open_paths(&paths);
                    }
                }
                if theme::button(ui, &th, "Open folder…", "Open a whole stage folder: STG_00.arc and its R??_00.arc rooms", false, true).clicked() {
                    if let Some(dir) = rfd::FileDialog::new().pick_folder() {
                        self.open_paths(&[dir]);
                    }
                }
                if theme::button(ui, &th, "Close all", "Close every opened file and model", false, true).clicked() {
                    self.close_all();
                }
                if theme::button(ui, &th, "Frame", "Point the camera at everything shown (key: F)", false, true).clicked() {
                    self.frame_next = true;
                }
                if let Some(v) = self.view.as_mut() {
                    ui.label("Ambient");
                    ui.add(egui::Slider::new(&mut v.ambient, 0.0..=1.0))
                        .on_hover_text("Light for lit materials when no stage is loaded (stage lighting replaces it). 1 = texture colour only");
                    ui.checkbox(&mut v.shade, "Shade").on_hover_text("Debug: darken faces turned away from the camera");
                }
                ui.separator();
                gui::view_tools(self, ui, ctx);
                if theme::button(ui, &th, "Export…", "Save the shown models as OBJ, glTF/GLB, Collada, PLY or STL", false, true).clicked() {
                    let mut dlg = rfd::FileDialog::new().set_file_name("export.glb");
                    for (label, ext) in export::FORMATS {
                        dlg = dlg.add_filter(label, &[ext]);
                    }
                    if let Some(path) = dlg.save_file() {
                        let msg = match self.export_to(&path, None) {
                            Ok(files) => format!("Exported {} file(s): {}", files.len(), path.display()),
                            Err(e) => format!("Export failed: {e}"),
                        };
                        self.say(msg);
                    }
                }
                if theme::button(ui, &th, "Game dump…", "Set your game dump folder (your extracted game files) and search it for archives and models", false, true).clicked() {
                    self.gui.find_open = true;
                }
                if theme::button(ui, &th, "Build .dusk…", "Package a Dusklight mod: details, pictures and files", false, true).clicked() {
                    if self.dusk.project.version.is_empty() && self.dusk.project.id.is_empty() {
                        self.dusk.project.version = "1.0.0".into();
                    }
                    self.dusk.open = true;
                }
                ui.separator();
                self.themes.picker(ui);
            });
        });

        #[cfg(not(target_arch = "wasm32"))]
        egui::TopBottomPanel::top("tabs").frame(theme::panel_frame(&th)).show(ctx, |ui| {
            ui.horizontal(|ui| {
                if let Some(tex) = self.themes.logo(ctx) {
                    let h = ui.text_style_height(&egui::TextStyle::Button) + 8.0;
                    ui.image((tex.id(), egui::vec2(h, h))).on_hover_text(format!("Cubify  Ver {}", env!("CARGO_PKG_VERSION")));
                }
                for tab in Tab::ALL {
                    if theme::button_icon(ui, &th, Some(tab.icon()), tab.label(), tab.help(), self.tab == tab, true).clicked() {
                        self.tab = tab;
                    }
                }
                ui.separator();
                if theme::button(ui, &th, "⛶ Big view", "Hide the side panels so the view fills the window (Ctrl+Space)", self.hide_panels, true).clicked() {
                    self.hide_panels = !self.hide_panels;
                }
                stand::bar(self, ui);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    help::button(self, ui, &th);
                });
            });
        });
        self.themes.status_bar(ctx, &self.status);

        if ctx.input(|i| i.modifiers.command && i.key_pressed(egui::Key::Space)) {
            self.hide_panels = !self.hide_panels;
        }
        egui::SidePanel::left("files").default_width(260.0).width_range(140.0..=600.0).resizable(true).frame(theme::panel_frame(&th)).show_animated(ctx, !self.hide_panels, |ui| {
            self.themes.paint_pattern(ui);
            egui::ScrollArea::vertical().show(ui, |ui| {
                if let Some(v) = self.view.as_mut() {
                    theme::title_bar(ui, &th, "Models");
                    for m in &mut v.models {
                        if m.sky {
                            ui.checkbox(&mut m.visible, format!("{}  (sky)", m.name)).on_hover_text("Show or hide this sky model");
                        } else {
                            ui.checkbox(&mut m.visible, format!("{}  ({} tris)", m.name, m.triangles)).on_hover_text("Show or hide this model");
                        }
                    }
                    ui.separator();
                }
                theme::title_bar(ui, &th, "Files");
                for f in &self.files {
                    egui::CollapsingHeader::new(file_name(&f.path)).id_salt(&f.path).default_open(false).show(ui, |ui| {
                        for e in &f.entries {
                            ui.label(e);
                        }
                    });
                }
                if !self.log.is_empty() {
                    ui.separator();
                    egui::CollapsingHeader::new("Log").show(ui, |ui| {
                        for l in &self.log {
                            ui.label(l);
                        }
                    });
                }
            });
        });

        if self.dusk.open {
            self.dusk_items();
        }
        self.dusk.show(ctx);
        if let Some(loc) = self.dusk.picked.take() {
            self.dusk_add(loc);
        }
        replace::find_window(self, ctx);
        help::window(self, ctx);
        self.themes.maker(ctx);
        self.console.window(ctx);
        gui::right_panel(self, ctx);

        egui::CentralPanel::default().frame(egui::Frame::default()).show(ctx, |ui| {
            let mut rect = ui.available_rect_before_wrap();
            self.shape.uv_tab = self.tab == Tab::Uv;
            let paint_tab = self.tab == Tab::Paint;
            if self.shape.uv_tab || paint_tab {
                let k = if self.split <= 0.0 { 0.5 } else { self.split.clamp(0.15, 0.85) };
                let w = (rect.width() * k).round();
                let left = egui::Rect::from_min_size(rect.min, egui::vec2(w, rect.height()));
                let bar = egui::Rect::from_min_max(egui::pos2(left.max.x, rect.min.y), egui::pos2(left.max.x + 6.0, rect.max.y));
                let full = rect;
                rect = egui::Rect::from_min_max(egui::pos2(bar.max.x, rect.min.y), rect.max);
                if paint_tab {
                    painttab::flat_view(self, ctx, ui, left);
                } else {
                    uvtab::view(self, ctx, ui, left);
                }
                let br = ui.interact(bar, ui.id().with("split"), egui::Sense::drag()).on_hover_cursor(egui::CursorIcon::ResizeHorizontal).on_hover_text("Drag to share the space between the flat view and the model");
                if br.dragged() {
                    if let Some(p) = br.interact_pointer_pos() {
                        self.split = ((p.x - full.min.x) / full.width()).clamp(0.15, 0.85);
                    }
                }
                let th = self.themes.theme();
                ui.painter().rect_filled(bar, 0.0, if br.hovered() || br.dragged() { th.accent } else { th.face });
            }
            let response = ui.interact(rect, ui.id().with("view"), egui::Sense::click_and_drag());
            self.uictl.view_rect = Some(rect);
            let proj_tab = self.tab == Tab::Project;
            let sculpt_tab = self.tab == Tab::Sculpt;
            let rig_tab = self.tab == Tab::Rig;
            let shape_tab = self.tab == Tab::Shape || self.tab == Tab::Uv || paint_tab || proj_tab || sculpt_tab || rig_tab;
            linkrig::apply(self);
            stand::apply(self);
            if self.frame_next && self.stand.actor_cam {
                stand::frame_actor(self);
                self.frame_next = false;
            }
            let stand_click = response.clicked_by(egui::PointerButton::Primary) && self.stand.armed && {
                let m = response.interact_pointer_pos().unwrap_or(rect.center());
                stand::click(self, rect, m)
            };
            let swap = stand::editing_stood(self);
            if swap {
                self.camera = stand::to_model(&self.stand, &self.camera);
            }
            let used = !stand_click && create::view_input(self, ctx, rect, &response);
            if stand_click || used {
            } else if rig_tab {
                rigtab::view_input(self, ctx, rect, &response);
            } else if sculpt_tab {
                sculpttab::view_input(self, ctx, rect, &response);
            } else if proj_tab {
                projtab::view_input(self, ctx, rect, &response);
            } else if paint_tab {
                painttab::view_input(self, ctx, rect, &response);
            } else if shape_tab {
                shape::view_input(self, ctx, rect, &response);
            }
            if !stand_click {
                let digits_free = !(self.tab == Tab::Shape || self.tab == Tab::Uv);
                let acts = self.numpad.actions(ctx, digits_free);
                if self.numpad.apply(&mut self.camera, &acts) {
                    if shape_tab && self.shape.session.is_some() {
                        shape::frame_selection(self);
                    } else {
                        self.frame_next = true;
                    }
                }
            }
            if swap {
                self.camera = stand::to_world(&self.stand, &self.camera);
            }
            if let Some(pos) = response.interact_pointer_pos().filter(|_| !shape_tab && !stand_click && !used) {
                if response.double_clicked() || response.clicked_by(egui::PointerButton::Primary) {
                    let q = pos - rect.min;
                    let (shift, ctrl) = ctx.input(|i| (i.modifiers.shift, i.modifiers.command));
                    if response.double_clicked() || !(coledit::click(self, q.x, q.y, rect.width(), rect.height(), shift, ctrl) || scenery::click(self, q.x, q.y, rect.width(), rect.height())) {
                        gui::click(self, q.x, q.y, rect.width(), rect.height(), response.double_clicked());
                    }
                }
            }
            if !shape_tab && !ctx.wants_keyboard_input() && ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
                gui::clear_pick(self);
                self.env.place_sel = None;
            }
            let d = response.drag_delta();
            #[cfg(target_arch = "wasm32")]
            let used = used || web::touch(self, ctx);
            if shape_tab || used {
            } else if response.dragged_by(egui::PointerButton::Primary) {
                self.camera.orbit(d.x, d.y);
            } else if response.dragged_by(egui::PointerButton::Secondary) || response.dragged_by(egui::PointerButton::Middle) {
                self.camera.pan(d.x, d.y);
            }
            if response.hovered() && !shape_tab {
                let (scroll, rmb) = ctx.input(|i| (i.smooth_scroll_delta.y, i.pointer.secondary_down()));
                if scroll != 0.0 {
                    if rmb {
                        self.camera.scale_fly_speed(scroll);
                        self.say(format!("Fly speed {:.0}", self.camera.fly_speed));
                    } else {
                        self.camera.zoom(scroll);
                    }
                }
            }
            if !ctx.wants_keyboard_input() && !shape_tab {
                let (f, r, u, fast, dt, frame_key) = ctx.input(|i| {
                    let k = |key| if i.key_down(key) { 1.0 } else { 0.0 };
                    (k(egui::Key::W) - k(egui::Key::S), k(egui::Key::D) - k(egui::Key::A), k(egui::Key::E) - k(egui::Key::Q), i.modifiers.shift, i.stable_dt.min(0.1), i.key_pressed(egui::Key::F))
                });
                if f != 0.0 || r != 0.0 || u != 0.0 {
                    self.camera.fly(f, r, u, dt, fast);
                    ctx.request_repaint();
                }
                if frame_key {
                    self.frame_next = true;
                }
            }

            match (self.view.as_mut(), frame.wgpu_render_state()) {
                (Some(view), Some(rs)) if !view.models.is_empty() => {
                    let ppp = ctx.pixels_per_point();
                    let size = [(rect.width() * ppp).round() as u32, (rect.height() * ppp).round() as u32];
                    let fe = frame_env_full(&self.env, &self.cols, &mut self.wsim, Some(view), &self.camera, size);
                    let mut look = fe.look(&self.env, &self.camera, !self.hide_sky, !self.no_bloom, &self.btis, self.player.cloud, self.player.kumo);
                    look.grid = (!self.create.hide_grid).then(|| create::grid_lines(&self.camera));
                    let id = view.render(rs, size, &look);
                    if let Some(path) = self.gui.shot.take() {
                        let px = view.render_image(rs, size, &look);
                        let img = image::Image { w: size[0], h: size[1], px };
                        match img.write_png(&path) {
                            Ok(()) => self.status = format!("Screenshot saved: {}", path.display()),
                            Err(e) => self.status = format!("Screenshot failed: {e}"),
                        }
                    }
                    ui.painter().image(id, rect, egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)), egui::Color32::WHITE);
                    let swap = stand::editing_stood(self) && shape_tab;
                    if swap {
                        self.camera = stand::to_model(&self.stand, &self.camera);
                    }
                    if rig_tab {
                        rigtab::overlay(self, ui, rect);
                    } else if sculpt_tab {
                        sculpttab::overlay(self, ui, rect);
                    } else if proj_tab {
                        projtab::overlay(self, ui, rect);
                    } else if paint_tab {
                        painttab::overlay(self, ui, rect);
                    } else if shape_tab {
                        shape::paint_overlay(self, ui, rect, ctx.input(|i| i.pointer.hover_pos()));
                    }
                    if swap {
                        self.camera = stand::to_world(&self.stand, &self.camera);
                    }
                    create::overlay(self, ui, rect, ctx.input(|i| i.pointer.hover_pos()));
                    if self.stand.armed {
                        ui.painter().text(rect.center_top() + egui::vec2(0.0, 40.0), egui::Align2::CENTER_TOP, "Click where the actor should stand", egui::FontId::proportional(16.0), egui::Color32::from_rgb(255, 230, 80));
                    }
                }
                _ => {
                    self.themes.welcome(ctx, ui, rect);
                }
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn texc_names() {
        assert_eq!(texc_name("texc/Sm_Kusa01.bti"), "sm_kusa01");
        assert_eq!(texc_name("STG_00.arc:dat/texc/a.BTI"), "a");
    }

    #[test]
    fn stage_archive_sorts_first() {
        let mut v = [PathBuf::from("F_SP121/R00_00.arc"), PathBuf::from("F_SP121/STG_00.arc"), PathBuf::from("F_SP121/R06_00.arc")];
        v.sort_by_key(|p| !file_name(p).to_ascii_lowercase().contains("stg"));
        assert_eq!(file_name(&v[0]), "STG_00.arc");
        assert_eq!(file_name(&v[1]), "R00_00.arc");
    }
}
