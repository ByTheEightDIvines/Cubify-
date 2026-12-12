use std::time::{Duration, Instant};

use cubify_mesh::mesh::{self, V3};
use cubify_mesh::sculpt::{self, Brush, Settings};
use eframe::egui::{self, Color32, Pos2, Stroke};

use crate::{painttab, shape, theme, App};
use crate::icons::Icon;

pub struct SculptState {
    pub settings: Settings,
    pub radius_px: f32,
    pub spacing: f32,
    pub mask: Vec<f32>,
    stroke: Option<(sculpt::Stroke, V3, Pos2)>,
    last_push: Option<Instant>,
    pub msg: String,
}

impl Default for SculptState {
    fn default() -> Self {
        Self { settings: Settings { symmetry_x: true, ..Default::default() }, radius_px: 40.0, spacing: 0.15, mask: Vec::new(), stroke: None, last_push: None, msg: String::new() }
    }
}

fn units_per_px(app: &App, rect: egui::Rect, at: V3) -> f32 {
    let (_, right, _) = app.camera.basis();
    let (a, fa) = app.camera.project(at, rect.width(), rect.height());
    let (b, fb) = app.camera.project(mesh::add(at, right), rect.width(), rect.height());
    let d = ((b[0] - a[0]).powi(2) + (b[1] - a[1]).powi(2)).sqrt();
    if fa && fb && d > 1e-6 {
        1.0 / d
    } else {
        1.0
    }
}

fn refresh_now(app: &mut App, force: bool) {
    if !force && app.sculpt.last_push.is_some_and(|t| t.elapsed() < Duration::from_millis(120)) {
        return;
    }
    if let Some(s) = app.shape.session.as_mut() {
        s.changed();
    }
    app.sculpt.last_push = Some(Instant::now());
}

pub fn view_input(app: &mut App, ctx: &egui::Context, rect: egui::Rect, resp: &egui::Response) {
    let mouse = ctx.input(|i| i.pointer.hover_pos()).unwrap_or(rect.center());
    let d = resp.drag_delta();
    if resp.dragged_by(egui::PointerButton::Secondary) {
        app.camera.orbit(d.x, d.y);
    } else if resp.dragged_by(egui::PointerButton::Middle) {
        app.camera.pan(d.x, d.y);
    }
    if resp.hovered() {
        let scroll = ctx.input(|i| i.smooth_scroll_delta.y);
        if scroll != 0.0 {
            if ctx.input(|i| i.modifiers.ctrl) && app.sculpt.stroke.is_none() {
                app.sculpt.radius_px = (app.sculpt.radius_px + scroll * 0.08).clamp(2.0, 600.0);
            } else {
                app.camera.zoom(scroll);
            }
        }
        if !ctx.wants_keyboard_input() {
            keys(app, ctx);
        }
    }
    if app.shape.session.is_none() {
        if resp.clicked_by(egui::PointerButton::Primary) {
            let q = mouse - rect.min;
            let (o, dir) = app.camera.ray(q.x, q.y, rect.width(), rect.height());
            let name = app.view.as_ref().and_then(|v| v.pick(o, dir).map(|h| v.models[h.0].name.clone()));
            if let Some(n) = name {
                if let Err(e) = shape::begin(app, &n) {
                    app.sculpt.msg = e;
                }
            }
        }
        return;
    }
    let (shift, ctrl) = ctx.input(|i| (i.modifiers.shift, i.modifiers.ctrl));
    let down = ctx.input(|i| i.pointer.primary_down());
    if app.sculpt.stroke.is_some() && !down {
        app.sculpt.stroke = None;
        refresh_now(app, true);
        return;
    }
    let pressed = resp.drag_started_by(egui::PointerButton::Primary) || resp.clicked_by(egui::PointerButton::Primary);
    let (fwd, right, up) = app.camera.basis();
    if pressed && app.sculpt.stroke.is_none() {
        let Some((_, pos, _)) = painttab::hit(app, rect, mouse) else { return };
        let Some(s) = app.shape.session.as_mut() else { return };
        let label = format!("Sculpt {}", app.sculpt.settings.brush.name());
        shape::record(s, &label);
        let st = sculpt::Stroke::begin(&s.mesh);
        app.sculpt.stroke = Some((st, pos, mouse));
        dab_at(app, rect, pos, [0.0; 3], fwd, shift, ctrl);
        return;
    }
    if !(resp.dragged_by(egui::PointerButton::Primary) && app.sculpt.stroke.is_some()) {
        return;
    }
    let Some((_, last, last_mouse)) = app.sculpt.stroke.as_ref().map(|x| (0, x.1, x.2)) else { return };
    let brush = if shift { Brush::Smooth } else { app.sculpt.settings.brush };
    if matches!(brush, Brush::Grab | Brush::SnakeHook) {
        let k = units_per_px(app, rect, last);
        let dm = mouse - last_mouse;
        let drag = mesh::add(mesh::scale(right, dm.x * k), mesh::scale(up, -dm.y * k));
        let to = mesh::add(last, drag);
        dab_at(app, rect, to, drag, fwd, shift, ctrl);
        if let Some(s) = app.sculpt.stroke.as_mut() {
            s.1 = to;
            s.2 = mouse;
        }
    } else {
        let Some((_, pos, _)) = painttab::hit(app, rect, mouse) else { return };
        let r = app.sculpt.radius_px * units_per_px(app, rect, pos);
        let step = (r * app.sculpt.spacing).max(1e-5);
        let dist = mesh::len(mesh::sub(pos, last));
        let n = (dist / step).floor() as usize;
        for i in 1..=n {
            let c = mesh::add(last, mesh::scale(mesh::sub(pos, last), i as f32 / n as f32));
            dab_at(app, rect, c, [0.0; 3], fwd, shift, ctrl);
        }
        if n > 0 {
            if let Some(s) = app.sculpt.stroke.as_mut() {
                s.1 = pos;
                s.2 = mouse;
            }
        }
    }
    ctx.request_repaint();
}

