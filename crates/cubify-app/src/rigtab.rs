use std::collections::HashMap;

use cubify_formats::{bmd, bmdedit, skeleton};
use cubify_mesh::mesh::{self, V3};
use cubify_mesh::rig::{self, Skeleton, WeightMode};
use eframe::egui::{self, Color32, Pos2, Stroke};

use crate::{painttab, shape, theme, App};
use crate::icons::Icon;

#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub enum Mode {
    #[default]
    Weights,
    Pose,
}

pub struct RigState {
    pub mode: Mode,
    pub joint: usize,
    pub brush: WeightMode,
    pub value: f32,
    pub radius_px: f32,
    pub strength: f32,
    pub hardness: f32,
    pub mirror: bool,
    pub show_bones: bool,
    pub show_weights: bool,
    pub pose: HashMap<usize, [f32; 3]>,
    painting: bool,
    last_hit: Option<V3>,
    last_push: Option<std::time::Instant>,
    pub msg: String,
}

impl Default for RigState {
    fn default() -> Self {
        Self {
            mode: Mode::Weights,
            joint: 0,
            brush: WeightMode::Add,
            value: 1.0,
            radius_px: 35.0,
            strength: 0.6,
            hardness: 0.3,
            mirror: true,
            show_bones: true,
            show_weights: true,
            pose: HashMap::new(),
            painting: false,
            last_hit: None,
            last_push: None,
            msg: String::new(),
        }
    }
}

