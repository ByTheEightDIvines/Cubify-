//! The web viewer: Cubify's View tab in a browser page (built by tools/web/build.sh, page in tools/web/page/).
//!
//! It is the same program: the same readers, the same drawing. What a page can't do is left out: there is no disk, so
//! nothing is saved and nothing is edited, and files come in from the page (its file picker, a drop, or the demo models)
//! as bytes. They stay in the visitor's browser: the viewer never sends anything anywhere.
use std::cell::RefCell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

use eframe::egui;
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;

use crate::{theme, App, Tab};

#[wasm_bindgen]
extern "C" {
    // the page's side (tools/web/page/viewer.js)
    #[wasm_bindgen(js_namespace = cubifyPage, js_name = pickFiles)]
    fn page_pick_files();
    #[wasm_bindgen(js_namespace = cubifyPage, js_name = pickFolder)]
    fn page_pick_folder();
    #[wasm_bindgen(js_namespace = cubifyPage, js_name = openDemo)]
    fn page_open_demo(k: usize);
    #[wasm_bindgen(js_namespace = cubifyPage, js_name = download)]
    fn page_download();
    #[wasm_bindgen(js_namespace = cubifyPage, js_name = crashed)]
    fn page_crashed(why: &str);
}

struct Batch {
    files: Vec<(String, Vec<u8>)>,
    /// Close what's open first (a demo model takes the place of the last one).
    fresh: bool,
}

#[derive(Default)]
struct Page {
    inbox: Vec<Batch>,
    demos: Vec<String>,
    ctx: Option<egui::Context>,
    /// The files that came in with the one being opened: an .obj finds its .mtl and pictures here.
    beside: HashMap<String, Vec<u8>>,
    /// Hours that pass in a second while the animations play (0 = time stands still).
    day: f32,
}

thread_local! {
    static PAGE: RefCell<Page> = RefCell::default();
}

/// Starts the viewer on the page's canvas.
#[wasm_bindgen]
pub async fn start(canvas: String, demos: Vec<String>) -> Result<(), JsValue> {
    std::panic::set_hook(Box::new(|p| {
        console_error_panic_hook::hook(p);
        page_crashed(&p.to_string());
    }));
    let canvas = web_sys::window()
        .and_then(|w| w.document())
        .and_then(|d| d.get_element_by_id(&canvas))
        .and_then(|e| e.dyn_into::<web_sys::HtmlCanvasElement>().ok())
        .ok_or("the page has no such canvas")?;
    PAGE.with_borrow_mut(|p| p.demos = demos);
    let mut options = eframe::WebOptions::default();
    if let eframe::egui_wgpu::WgpuSetup::CreateNew(c) = &mut options.wgpu_options.wgpu_setup {
        // everything the browser's graphics can do: the game's materials pass more between their two shaders than the
        // smallest WebGL is sure to have
        c.device_descriptor = std::sync::Arc::new(|adapter| wgpu::DeviceDescriptor {
            label: Some("cubify"),
            required_features: Default::default(),
            required_limits: if adapter.get_info().backend == wgpu::Backend::Gl { adapter.limits() } else { wgpu::Limits { max_texture_dimension_2d: 8192, ..Default::default() } },
            memory_hints: Default::default(),
        });
    }
    eframe::WebRunner::new()
        .start(
            canvas,
            options,
            Box::new(|cc| {
                PAGE.with_borrow_mut(|p| p.ctx = Some(cc.egui_ctx.clone()));
                let mut app = App::default();
                app.create.hide_coords = true;
                Ok(Box::new(app))
            }),
        )
        .await
}

/// Opens files the visitor chose (names may carry folders: "F_SP103/STG_00.arc").
#[wasm_bindgen]
pub fn open_files(names: Vec<String>, contents: Vec<js_sys::Uint8Array>, fresh: bool) {
    let files = names.into_iter().zip(contents.iter().map(|a| a.to_vec())).collect();
    PAGE.with_borrow_mut(|p| {
        p.inbox.push(Batch { files, fresh });
        if let Some(c) = &p.ctx {
            c.request_repaint();
        }
    });
}

/// Small settings (the theme) in the browser's own storage. It can be switched off: then they just aren't kept.
pub fn remember(key: &str, value: &str) {
    if let Some(s) = web_sys::window().and_then(|w| w.local_storage().ok().flatten()) {
        let _ = s.set_item(&format!("cubify_{key}"), value);
    }
}

pub fn recall(key: &str) -> Option<String> {
    web_sys::window()?.local_storage().ok()??.get_item(&format!("cubify_{key}")).ok()?
}