fn dab_at(app: &mut App, rect: egui::Rect, c: V3, drag: V3, view: V3, shift: bool, ctrl: bool) {
    let mut set = app.sculpt.settings.clone();
    set.radius = app.sculpt.radius_px * units_per_px(app, rect, c);
    if shift {
        set.brush = Brush::Smooth;
    }
    set.invert = ctrl;
    let Some(s) = app.shape.session.as_mut() else { return };
    let Some((st, _, _)) = app.sculpt.stroke.as_mut() else { return };
    let mut mask = std::mem::take(&mut app.sculpt.mask);
    sculpt::dab(&mut s.mesh, st, &mut mask, &set, c, view, drag);
    app.sculpt.mask = mask;
    refresh_now(app, false);
}

fn keys(app: &mut App, ctx: &egui::Context) {
    use egui::Key;
    let k = |key: Key| ctx.input(|i| i.key_pressed(key));
    let (ctrl, shift) = ctx.input(|i| (i.modifiers.command, i.modifiers.shift));
    if ctrl && k(Key::Z) {
        if shift {
            shape::redo(app);
        } else {
            shape::undo(app);
        }
        return;
    }
    if ctrl && k(Key::Y) {
        shape::redo(app);
        return;
    }
    if k(Key::OpenBracket) {
        app.sculpt.radius_px = (app.sculpt.radius_px / 1.2).max(2.0);
    } else if k(Key::CloseBracket) {
        app.sculpt.radius_px = (app.sculpt.radius_px * 1.2).min(600.0);
    } else if !ctrl {
        for (key, b) in [(Key::X, Brush::Draw), (Key::C, Brush::Clay), (Key::S, Brush::Smooth), (Key::G, Brush::Grab), (Key::I, Brush::Inflate), (Key::P, Brush::Pinch), (Key::L, Brush::Layer), (Key::M, Brush::Mask), (Key::K, Brush::SnakeHook)] {
            if k(key) {
                app.sculpt.settings.brush = b;
            }
        }
        if shift && k(Key::T) {
            app.sculpt.settings.brush = Brush::Flatten;
        } else if k(Key::T) {
            app.sculpt.settings.brush = Brush::Scrape;
        }
    }
}