fn skel(app: &App) -> Option<Skeleton> {
    app.shape.session.as_ref().map(|s| Skeleton::from_bmd(&s.bmd))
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

pub fn auto(app: &mut App, picked_only: bool) -> Result<String, String> {
    let sk = skel(app).ok_or("click a model first")?;
    let s = app.shape.session.as_mut().ok_or("click a model first")?;
    let only = s.mesh.selected();
    if picked_only && only.is_empty() {
        return Err("pick some points in the Shape tab first".into());
    }
    shape::record(s, "Automatic weights");
    let w = rig::auto_weights(&s.mesh, &sk, if picked_only { Some(only.as_slice()) } else { None }, None);
    let n = rig::set_point_weights(&mut s.mesh, &w);
    s.changed();
    Ok(format!("Automatic weights on {n} corners ({} joints)", sk.joints.len()))
}

pub fn import_skeleton(app: &mut App, path: &std::path::Path) -> Result<String, String> {
    let raw = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let label = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    import_skeleton_bytes(app, &raw, &label)
}

/// The skeleton of another model (its .bmd / .bdl bytes) onto the edited one: weights on joints with the same
/// names are kept, every other point gets automatic weights.
pub fn import_skeleton_bytes(app: &mut App, raw: &[u8], label: &str) -> Result<String, String> {
    let src = cubify_formats::yaz0::decompress_if_needed(raw).map_err(|e| e.to_string())?;
    let sb = bmd::read(&src, label).map_err(|e| e.to_string())?;
    let s = app.shape.session.as_mut().ok_or("click a model first")?;
    let old_names: Vec<String> = s.bmd.joints.iter().map(|j| j.name.clone()).collect();
    let hybrid = skeleton::with_skeleton(&s.original, &s.bmd, &src, &sb).map_err(|e| e.to_string())?;
    let hb = bmd::read(&hybrid, &s.model).map_err(|e| e.to_string())?;
    let by_name: HashMap<&str, u16> = hb.joints.iter().enumerate().map(|(i, j)| (j.name.as_str(), i as u16)).collect();
    let cur = rig::point_weights(&s.mesh);
    let mut keep: Vec<Option<Vec<(u16, f32)>>> = vec![None; cur.len()];
    let mut redo: Vec<u32> = Vec::new();
    for (i, w) in cur.iter().enumerate() {
        let mapped: Option<Vec<(u16, f32)>> = w.iter().map(|&(j, v)| old_names.get(j as usize).and_then(|n| by_name.get(n.as_str())).map(|&nj| (nj, v))).collect();
        match mapped {
            Some(m) if !m.is_empty() => keep[i] = Some(m),
            _ => redo.push(i as u32),
        }
    }
    s.original = hybrid;
    s.bmd = hb;
    s.template = bmdedit::EditModel::from_bmd(&s.bmd).map_err(|e| e.to_string())?;
    s.history = Default::default();
    rig::set_point_weights(&mut s.mesh, &keep);
    let sk = Skeleton::from_bmd(&s.bmd);
    if !redo.is_empty() {
        let w = rig::auto_weights(&s.mesh, &sk, Some(&redo), None);
        rig::set_point_weights(&mut s.mesh, &w);
    }
    s.changed();
    app.rig.joint = 0;
    app.rig.pose.clear();
    Ok(format!("Skeleton from {label} ({} joints): kept weights on {} points, automatic weights on {}", sk.joints.len(), cur.len() - redo.len(), redo.len()))
}

fn pick_joint(app: &App, rect: egui::Rect, mouse: Pos2) -> Option<usize> {
    let sk = skel(app)?;
    let posed = sk.posed(&app.rig.pose);
    let mut best: Option<(f32, usize)> = None;
    for j in 0..sk.joints.len() {
        let (h, t) = posed_bone(&sk, &posed, j);
        let (a, fa) = app.camera.project(h, rect.width(), rect.height());
        let (b, fb) = app.camera.project(t, rect.width(), rect.height());
        if !(fa && fb) {
            continue;
        }
        let (a, b) = (rect.min + egui::vec2(a[0], a[1]), rect.min + egui::vec2(b[0], b[1]));
        let ab = b - a;
        let t = if ab.length_sq() < 1e-6 { 0.0 } else { ((mouse - a).dot(ab) / ab.length_sq()).clamp(0.0, 1.0) };
        let d = (mouse - (a + ab * t)).length();
        if d < 14.0 && best.is_none_or(|x| d < x.0) {
            best = Some((d, j));
        }
    }
    best.map(|x| x.1)
}

fn posed_bone(sk: &Skeleton, posed: &[bmd::Mat4], j: usize) -> (V3, V3) {
    let (h, t) = sk.bone(j);
    let inv = bmdedit::invert(&sk.joints[j].world).unwrap_or(bmd::IDENTITY);
    let d = bmd::mul(&posed[j], &inv);
    (rig::xform(&d, h), rig::xform(&d, t))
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
            if ctx.input(|i| i.modifiers.ctrl) {
                app.rig.radius_px = (app.rig.radius_px + scroll * 0.08).clamp(2.0, 600.0);
            } else {
                app.camera.zoom(scroll);
            }
        }
        if !ctx.wants_keyboard_input() {
            let (ctrl, shift) = ctx.input(|i| (i.modifiers.command, i.modifiers.shift));
            if ctrl && ctx.input(|i| i.key_pressed(egui::Key::Z)) {
                if shift {
                    shape::redo(app);
                } else {
                    shape::undo(app);
                }
            } else if ctx.input(|i| i.key_pressed(egui::Key::OpenBracket)) {
                app.rig.radius_px = (app.rig.radius_px / 1.2).max(2.0);
            } else if ctx.input(|i| i.key_pressed(egui::Key::CloseBracket)) {
                app.rig.radius_px = (app.rig.radius_px * 1.2).min(600.0);
            }
        }
    }
    if app.shape.session.is_none() {
        if resp.clicked_by(egui::PointerButton::Primary) {
            let q = mouse - rect.min;
            let (o, dir) = app.camera.ray(q.x, q.y, rect.width(), rect.height());
            let name = app.view.as_ref().and_then(|v| v.pick(o, dir).map(|h| v.models[h.0].name.clone()));
            if let Some(n) = name {
                if let Err(e) = shape::begin(app, &n) {
                    app.rig.msg = e;
                }
            }
        }
        return;
    }
    let alt = ctx.input(|i| i.modifiers.alt);
    if resp.clicked_by(egui::PointerButton::Primary) && (alt || app.rig.mode == Mode::Pose) {
        if let Some(j) = pick_joint(app, rect, mouse) {
            app.rig.joint = j;
        }
        return;
    }
    if app.rig.mode != Mode::Weights {
        return;
    }
    let down = ctx.input(|i| i.pointer.primary_down());
    if app.rig.painting && !down {
        app.rig.painting = false;
        app.rig.last_hit = None;
        if let Some(s) = app.shape.session.as_mut() {
            s.changed();
        }
        return;
    }
    let pressed = resp.drag_started_by(egui::PointerButton::Primary) || resp.clicked_by(egui::PointerButton::Primary);
    if !(pressed || (app.rig.painting && resp.dragged_by(egui::PointerButton::Primary))) {
        return;
    }
    let Some((_, pos, _)) = painttab::hit(app, rect, mouse) else { return };
    let sk = skel(app).unwrap_or_default();
    if pressed && !app.rig.painting {
        if let Some(s) = app.shape.session.as_mut() {
            shape::record(s, "Weight paint");
        }
        app.rig.painting = true;
    }
    let r = app.rig.radius_px * units_per_px(app, rect, pos);
    let ctrl = ctx.input(|i| i.modifiers.ctrl);
    let mode = if ctrl && app.rig.brush == WeightMode::Add { WeightMode::Subtract } else { app.rig.brush };
    let mirror = if app.rig.mirror { rig::mirror_joint(&sk, app.rig.joint).map(|j| j as u16).or(Some(app.rig.joint as u16)) } else { None };
    let from = app.rig.last_hit.unwrap_or(pos);
    let dist = mesh::len(mesh::sub(pos, from));
    let n = ((dist / (r * 0.2).max(1e-5)).ceil() as usize).max(1);
    let (j, v, st, hd) = (app.rig.joint as u16, app.rig.value, app.rig.strength * 0.5, app.rig.hardness);
    if let Some(s) = app.shape.session.as_mut() {
        for i in 1..=n {
            let c = mesh::add(from, mesh::scale(mesh::sub(pos, from), i as f32 / n as f32));
            rig::paint_weight(&mut s.mesh, j, mode, v, c, r, st, hd, mirror);
            for (pi, p) in s.mesh.points.iter().enumerate() {
                if mesh::len(mesh::sub(*p, c)) <= r {
                    app.replace.painted.insert(pi as u32);
                }
            }
        }
    }
    app.rig.last_hit = Some(pos);
    if app.rig.last_push.is_none_or(|t| t.elapsed().as_millis() > 150) {
        if let Some(s) = app.shape.session.as_mut() {
            s.changed();
        }
        app.rig.last_push = Some(std::time::Instant::now());
    }
    ctx.request_repaint();
}