fn base(p: &Path) -> String {
    p.file_name().map(|n| n.to_string_lossy().to_ascii_lowercase()).unwrap_or_default()
}

/// What `std::fs::read` is on a PC: a file that came in together with the one being opened, by its name.
pub fn read_beside(p: &Path) -> Option<Vec<u8>> {
    PAGE.with_borrow(|g| g.beside.get(&base(p)).cloned())
}

/// Opens what the page handed over since the last frame.
pub fn tick(app: &mut App, ctx: &egui::Context) {
    let batches = PAGE.with_borrow_mut(|p| std::mem::take(&mut p.inbox));
    for mut b in batches {
        if b.fresh {
            app.close_all();
            app.imports.clear();
            app.log.clear();
        }
        // an example scene says where to stand and at what hour
        let view = b.files.iter().position(|(n, _)| n.ends_with("view.json")).map(|k| b.files.remove(k).1).and_then(|d| serde_json::from_slice::<serde_json::Value>(&d).ok());
        b.files.retain(|(n, _)| !n.is_empty());
        // the stage first, then its rooms, then the rest by name
        b.files.sort_by_key(|(n, _)| (!n.to_ascii_lowercase().contains("stg"), n.clone()));
        let first = app.files.is_empty() && app.view.as_ref().is_none_or(|v| v.models.is_empty());
        let wanted: Vec<bool> = b.files.iter().map(|(n, _)| crate::is_wanted(&crate::file_name(Path::new(n)))).collect();
        let any = wanted.iter().any(|w| *w);
        PAGE.with_borrow_mut(|p| p.beside = b.files.iter().filter(|(n, _)| !crate::is_archive(n)).map(|(n, d)| (base(Path::new(n)), d.clone())).collect());
        for ((name, data), wanted) in b.files.into_iter().zip(wanted) {
            // a picture or .mtl next to a model isn't opened by itself
            if wanted || !any {
                app.open_bytes(&PathBuf::from(name), data);
            }
        }
        PAGE.with_borrow_mut(|p| p.beside.clear());
        if first {
            app.frame_next = true;
        }
        if b.fresh {
            app.create.hide_grid = view.is_some();
        }
        let num = |k: &str| view.as_ref().and_then(|v| v.get(k)?.as_f64()).map(|x| x as f32);
        let spot = |k: &str| view.as_ref().and_then(|v| v.get(k)?.as_array().map(|a| std::array::from_fn::<f32, 3, _>(|i| a.get(i).and_then(|x| x.as_f64()).unwrap_or(0.0) as f32)));
        PAGE.with_borrow_mut(|p| p.day = num("hours_per_second").unwrap_or(0.0));
        if let Some(h) = num("hour") {
            app.env.hour = h;
        }
        if let (Some(eye), Some(at)) = (spot("eye"), spot("look_at")) {
            app.camera.look(eye, at);
            app.frame_next = false;
        }
        // what a visitor needs to know; the converter's own notes stay in the log
        if let Some(n) = (!app.pending.is_empty()).then(|| app.pending.iter().map(|p| p.0.rsplit(['/', ':']).next().unwrap_or(&p.0).to_string()).collect::<Vec<_>>()) {
            app.status = format!("{}. Drag to look around, wheel to zoom.", if n.len() == 1 { n[0].clone() } else { format!("{} models", n.len()) });
        } else if let Some(l) = app.log.iter().rev().find(|l| l.contains("could not") || l.contains("not an archive")) {
            app.status = l.clone();
        }
        ctx.request_repaint();
    }
}

/// The day goes by (and rain, wind and sky with it).
pub fn time_passes(app: &mut App, dt: f32) {
    app.env.hour = (app.env.hour + PAGE.with_borrow(|p| p.day) * dt).rem_euclid(24.0);
    app.wsim.due += dt * 30.0;
}

pub fn time_switch(ui: &mut egui::Ui) {
    let mut on = PAGE.with_borrow(|p| p.day > 0.0);
    if ui.checkbox(&mut on, "Time passes").on_hover_text("Let the day go by while the animations play: morning, noon, sunset, night").changed() {
        PAGE.with_borrow_mut(|p| p.day = if on { 0.25 } else { 0.0 });
    }
}

/// Two fingers on a touch screen: pinch to zoom, move to pan. True while they're down (one finger orbits).
pub fn touch(app: &mut App, ctx: &egui::Context) -> bool {
    let Some(t) = ctx.input(|i| i.multi_touch()) else { return false };
    if t.zoom_delta > 0.0 {
        app.camera.distance = (app.camera.distance / t.zoom_delta).clamp(0.01, 1.0e7);
    }
    app.camera.pan(t.translation_delta.x, t.translation_delta.y);
    true
}