pub fn overlay(app: &App, ui: &egui::Ui, rect: egui::Rect) {
    let p = ui.painter_at(rect);
    let Some(s) = app.shape.session.as_ref() else {
        let t = app.themes.theme();
        p.text(rect.center_top() + egui::vec2(0.0, 24.0), egui::Align2::CENTER_TOP, "Click a model to sculpt it", egui::TextStyle::Body.resolve(ui.style()), t.title_text);
        return;
    };
    if app.sculpt.mask.iter().any(|&m| m > 0.05) {
        let eye = app.camera.eye();
        let normals = sculpt::point_normals(&s.mesh);
        for (i, &v) in app.sculpt.mask.iter().enumerate() {
            if v <= 0.05 || i >= s.mesh.points.len() {
                continue;
            }
            let q = s.mesh.points[i];
            if mesh::dot(normals[i], mesh::sub(eye, q)) <= 0.0 {
                continue;
            }
            let (sp, front) = app.camera.project(q, rect.width(), rect.height());
            if front {
                p.circle_filled(rect.min + egui::vec2(sp[0], sp[1]), 2.5, Color32::from_rgba_unmultiplied(20, 20, 30, (v * 200.0) as u8));
            }
        }
    }
    if let Some(m) = ui.ctx().input(|i| i.pointer.hover_pos()).filter(|m| rect.contains(*m)) {
        let ctrl = ui.ctx().input(|i| i.modifiers.ctrl);
        let col = if ctrl { Color32::from_rgb(120, 170, 255) } else { Color32::from_rgb(255, 140, 90) };
        p.circle_stroke(m, app.sculpt.radius_px, Stroke::new(1.5, col));
        p.circle_stroke(m, app.sculpt.radius_px * app.sculpt.settings.hardness, Stroke::new(1.0, Color32::from_white_alpha(80)));
    }
    p.text(rect.left_top() + egui::vec2(8.0, 8.0), egui::Align2::LEFT_TOP, "Left-drag sculpts · Shift smooths · Ctrl inverts · [ ] size · right-drag turns the camera", egui::FontId::proportional(13.0), Color32::WHITE);
}