fn heat(v: f32) -> Color32 {
    let v = v.clamp(0.0, 1.0);
    let (r, g, b) = if v < 0.5 { (0.0, v * 2.0, 1.0 - v * 2.0) } else { ((v - 0.5) * 2.0, 1.0 - (v - 0.5) * 2.0, 0.0) };
    Color32::from_rgb((r * 255.0) as u8, (g * 255.0) as u8, (b * 255.0) as u8)
}

pub fn overlay(app: &App, ui: &egui::Ui, rect: egui::Rect) {
    let p = ui.painter_at(rect);
    let Some(s) = app.shape.session.as_ref() else {
        let t = app.themes.theme();
        p.text(rect.center_top() + egui::vec2(0.0, 24.0), egui::Align2::CENTER_TOP, "Click a model to rig it", egui::TextStyle::Body.resolve(ui.style()), t.title_text);
        return;
    };
    let sk = Skeleton::from_bmd(&s.bmd);
    let posed = sk.posed(&app.rig.pose);
    let to = |q: V3| -> Option<Pos2> {
        let (a, f) = app.camera.project(q, rect.width(), rect.height());
        f.then(|| rect.min + egui::vec2(a[0], a[1]))
    };
    let eye = app.camera.eye();
    let m = &s.mesh;
    let posing = !app.rig.pose.is_empty();
    let pts: Vec<V3> = if posing { rig::pose_points(m, &sk, &posed) } else { m.points.to_vec() };
    if posing {
        let ghost = Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 200, 90, 120));
        for t in m.tris.iter().take(40000) {
            let q = m.tri_points(t).map(|i| to(pts[i as usize]));
            if let [Some(a), Some(b), Some(c)] = q {
                p.line_segment([a, b], ghost);
                p.line_segment([b, c], ghost);
                p.line_segment([c, a], ghost);
            }
        }
    }
    if app.rig.show_weights && app.rig.mode == Mode::Weights {
        let w = rig::point_weights(m);
        let normals = cubify_mesh::sculpt::point_normals(m);
        let j = app.rig.joint as u16;
        for (i, q) in pts.iter().enumerate() {
            if mesh::dot(normals[i], mesh::sub(eye, *q)) <= 0.0 {
                continue;
            }
            let v = w[i].iter().find(|x| x.0 == j).map(|x| x.1).unwrap_or(0.0);
            if let Some(sp) = to(*q) {
                p.circle_filled(sp, if v > 0.0 { 3.0 } else { 1.5 }, heat(v));
            }
        }
    }
    if app.rig.show_bones {
        for j in 0..sk.joints.len() {
            let (h, t) = posed_bone(&sk, &posed, j);
            let (Some(a), Some(b)) = (to(h), to(t)) else { continue };
            let on = j == app.rig.joint;
            let col = if on { Color32::from_rgb(255, 230, 60) } else { Color32::from_rgb(230, 230, 240) };
            p.line_segment([a, b], Stroke::new(if on { 4.0 } else { 2.0 }, Color32::from_black_alpha(160)));
            p.line_segment([a, b], Stroke::new(if on { 2.5 } else { 1.0 }, col));
            p.circle_filled(a, if on { 4.0 } else { 2.5 }, col);
            if on {
                p.text(a + egui::vec2(6.0, -6.0), egui::Align2::LEFT_BOTTOM, &sk.joints[j].name, egui::FontId::proportional(13.0), col);
            }
        }
    }
    if app.rig.mode == Mode::Weights {
        if let Some(mz) = ui.ctx().input(|i| i.pointer.hover_pos()).filter(|m| rect.contains(*m)) {
            p.circle_stroke(mz, app.rig.radius_px, Stroke::new(1.5, Color32::WHITE));
        }
    }
    let hint = match app.rig.mode {
        Mode::Weights => "Left-drag paints the yellow bone's weight · Ctrl takes away · Alt+click picks a bone · [ ] size",
        Mode::Pose => "Click a bone, then turn it with the sliders · the orange ghost shows the bend",
    };
    p.text(rect.left_top() + egui::vec2(8.0, 8.0), egui::Align2::LEFT_TOP, hint, egui::FontId::proportional(13.0), Color32::WHITE);
}