fn small(ctx: &egui::Context) -> bool {
    ctx.screen_rect().width() < 900.0
}

/// Too narrow for side panels and extras: just the model and what opens another.
pub fn phone(ctx: &egui::Context) -> bool {
    ctx.screen_rect().width() < 640.0
}

/// The bars at the top, in place of the program's own.
pub fn bars(app: &mut App, ctx: &egui::Context) {
    let th = app.themes.theme().clone();
    let id = egui::Id::new("web_first_frame");
    if ctx.data_mut(|d| !std::mem::replace(d.get_temp_mut_or(id, false), true)) {
        // a small embed or a phone starts with just the model
        app.hide_panels = small(ctx);
        if ctx.screen_rect().width() < 600.0 {
            ctx.set_zoom_factor(0.8);
        }
    }
    egui::TopBottomPanel::top("menu").frame(theme::panel_frame(&th)).show(ctx, |ui| {
        ui.horizontal_wrapped(|ui| {
            if let Some(tex) = app.themes.logo(ctx) {
                let h = ui.text_style_height(&egui::TextStyle::Button) + 8.0;
                ui.image((tex.id(), egui::vec2(h, h)));
            }
            let demos = PAGE.with_borrow(|p| p.demos.clone());
            if !demos.is_empty() {
                egui::ComboBox::from_id_salt("demos").selected_text(if small(ctx) { "Examples" } else { "Example models" }).show_ui(ui, |ui| {
                    for (k, name) in demos.iter().enumerate() {
                        if ui.selectable_label(false, name).clicked() {
                            page_open_demo(k);
                        }
                    }
                });
            }
            if theme::button(ui, &th, if small(ctx) { "Open…" } else { "Open your own…" }, "Open models from your device (.arc .bmd .bdl .glb .gltf .obj .dae .ply). They stay in your browser: nothing is uploaded", false, true).clicked() {
                page_pick_files();
            }
            if !small(ctx) && theme::button(ui, &th, "Open folder…", "Open a whole stage folder: STG_00.arc and its R??_00.arc rooms. Nothing is uploaded", false, true).clicked() {
                page_pick_folder();
            }
            if theme::button(ui, &th, "Frame", "Point the camera at everything shown (key: F)", false, true).clicked() {
                app.frame_next = true;
            }
            if !phone(ctx) && theme::button(ui, &th, "⛶ Big view", "Hide or show the side panels", app.hide_panels, true).clicked() {
                app.hide_panels = !app.hide_panels;
            }
            let how = egui::Id::new("web_controls");
            let mut open = ctx.data_mut(|d| *d.get_temp_mut_or(how, false));
            if theme::button(ui, &th, "Controls", "How to move around", open, true).clicked() {
                open = !open;
            }
            egui::Window::new("Controls").open(&mut open).resizable(false).collapsible(false).show(ctx, controls);
            ctx.data_mut(|d| d.insert_temp(how, open));
            if !phone(ctx) {
                app.themes.picker(ui);
            }
            if theme::button(ui, &th, "Get Cubify", "Download the full program: edit, paint, rig, export and build mods", true, true).clicked() {
                page_download();
            }
        });
    });
    if !small(ctx) {
        egui::TopBottomPanel::top("tabs").frame(theme::panel_frame(&th)).show(ctx, |ui| {
            ui.horizontal(|ui| {
                for tab in Tab::ALL {
                    let here = tab == Tab::View;
                    let help = if here { "Look around the model".to_string() } else { format!("{}\n\nIn the full program: Get Cubify", tab.help()) };
                    theme::button_icon(ui, &th, Some(tab.icon()), tab.label(), &help, here, here);
                }
                if let Some(v) = app.view.as_mut() {
                    ui.separator();
                    ui.label("Ambient");
                    ui.add(egui::Slider::new(&mut v.ambient, 0.0..=1.0)).on_hover_text("Light for lit materials when no stage is loaded. 1 = texture colour only");
                }
            });
        });
    }
}

fn controls(ui: &mut egui::Ui) {
    egui::Grid::new("web_controls_grid").num_columns(2).spacing([18.0, 6.0]).show(ui, |ui| {
        for (k, what) in [
            ("Left-drag / one finger", "Turn around the model"),
            ("Right-drag / two fingers", "Move sideways"),
            ("Wheel / pinch", "Zoom"),
            ("W A S D, Q / E", "Fly (Shift: faster)"),
            ("F", "Frame everything"),
            ("Click", "Pick a piece: its material and textures show on the right"),
            ("Double-click", "Turn around that spot"),
        ] {
            ui.strong(k);
            ui.label(what);
            ui.end_row();
        }
    });
}