pub fn panel(app: &mut App, ui: &mut egui::Ui) {
    let th = app.themes.theme().clone();
    let b = |ui: &mut egui::Ui, text: &str, help: &str| theme::button(ui, &th, text, help, false, true).clicked();
    theme::title_bar(ui, &th, "Sculpt");
    if app.shape.session.is_none() {
        ui.label("Click a model in the view to sculpt it, or pick one here:");
        let names: Vec<String> = app.view.as_ref().map(|v| v.models.iter().filter(|m| !m.sky && m.visible).map(|m| m.name.clone()).collect()).unwrap_or_default();
        for n in names {
            if b(ui, &n, "Sculpt this model") {
                if let Err(e) = shape::begin(app, &n) {
                    app.sculpt.msg = e;
                }
            }
        }
        return;
    }
    let npts = app.shape.session.as_ref().map(|s| s.mesh.points.len()).unwrap_or(0);
    if app.sculpt.mask.len() != npts {
        app.sculpt.mask.resize(npts, 0.0);
    }
    theme::section(ui, &th, "Brush", "Pick a brush (hover for what it does)", true, |ui| {
        ui.horizontal_wrapped(|ui| {
            for br in Brush::ALL {
                if theme::button_icon(ui, &th, Some(brush_icon(br)), br.name(), br.help(), app.sculpt.settings.brush == br, true).clicked() {
                    app.sculpt.settings.brush = br;
                }
            }
        });
        let s = &mut app.sculpt.settings;
        ui.add(egui::Slider::new(&mut app.sculpt.radius_px, 2.0..=600.0).logarithmic(true).text("size")).on_hover_text("Brush size on screen ([ and ], or Ctrl+wheel)");
        ui.add(egui::Slider::new(&mut s.strength, 0.0..=1.0).text("strength")).on_hover_text("How hard the brush pushes");
        ui.add(egui::Slider::new(&mut s.hardness, 0.0..=1.0).text("hardness")).on_hover_text("1 = hard edge, 0 = soft");
        ui.add(egui::Slider::new(&mut app.sculpt.spacing, 0.02..=1.0).text("spacing")).on_hover_text("Gap between dabs as part of the size");
        if s.brush == Brush::Layer {
            ui.add(egui::Slider::new(&mut s.layer_height, 0.02..=2.0).text("layer height")).on_hover_text("How high the Layer brush raises, as part of the size");
        }
        ui.checkbox(&mut s.symmetry_x, "Mirror (X)").on_hover_text("Sculpt both sides at once");
        ui.checkbox(&mut s.front_only, "Front only").on_hover_text("Don't reach through to the far side of thin parts");
    });
    theme::section(ui, &th, "Mask", "Masked parts (dark dots) can't be sculpted", true, |ui| {
        ui.horizontal_wrapped(|ui| {
            if b(ui, "Clear mask", "Unmask everything") {
                app.sculpt.mask.iter_mut().for_each(|v| *v = 0.0);
            }
            if b(ui, "Invert mask", "Swap masked and unmasked") {
                app.sculpt.mask.iter_mut().for_each(|v| *v = 1.0 - *v);
            }
            if b(ui, "Mask the picked", "Mask the points picked in the Shape tab") {
                if let Some(s) = app.shape.session.as_ref() {
                    for (i, &on) in s.mesh.sel.iter().enumerate() {
                        if on && i < app.sculpt.mask.len() {
                            app.sculpt.mask[i] = 1.0;
                        }
                    }
                }
            }
        });
    });
    theme::section(ui, &th, "Whole model", "Things for the whole model at once", false, |ui| {
        if b(ui, "Smooth all a little", "Even out the whole model once (masked parts stay)") {
            if let Some(s) = app.shape.session.as_mut() {
                shape::record(s, "Smooth all");
                let n = sculpt::relax_all(&mut s.mesh, &app.sculpt.mask, 0.3);
                s.changed();
                app.sculpt.msg = format!("Smoothed {n} points");
            }
        }
    });
    let (u, r) = app.shape.session.as_ref().map(|s| (s.history.can_undo().map(String::from), s.history.can_redo().map(String::from))).unwrap_or((None, None));
    ui.horizontal_wrapped(|ui| {
        if theme::button_icon(ui, &th, Some(Icon::Undo), "Undo", &format!("Undo {} (Ctrl+Z)", u.as_deref().unwrap_or("-")), false, u.is_some()).clicked() {
            shape::undo(app);
        }
        if theme::button_icon(ui, &th, Some(Icon::Redo), "Redo", &format!("Redo {} (Ctrl+Shift+Z)", r.as_deref().unwrap_or("-")), false, r.is_some()).clicked() {
            shape::redo(app);
        }
    });
    ui.colored_label(th.text_dim, "Save the model from the Shape tab (or with its archive).");
    if !app.sculpt.msg.is_empty() {
        ui.colored_label(th.text_dim, &app.sculpt.msg);
    }
}

fn brush_icon(b: Brush) -> Icon {
    match b {
        Brush::Draw => Icon::SculptDraw,
        Brush::Clay => Icon::SculptClay,
        Brush::ClayStrips => Icon::SculptClayStrips,
        Brush::Inflate => Icon::SculptInflate,
        Brush::Smooth => Icon::SculptSmooth,
        Brush::Flatten => Icon::SculptFlatten,
        Brush::Scrape => Icon::SculptScrape,
        Brush::Fill => Icon::SculptFill,
        Brush::Crease => Icon::SculptCrease,
        Brush::Pinch => Icon::SculptPinch,
        Brush::Grab => Icon::SculptGrab,
        Brush::SnakeHook => Icon::SculptSnakeHook,
        Brush::Layer => Icon::SculptLayer,
        Brush::Mask => Icon::SculptMask,
    }
}