pub fn panel(app: &mut App, ui: &mut egui::Ui) {
    crate::replace::question_ui(app, ui);
    let th = app.themes.theme().clone();
    let b = |ui: &mut egui::Ui, text: &str, help: &str| theme::button(ui, &th, text, help, false, true).clicked();
    theme::title_bar(ui, &th, "Rig");
    if app.shape.session.is_none() {
        ui.label("Click a model in the view to rig it, or pick one here:");
        let names: Vec<String> = app.view.as_ref().map(|v| v.models.iter().filter(|m| !m.sky && m.visible).map(|m| m.name.clone()).collect()).unwrap_or_default();
        for n in names {
            if b(ui, &n, "Rig this model") {
                if let Err(e) = shape::begin(app, &n) {
                    app.rig.msg = e;
                }
            }
        }
        crate::linkrig::panel_entry(app, ui);
        return;
    }
    let sk = skel(app).unwrap_or_default();
    if app.rig.joint >= sk.joints.len() {
        app.rig.joint = 0;
    }
    theme::section(ui, &th, "Skeleton", "The bones that move the model", true, |ui| {
        ui.colored_label(th.text_dim, format!("{} joints", sk.joints.len()));
        let cur = sk.joints.get(app.rig.joint).map(|j| j.name.clone()).unwrap_or_default();
        egui::ComboBox::from_id_salt("rig-joint").selected_text(cur).show_ui(ui, |ui| {
            for (i, j) in sk.joints.iter().enumerate() {
                ui.selectable_value(&mut app.rig.joint, i, format!("{i}  {}", j.name));
            }
        }).response.on_hover_text("The bone you're painting or posing (or Alt+click it in the view)");
        if b(ui, "Import skeleton…", "Use the skeleton of another .bmd / .bdl (its animations then fit this model). Weights on bones with the same names are kept, the rest are made automatically") {
            if let Some(p) = rfd::FileDialog::new().add_filter("Model", &["bmd", "bdl"]).pick_file() {
                app.rig.msg = import_skeleton(app, &p).unwrap_or_else(|e| e);
            }
        }
        ui.checkbox(&mut app.rig.show_bones, "Show bones");
    });
    theme::section(ui, &th, "Weights", "How strongly each bone moves each part", true, |ui| {
        ui.horizontal_wrapped(|ui| {
            if b(ui, "Automatic weights", "Work out every weight from the bones, the way Blender does (bone heat)") {
                app.rig.msg = auto(app, false).unwrap_or_else(|e| e);
            }
            if b(ui, "…picked only", "Automatic weights only for the points picked in the Shape tab") {
                app.rig.msg = auto(app, true).unwrap_or_else(|e| e);
            }
        });
        if theme::button_icon(ui, &th, Some(Icon::RigWeights), "Paint weights", "Brush weights onto the model for the yellow bone", app.rig.mode == Mode::Weights, true).clicked() {
            app.rig.mode = Mode::Weights;
        }
        ui.horizontal_wrapped(|ui| {
            for (m, icon, n, help) in [
                (WeightMode::Add, Icon::WeightAdd, "Add", "More of this bone (Ctrl = take away)"),
                (WeightMode::Subtract, Icon::WeightSubtract, "Take away", "Less of this bone"),
                (WeightMode::Set, Icon::WeightSet, "Set to", "Paint towards the value below"),
                (WeightMode::Smooth, Icon::WeightSmooth, "Smooth", "Even the weights out"),
            ] {
                if theme::button_icon(ui, &th, Some(icon), n, help, app.rig.brush == m, true).clicked() {
                    app.rig.brush = m;
                }
            }
        });
        if app.rig.brush == WeightMode::Set {
            ui.add(egui::Slider::new(&mut app.rig.value, 0.0..=1.0).text("value"));
        }
        ui.add(egui::Slider::new(&mut app.rig.radius_px, 2.0..=600.0).logarithmic(true).text("size")).on_hover_text("[ and ], or Ctrl+wheel");
        ui.add(egui::Slider::new(&mut app.rig.strength, 0.0..=1.0).text("strength"));
        ui.add(egui::Slider::new(&mut app.rig.hardness, 0.0..=1.0).text("hardness"));
        ui.checkbox(&mut app.rig.mirror, "Mirror (X)").on_hover_text("Paint the other side too, on the matching L / R bone");
        ui.checkbox(&mut app.rig.show_weights, "Show weights").on_hover_text("Blue = none, green = half, red = all");
    });
    theme::section(ui, &th, "Pose", "Bend the bones to check the weights (only a preview; nothing is saved)", true, |ui| {
        if theme::button_icon(ui, &th, Some(Icon::RigPose), "Pose bones", "Click a bone, then turn it", app.rig.mode == Mode::Pose, true).clicked() {
            app.rig.mode = Mode::Pose;
        }
        let j = app.rig.joint;
        let mut r = app.rig.pose.get(&j).copied().unwrap_or([0.0; 3]).map(|x| x.to_degrees());
        let mut ch = false;
        for (k, n) in ["turn X°", "turn Y°", "turn Z°"].iter().enumerate() {
            ch |= ui.add(egui::Slider::new(&mut r[k], -180.0..=180.0).text(*n)).changed();
        }
        if ch {
            let rr = r.map(|x| x.to_radians());
            if rr == [0.0; 3] {
                app.rig.pose.remove(&j);
            } else {
                app.rig.pose.insert(j, rr);
            }
        }
        if b(ui, "Rest pose", "Put every bone back") {
            app.rig.pose.clear();
        }
        ui.colored_label(th.text_dim, "To see the game's own animations on it: View tab → Animations.");
    });
    let (u, rd) = app.shape.session.as_ref().map(|s| (s.history.can_undo().map(String::from), s.history.can_redo().map(String::from))).unwrap_or((None, None));
    ui.horizontal_wrapped(|ui| {
        if theme::button_icon(ui, &th, Some(Icon::Undo), "Undo", &format!("Undo {} (Ctrl+Z)", u.as_deref().unwrap_or("-")), false, u.is_some()).clicked() {
            shape::undo(app);
        }
        if theme::button_icon(ui, &th, Some(Icon::Redo), "Redo", &format!("Redo {} (Ctrl+Shift+Z)", rd.as_deref().unwrap_or("-")), false, rd.is_some()).clicked() {
            shape::redo(app);
        }
    });
    crate::linkrig::panel_entry(app, ui);
    if !app.rig.msg.is_empty() {
        ui.colored_label(th.text_dim, &app.rig.msg);
    }
}
