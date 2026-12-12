use std::collections::HashMap;
use std::time::{Duration, Instant};

use cubify_formats::texedit::{self, NewTexture};
use cubify_mesh::mesh::{self, V3};
use cubify_paint::brush::{self, Brush, SurfaceTri, Tool};
use cubify_paint::{file, Blend, Doc, History, Px};
use eframe::egui::{self, Color32, Pos2, Stroke, Vec2};

use crate::{shape, theme, themewin, App};
use crate::icons::Icon;

#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub enum Mode {
    #[default]
    Brush,
    Fill,
    Pick,
    MoveImage,
}

struct Active {
    stroke: brush::Stroke,
    last_px: [f32; 2],
    last_3d: Option<V3>,
    tex: usize,
    before: Doc,
}

pub struct PaintState {
    model: String,
    pub docs: HashMap<usize, Doc>,
    pub(crate) history: HashMap<usize, History>,
    pub tex: Option<usize>,
    pub mode: Mode,
    pub brush: Brush,
    pub radius: f32,
    pub hardness: f32,
    pub spacing: f32,
    pub mirror_x: bool,
    pub tolerance: f32,
    pub formats: HashMap<usize, Option<u8>>,
    pub show_wire: bool,
    zoom: f32,
    pan: Vec2,
    clone_src: Option<[f32; 2]>,
    active: Option<Active>,
    shown: Option<(egui::TextureHandle, u64, usize)>,
    revision: u64,
    pushed: u64,
    last_push: Option<Instant>,
    surf: Option<(u64, HashMap<usize, Vec<SurfaceTri>>)>,
    image_drag: Option<(Pos2, cubify_paint::Placed)>,
    pub msg: String,
}

impl Default for PaintState {
    fn default() -> Self {
        Self {
            model: String::new(),
            docs: HashMap::new(),
            history: HashMap::new(),
            tex: None,
            mode: Mode::Brush,
            brush: Brush { color: [0.8, 0.1, 0.1, 1.0], ..Default::default() },
            radius: 18.0,
            hardness: 0.6,
            spacing: 0.15,
            mirror_x: false,
            tolerance: 0.1,
            formats: HashMap::new(),
            show_wire: false,
            zoom: 1.0,
            pan: Vec2::ZERO,
            clone_src: None,
            active: None,
            shown: None,
            revision: 0,
            pushed: 0,
            last_push: None,
            surf: None,
            image_drag: None,
            msg: String::new(),
        }
    }
}

pub(crate) fn sync_model(app: &mut App) {
    let name = app.shape.session.as_ref().map(|s| s.model.clone()).unwrap_or_default();
    if app.paint.model != name {
        app.paint.model = name;
        app.paint.docs.clear();
        app.paint.history.clear();
        app.paint.tex = None;
        app.paint.active = None;
        app.paint.shown = None;
        app.paint.surf = None;
        app.paint.formats.clear();
    }
}

pub(crate) fn face_texture(s: &shape::Session, f: usize) -> Option<usize> {
    let shape_i = s.mesh.tris.get(f)?.shape as usize;
    let mat = *s.bmd.shape_material.get(&shape_i)?;
    s.bmd.materials.get(mat)?.tex_no[0].map(|t| t as usize)
}

pub(crate) fn ensure_doc(app: &mut App, ti: usize) -> bool {
    if app.paint.docs.contains_key(&ti) {
        return true;
    }
    let Some(s) = app.shape.session.as_ref() else { return false };
    let Some(h) = s.bmd.textures.get(ti) else { return false };
    let Ok(lv) = cubify_formats::gxtex::levels(&s.original, h) else { return false };
    let Some(l0) = lv.into_iter().next() else { return false };
    app.paint.docs.insert(ti, Doc::from_texture(l0.width, l0.height, &l0.rgba));
    true
}

fn current(app: &mut App) -> Option<usize> {
    sync_model(app);
    let s = app.shape.session.as_ref()?;
    if app.paint.tex.is_none() {
        let first = s.mesh.selected_faces().first().copied().unwrap_or(0);
        app.paint.tex = face_texture(s, first).or(if s.bmd.textures.is_empty() { None } else { Some(0) });
    }
    let t = app.paint.tex?;
    ensure_doc(app, t).then_some(t)
}

pub(crate) fn bump(app: &mut App) {
    app.paint.revision += 1;
}

pub(crate) fn push(app: &mut App, force: bool) {
    if app.paint.pushed == app.paint.revision {
        return;
    }
    if !force && app.paint.last_push.is_some_and(|t| t.elapsed() < Duration::from_millis(250)) {
        return;
    }
    let Some(s) = app.shape.session.as_mut() else { return };
    for (&ti, d) in &app.paint.docs {
        let rgba = cubify_paint::to_rgba8(&d.composite());
        let format = app.paint.formats.get(&ti).copied().flatten();
        s.textures.insert(ti, NewTexture { width: d.width, height: d.height, rgba, format });
    }
    s.changed();
    app.paint.pushed = app.paint.revision;
    app.paint.last_push = Some(Instant::now());
}

pub(crate) fn record(app: &mut App, ti: usize, label: &str) {
    if let Some(d) = app.paint.docs.get(&ti) {
        let d = d.clone();
        app.paint.history.entry(ti).or_default().push(label, &d);
    }
}

pub fn undo(app: &mut App, redo: bool) {
    let Some(ti) = app.paint.tex else { return };
    let (Some(h), Some(d)) = (app.paint.history.get_mut(&ti), app.paint.docs.get_mut(&ti)) else { return };
    let l = if redo { h.redo(d) } else { h.undo(d) };
    if let Some(l) = l {
        app.paint.msg = format!("{} {l}", if redo { "Redid" } else { "Undid" });
        bump(app);
        push(app, true);
    }
}

fn surface_tris(app: &mut App) -> Option<&HashMap<usize, Vec<SurfaceTri>>> {
    let s = app.shape.session.as_ref()?;
    let key = s.revision;
    if app.paint.surf.as_ref().map(|x| x.0) != Some(key) {
        let mut by: HashMap<usize, Vec<SurfaceTri>> = HashMap::new();
        for (f, t) in s.mesh.tris.iter().enumerate() {
            let Some(ti) = face_texture(s, f) else { continue };
            let pt = s.mesh.tri_points(t);
            by.entry(ti).or_default().push(SurfaceTri { uv: t.c.map(|c| s.mesh.corners[c as usize].uv[0]), pos: pt.map(|p| s.mesh.points[p as usize]) });
        }
        app.paint.surf = Some((key, by));
    }
    app.paint.surf.as_ref().map(|x| &x.1)
}

pub(crate) fn hit(app: &App, rect: egui::Rect, mouse: Pos2) -> Option<(usize, V3, [f32; 2])> {
    let s = app.shape.session.as_ref()?;
    let q = mouse - rect.min;
    let (o, d) = app.camera.ray(q.x, q.y, rect.width(), rect.height());
    let m = &s.mesh;
    let mut best: Option<(f32, usize, [f32; 3])> = None;
    for (f, t) in m.tris.iter().enumerate() {
        let p = m.tri_points(t);
        let (a, b, c) = (m.points[p[0] as usize], m.points[p[1] as usize], m.points[p[2] as usize]);
        let (e1, e2) = (mesh::sub(b, a), mesh::sub(c, a));
        let pv = mesh::cross(d, e2);
        let det = mesh::dot(e1, pv);
        if det.abs() < 1e-12 {
            continue;
        }
        let inv = 1.0 / det;
        let tv = mesh::sub(o, a);
        let u = mesh::dot(tv, pv) * inv;
        if !(0.0..=1.0).contains(&u) {
            continue;
        }
        let qv = mesh::cross(tv, e1);
        let v = mesh::dot(d, qv) * inv;
        if v < 0.0 || u + v > 1.0 {
            continue;
        }
        let dist = mesh::dot(e2, qv) * inv;
        if dist > 0.0 && best.is_none_or(|x| dist < x.0) {
            best = Some((dist, f, [1.0 - u - v, u, v]));
        }
    }
    let (dist, f, bc) = best?;
    let pos = mesh::add(o, mesh::scale(d, dist));
    let uvs = m.tris[f].c.map(|c| m.corners[c as usize].uv[0]);
    let uv = [uvs[0][0] * bc[0] + uvs[1][0] * bc[1] + uvs[2][0] * bc[2], uvs[0][1] * bc[0] + uvs[1][1] * bc[1] + uvs[2][1] * bc[2]];
    Some((f, pos, uv))
}

fn radius_3d(app: &App, rect: egui::Rect, at: V3) -> f32 {
    let (_, right, _) = app.camera.basis();
    let (a, fa) = app.camera.project(at, rect.width(), rect.height());
    let (b, fb) = app.camera.project(mesh::add(at, right), rect.width(), rect.height());
    let px_per_unit = if fa && fb { ((b[0] - a[0]).powi(2) + (b[1] - a[1]).powi(2)).sqrt() } else { 0.0 };
    if px_per_unit > 1e-6 {
        app.paint.radius / px_per_unit
    } else {
        1.0
    }
}

fn wrap_px(d: &Doc, uv: [f32; 2]) -> [f32; 2] {
    [uv[0].rem_euclid(1.0) * d.width as f32, uv[1].rem_euclid(1.0) * d.height as f32]
}

fn start_stroke(app: &mut App, ti: usize, at_px: [f32; 2], at_3d: Option<V3>) {
    let brush = app.paint.brush.clone();
    let offset = match (brush.tool, app.paint.clone_src) {
        (Tool::Clone, Some(src)) => [src[0] - at_px[0], src[1] - at_px[1]],
        _ => [0.0, 0.0],
    };
    let Some(doc) = app.paint.docs.get_mut(&ti) else { return };
    let before = doc.clone();
    let stroke = brush::Stroke::begin(doc, &brush, offset);
    app.paint.active = Some(Active { stroke, last_px: at_px, last_3d: at_3d, tex: ti, before });
}

fn end_stroke(app: &mut App) {
    if let Some(a) = app.paint.active.take() {
        let changed = app.paint.docs.get(&a.tex).is_some_and(|d| a.stroke.changed(d));
        if changed {
            app.paint.history.entry(a.tex).or_default().push(app.paint.brush.tool.name(), &a.before);
            bump(app);
        }
        push(app, true);
    }
}

fn flat_dabs(app: &mut App, to: [f32; 2], px_per_screen: f32) {
    let Some(a) = app.paint.active.as_mut() else { return };
    let Some(doc) = app.paint.docs.get_mut(&a.tex) else { return };
    let r = (app.paint.radius * px_per_screen).max(0.5);
    let brush = app.paint.brush.clone();
    let mut pts = brush::stroke_points(a.last_px, to, (r * app.paint.spacing).max(0.5));
    if pts.is_empty() && a.stroke.changed(doc) {
        return;
    }
    if pts.is_empty() {
        pts.push(to);
    }
    let mut last = a.last_px;
    for p in pts {
        let motion = [p[0] - last[0], p[1] - last[1]];
        let mut d = brush::flat_weights(doc.width, doc.height, p[0], p[1], r, app.paint.hardness, true);
        if app.paint.mirror_x {
            d.extend(brush::flat_weights(doc.width, doc.height, doc.width as f32 - p[0], p[1], r, app.paint.hardness, true));
        }
        a.stroke.dab(doc, &brush, &d, motion);
        last = p;
    }
    a.last_px = last;
    app.paint.revision += 1;
}

fn surface_dabs(app: &mut App, to: V3, to_px: [f32; 2], r3: f32) {
    let Some(ti) = app.paint.active.as_ref().map(|a| a.tex) else { return };
    let tris = surface_tris(app).and_then(|m| m.get(&ti)).cloned().unwrap_or_default();
    let (hard, spacing, mirror) = (app.paint.hardness, app.paint.spacing, app.paint.mirror_x);
    let brush = app.paint.brush.clone();
    let Some(a) = app.paint.active.as_mut() else { return };
    let Some(doc) = app.paint.docs.get_mut(&ti) else { return };
    let from = a.last_3d.unwrap_or(to);
    let dist = mesh::len(mesh::sub(to, from));
    let step = (r3 * spacing).max(1e-4);
    let n = ((dist / step).floor() as usize).max(if a.stroke.changed(doc) { 0 } else { 1 });
    if n == 0 {
        return;
    }
    let mut motion = [to_px[0] - a.last_px[0], to_px[1] - a.last_px[1]];
    let tex_r = r3 * 4.0 * doc.width as f32;
    if motion[0].abs() > tex_r || motion[1].abs() > tex_r {
        motion = [0.0, 0.0];
    }
    let per = [motion[0] / n as f32, motion[1] / n as f32];
    for i in 1..=n {
        let t = if dist > 0.0 { i as f32 / n as f32 } else { 1.0 };
        let c = mesh::add(from, mesh::scale(mesh::sub(to, from), t));
        let mut d = brush::surface_weights(doc.width, doc.height, &tris, c, r3, hard);
        if mirror {
            d.extend(brush::surface_weights(doc.width, doc.height, &tris, [-c[0], c[1], c[2]], r3, hard));
        }
        a.stroke.dab(doc, &brush, &d, per);
    }
    a.last_3d = Some(to);
    a.last_px = to_px;
    app.paint.revision += 1;
}

fn alt(ctx: &egui::Context) -> bool {
    ctx.input(|i| i.modifiers.alt)
}

fn alt_click(app: &mut App, ti: usize, px: [f32; 2]) {
    if app.paint.brush.tool == Tool::Clone && app.paint.mode == Mode::Brush {
        app.paint.clone_src = Some(px);
        app.paint.msg = "Clone source set: now paint where it should go".into();
    } else if let Some(d) = app.paint.docs.get(&ti) {
        let c = brush::pick(d, px[0] as u32, px[1] as u32, true);
        app.paint.brush.color = c;
    }
}

fn click_tool(app: &mut App, ti: usize, px: [f32; 2]) {
    match app.paint.mode {
        Mode::Fill => {
            record(app, ti, "Fill");
            let (c, o, tol) = (app.paint.brush.color, app.paint.brush.opacity, app.paint.tolerance);
            if let Some(d) = app.paint.docs.get_mut(&ti) {
                let n = brush::fill(d, px[0] as u32, px[1] as u32, c, o, tol, true);
                app.paint.msg = format!("Filled {n} pixels");
            }
            bump(app);
            push(app, true);
        }
        Mode::Pick => {
            if let Some(d) = app.paint.docs.get(&ti) {
                app.paint.brush.color = brush::pick(d, px[0] as u32, px[1] as u32, true);
            }
        }
        _ => {}
    }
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
                app.paint.radius = (app.paint.radius + scroll * 0.05).clamp(1.0, 400.0);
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
                    app.paint.msg = e;
                }
            }
        }
        return;
    }
    if app.paint.active.is_some() && !ctx.input(|i| i.pointer.primary_down()) {
        end_stroke(app);
    }
    let pressed = resp.drag_started_by(egui::PointerButton::Primary) || resp.clicked_by(egui::PointerButton::Primary);
    let held = resp.dragged_by(egui::PointerButton::Primary);
    if !(pressed || held || app.paint.active.is_some()) {
        return;
    }
    let Some((f, pos, uv)) = hit(app, rect, mouse) else { return };
    let ft = app.shape.session.as_ref().and_then(|s| face_texture(s, f));
    if pressed && ft.is_some() && ft != app.paint.tex {
        app.paint.tex = ft;
    }
    let Some(ti) = current(app) else { return };
    let Some(doc) = app.paint.docs.get(&ti) else { return };
    let px = wrap_px(doc, uv);
    if pressed && alt(ctx) {
        alt_click(app, ti, px);
        return;
    }
    if app.paint.mode != Mode::Brush {
        if resp.clicked_by(egui::PointerButton::Primary) {
            click_tool(app, ti, px);
        }
        return;
    }
    if app.paint.active.is_none() && pressed {
        start_stroke(app, ti, px, Some(pos));
    }
    if app.paint.active.as_ref().is_some_and(|a| a.tex == ti) {
        let r3 = radius_3d(app, rect, pos);
        surface_dabs(app, pos, px, r3);
        if resp.clicked_by(egui::PointerButton::Primary) {
            end_stroke(app);
        }
        push(app, false);
        ctx.request_repaint();
    }
}

pub fn overlay(app: &App, ui: &egui::Ui, rect: egui::Rect) {
    let p = ui.painter_at(rect);
    if app.shape.session.is_none() {
        let t = app.themes.theme();
        p.text(rect.center_top() + egui::vec2(0.0, 24.0), egui::Align2::CENTER_TOP, "Click a model to paint it", egui::TextStyle::Body.resolve(ui.style()), t.title_text);
        return;
    }
    if let Some(m) = ui.ctx().input(|i| i.pointer.hover_pos()).filter(|m| rect.contains(*m)) {
        if app.paint.mode == Mode::Brush {
            p.circle_stroke(m, app.paint.radius, Stroke::new(1.0, Color32::WHITE));
            p.circle_stroke(m, app.paint.radius * app.paint.hardness, Stroke::new(1.0, Color32::from_white_alpha(90)));
        }
    }
    p.text(rect.left_top() + egui::vec2(8.0, 8.0), egui::Align2::LEFT_TOP, "Left-drag paints · Alt+click picks a colour (or the clone source) · right-drag turns · Ctrl+wheel brush size", egui::FontId::proportional(13.0), Color32::WHITE);
}

fn keys(app: &mut App, ctx: &egui::Context) {
    use egui::Key;
    let k = |key: Key| ctx.input(|i| i.key_pressed(key));
    let (ctrl, shift) = ctx.input(|i| (i.modifiers.command, i.modifiers.shift));
    if ctrl && k(Key::Z) {
        undo(app, shift);
    } else if ctrl && k(Key::Y) {
        undo(app, true);
    } else if k(Key::OpenBracket) {
        app.paint.radius = (app.paint.radius / 1.2).max(1.0);
    } else if k(Key::CloseBracket) {
        app.paint.radius = (app.paint.radius * 1.2).min(400.0);
    } else if !ctrl {
        let pick = [(Key::B, Tool::Paint), (Key::E, Tool::Erase), (Key::S, Tool::Clone), (Key::R, Tool::Smudge)];
        for (key, t) in pick {
            if k(key) {
                app.paint.brush.tool = t;
                app.paint.mode = Mode::Brush;
            }
        }
        if k(Key::G) {
            app.paint.mode = Mode::Fill;
        } else if k(Key::I) {
            app.paint.mode = Mode::Pick;
        } else if k(Key::X) {
            app.paint.mirror_x = !app.paint.mirror_x;
        }
    }
}

#[derive(Clone, Copy)]
struct Square {
    min: Pos2,
    side: [f32; 2],
}

impl Square {
    fn to_screen(&self, px: [f32; 2], d: &Doc) -> Pos2 {
        self.min + egui::vec2(px[0] / d.width as f32 * self.side[0], px[1] / d.height as f32 * self.side[1])
    }
    fn to_px(&self, p: Pos2, d: &Doc) -> [f32; 2] {
        let q = p - self.min;
        [q.x / self.side[0] * d.width as f32, q.y / self.side[1] * d.height as f32]
    }
}

fn square(app: &App, rect: egui::Rect, d: &Doc) -> Square {
    let fit = (rect.width() / d.width as f32).min(rect.height() / d.height as f32) * 0.9 * app.paint.zoom;
    let side = [d.width as f32 * fit, d.height as f32 * fit];
    Square { min: rect.center() - egui::vec2(side[0], side[1]) * 0.5 + app.paint.pan, side }
}

pub fn flat_view(app: &mut App, ctx: &egui::Context, ui: &mut egui::Ui, rect: egui::Rect) {
    let th = app.themes.theme().clone();
    let resp = ui.interact(rect, ui.id().with("paint-flat"), egui::Sense::click_and_drag());
    let p = ui.painter_at(rect);
    p.rect_filled(rect, 0.0, Color32::from_rgb(38, 38, 44));
    let Some(ti) = current(app) else {
        p.text(rect.center(), egui::Align2::CENTER_CENTER, "Click a model on the right to paint it", egui::TextStyle::Body.resolve(ui.style()), th.title_text);
        return;
    };
    let mouse = ctx.input(|i| i.pointer.hover_pos()).unwrap_or(rect.center());
    let (w, h) = {
        let d = &app.paint.docs[&ti];
        (d.width, d.height)
    };
    if resp.dragged_by(egui::PointerButton::Middle) || resp.dragged_by(egui::PointerButton::Secondary) {
        app.paint.pan += resp.drag_delta();
    }
    if resp.hovered() {
        let scroll = ctx.input(|i| i.smooth_scroll_delta.y);
        let ctrl = ctx.input(|i| i.modifiers.ctrl);
        if scroll != 0.0 && ctrl {
            app.paint.radius = (app.paint.radius + scroll * 0.05).clamp(1.0, 400.0);
        } else if scroll != 0.0 && app.paint.mode == Mode::MoveImage {
            image_scale(app, ti, 1.0 + scroll * 0.002);
        } else if scroll != 0.0 {
            let d = &app.paint.docs[&ti];
            let before = square(app, rect, d).to_px(mouse, d);
            app.paint.zoom = (app.paint.zoom * (1.0 + scroll * 0.002)).clamp(0.05, 60.0);
            let d = &app.paint.docs[&ti];
            let after = square(app, rect, d).to_screen(before, d);
            app.paint.pan += mouse - after;
        }
        if !ctx.wants_keyboard_input() {
            keys(app, ctx);
            if ctx.input(|i| i.key_pressed(egui::Key::Home)) {
                app.paint.zoom = 1.0;
                app.paint.pan = Vec2::ZERO;
            }
        }
    }
    let Some(ti) = current(app) else { return };
    let sq = square(app, rect, &app.paint.docs[&ti]);
    let px_per_screen = w as f32 / sq.side[0];
    let at = sq.to_px(mouse, &app.paint.docs[&ti]);

    if app.paint.active.is_some() && !ctx.input(|i| i.pointer.primary_down()) {
        end_stroke(app);
    }
    let pressed = resp.drag_started_by(egui::PointerButton::Primary) || resp.clicked_by(egui::PointerButton::Primary);
    let wrapped = [at[0].rem_euclid(w as f32), at[1].rem_euclid(h as f32)];
    if pressed && alt(ctx) {
        alt_click(app, ti, wrapped);
    } else {
        match app.paint.mode {
            Mode::Brush => {
                if pressed && app.paint.active.is_none() {
                    start_stroke(app, ti, at, None);
                }
                if app.paint.active.as_ref().is_some_and(|a| a.tex == ti) && (resp.dragged_by(egui::PointerButton::Primary) || pressed) {
                    flat_dabs(app, at, px_per_screen);
                    if resp.clicked_by(egui::PointerButton::Primary) {
                        end_stroke(app);
                    }
                    push(app, false);
                    ctx.request_repaint();
                }
            }
            Mode::MoveImage => image_drag(app, ctx, ti, &resp, mouse, px_per_screen),
            _ => {
                if resp.clicked_by(egui::PointerButton::Primary) {
                    click_tool(app, ti, wrapped);
                }
            }
        }
    }

    let need = app.paint.shown.as_ref().is_none_or(|(_, r, t)| *r != app.paint.revision || *t != ti);
    if need {
        let d = &app.paint.docs[&ti];
        let img = egui::ColorImage::from_rgba_unmultiplied([d.width as usize, d.height as usize], &cubify_paint::to_rgba8(&d.composite()));
        match app.paint.shown.as_mut() {
            Some((hd, r, t)) => {
                hd.set(img, egui::TextureOptions::NEAREST);
                *r = app.paint.revision;
                *t = ti;
            }
            None => app.paint.shown = Some((ctx.load_texture("paint-flat", img, egui::TextureOptions::NEAREST), app.paint.revision, ti)),
        }
    }
    let r01 = egui::Rect::from_min_size(sq.min, egui::vec2(sq.side[0], sq.side[1]));
    let n = 16;
    let c = egui::vec2(sq.side[0] / n as f32, sq.side[1] / n as f32);
    for j in 0..n {
        for i in 0..n {
            let g = if (i + j) % 2 == 0 { 150 } else { 190 };
            p.rect_filled(egui::Rect::from_min_size(sq.min + egui::vec2(i as f32 * c.x, j as f32 * c.y), c), 0.0, Color32::from_gray(g));
        }
    }
    if let Some((hd, _, _)) = &app.paint.shown {
        p.image(hd.id(), r01, egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)), Color32::WHITE);
    }
    p.rect_stroke(r01, 0.0, Stroke::new(1.0, Color32::from_gray(200)), egui::StrokeKind::Outside);
    if app.paint.show_wire {
        if let (Some(s), Some(d)) = (app.shape.session.as_ref(), app.paint.docs.get(&ti)) {
            let wire = Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 70));
            for (f, t) in s.mesh.tris.iter().enumerate() {
                if face_texture(s, f) != Some(ti) {
                    continue;
                }
                let q = t.c.map(|c| {
                    let u = s.mesh.corners[c as usize].uv[0];
                    sq.to_screen([u[0] * d.width as f32, u[1] * d.height as f32], d)
                });
                for i in 0..3 {
                    p.line_segment([q[i], q[(i + 1) % 3]], wire);
                }
            }
        }
    }
    if let (Some(src), Some(d)) = (app.paint.clone_src, app.paint.docs.get(&ti)) {
        let q = sq.to_screen(src, d);
        p.line_segment([q - egui::vec2(6.0, 0.0), q + egui::vec2(6.0, 0.0)], Stroke::new(2.0, Color32::from_rgb(80, 220, 255)));
        p.line_segment([q - egui::vec2(0.0, 6.0), q + egui::vec2(0.0, 6.0)], Stroke::new(2.0, Color32::from_rgb(80, 220, 255)));
    }
    if rect.contains(mouse) && app.paint.mode == Mode::Brush {
        p.circle_stroke(mouse, app.paint.radius, Stroke::new(1.0, Color32::WHITE));
    }
    let hint = match app.paint.mode {
        Mode::Brush => "Left-drag paints · Alt+click picks a colour (or the clone source) · [ ] size · wheel zooms",
        Mode::Fill => "Click fills the area of the same colour",
        Mode::Pick => "Click picks a colour",
        Mode::MoveImage => "Drag moves the picture · Shift+drag turns it · wheel scales it",
    };
    p.text(rect.left_top() + egui::vec2(8.0, 8.0), egui::Align2::LEFT_TOP, hint, egui::FontId::proportional(13.0), Color32::WHITE);
    let name = app.shape.session.as_ref().and_then(|s| s.bmd.texture_names.get(ti).cloned()).unwrap_or_default();
    p.text(rect.left_bottom() + egui::vec2(8.0, -8.0), egui::Align2::LEFT_BOTTOM, format!("{name}  {w}×{h}"), egui::FontId::proportional(12.0), Color32::from_gray(200));
}

fn image_scale(app: &mut App, ti: usize, k: f32) {
    let Some(d) = app.paint.docs.get_mut(&ti) else { return };
    let i = d.active;
    if let Some(pl) = d.layers.get_mut(i).and_then(|l| l.placed.as_mut()) {
        pl.scale = [pl.scale[0] * k, pl.scale[1] * k];
        d.render_placed(i);
        app.paint.revision += 1;
        push(app, false);
    }
}

fn image_drag(app: &mut App, ctx: &egui::Context, ti: usize, resp: &egui::Response, mouse: Pos2, px_per_screen: f32) {
    let Some(d) = app.paint.docs.get_mut(&ti) else { return };
    let i = d.active;
    let Some(pl) = d.layers.get(i).and_then(|l| l.placed.clone()) else {
        if resp.clicked() {
            app.paint.msg = "The picked layer isn't an image layer (or it has been painted on)".into();
        }
        return;
    };
    if resp.drag_started_by(egui::PointerButton::Primary) {
        record(app, ti, "Move picture");
        app.paint.image_drag = Some((mouse, pl.clone()));
    }
    if let Some((start, orig)) = app.paint.image_drag.clone() {
        let Some(d) = app.paint.docs.get_mut(&ti) else { return };
        let mut np = orig.clone();
        if ctx.input(|i| i.modifiers.shift) {
            let c = start;
            np.angle = orig.angle + (mouse.x - c.x) * 0.01;
        } else {
            let dv = (mouse - start) * px_per_screen;
            np.center = [orig.center[0] + dv.x, orig.center[1] + dv.y];
        }
        if let Some(l) = d.layers.get_mut(i) {
            l.placed = Some(np);
        }
        d.render_placed(i);
        app.paint.revision += 1;
        push(app, false);
        ctx.request_repaint();
        if resp.drag_stopped() || !ctx.input(|i| i.pointer.primary_down()) {
            app.paint.image_drag = None;
            push(app, true);
        }
    }
}

pub(crate) fn decode_picture(path: &std::path::Path) -> Result<(u32, u32, Vec<u8>), String> {
    let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
    let ext = path.extension().map(|e| e.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
    if ext == "jpg" || ext == "jpeg" {
        let mut dec = jpeg_decoder::Decoder::new(std::io::Cursor::new(&bytes));
        let px = dec.decode().map_err(|e| e.to_string())?;
        let info = dec.info().ok_or("no picture info")?;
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
        return Ok((info.width as u32, info.height as u32, rgba));
    }
    themewin::decode_rgba(&bytes)
}

fn import_image(app: &mut App, ti: usize) {
    let Some(path) = rfd::FileDialog::new().add_filter("Picture", &["png", "jpg", "jpeg"]).pick_file() else { return };
    match decode_picture(&path) {
        Ok((w, h, rgba)) => {
            record(app, ti, "Add picture");
            let name = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "Picture".into());
            if let Some(d) = app.paint.docs.get_mut(&ti) {
                d.add_image(&name, w, h, &rgba);
            }
            app.paint.mode = Mode::MoveImage;
            app.paint.msg = format!("Added {name} ({w}×{h}): drag it into place");
            bump(app);
            push(app, true);
        }
        Err(e) => app.paint.msg = format!("Can't open that picture: {e}"),
    }
}

fn save_layers(app: &mut App) {
    let short = app.paint.model.rsplit(['/', '\\', ':']).next().unwrap_or("model").to_string();
    let Some(path) = rfd::FileDialog::new().set_file_name(format!("{short}.cubpaint")).add_filter("Cubify paint", &["cubpaint"]).save_file() else { return };
    let mut docs: Vec<(usize, &Doc)> = app.paint.docs.iter().map(|(&k, d)| (k, d)).collect();
    docs.sort_by_key(|x| x.0);
    match std::fs::write(&path, file::save(&docs)) {
        Ok(()) => app.paint.msg = format!("Saved the layers to {}", path.display()),
        Err(e) => app.paint.msg = format!("Save failed: {e}"),
    }
}

fn open_layers(app: &mut App) {
    let Some(path) = rfd::FileDialog::new().add_filter("Cubify paint", &["cubpaint"]).pick_file() else { return };
    let r = std::fs::read(&path).map_err(|e| e.to_string()).and_then(|b| file::load(&b));
    match r {
        Ok(list) => {
            let n = app.shape.session.as_ref().map(|s| s.bmd.textures.len()).unwrap_or(0);
            let mut used = 0;
            for (ti, d) in list {
                if ti < n {
                    record(app, ti, "Open layers");
                    app.paint.docs.insert(ti, d);
                    used += 1;
                }
            }
            app.paint.msg = format!("Opened layers for {used} textures");
            bump(app);
            push(app, true);
        }
        Err(e) => app.paint.msg = format!("Can't open that paint file: {e}"),
    }
}

fn export_png(app: &mut App, ti: usize) {
    let Some(d) = app.paint.docs.get(&ti) else { return };
    let name = app.shape.session.as_ref().and_then(|s| s.bmd.texture_names.get(ti).cloned()).unwrap_or_else(|| "texture".into());
    let Some(path) = rfd::FileDialog::new().set_file_name(format!("{name}.png")).add_filter("PNG", &["png"]).save_file() else { return };
    let img = crate::image::Image { w: d.width, h: d.height, px: cubify_paint::to_rgba8(&d.composite()) };
    app.paint.msg = match img.write_png(&path) {
        Ok(()) => format!("Saved {}", path.display()),
        Err(e) => format!("Save failed: {e}"),
    };
}

fn colour_edit(ui: &mut egui::Ui, c: &mut Px) -> bool {
    let mut rgba = egui::Rgba::from_rgba_unmultiplied(c[0], c[1], c[2], c[3]);
    let r = egui::color_picker::color_edit_button_rgba(ui, &mut rgba, egui::color_picker::Alpha::OnlyBlend).changed();
    let u = rgba.to_rgba_unmultiplied();
    *c = [u[0], u[1], u[2], u[3]];
    r
}

pub fn panel(app: &mut App, ui: &mut egui::Ui) {
    let th = app.themes.theme().clone();
    let b = |ui: &mut egui::Ui, text: &str, help: &str| theme::button(ui, &th, text, help, false, true).clicked();
    if app.shape.session.is_none() {
        theme::title_bar(ui, &th, "Paint");
        ui.label("Click a model in the view to paint it, or pick one here:");
        let names: Vec<String> = app.view.as_ref().map(|v| v.models.iter().filter(|m| !m.sky && m.visible).map(|m| m.name.clone()).collect()).unwrap_or_default();
        if names.is_empty() {
            ui.colored_label(th.text_dim, "Open a model first (Open… at the top).");
        }
        for n in names {
            if b(ui, &n, "Paint this model") {
                if let Err(e) = shape::begin(app, &n) {
                    app.paint.msg = e;
                }
            }
        }
        return;
    }
    let Some(ti) = current(app) else {
        theme::title_bar(ui, &th, "Paint");
        ui.label("This model has no textures to paint.");
        return;
    };
    let tex_names = app.shape.session.as_ref().map(|s| s.bmd.texture_names.clone()).unwrap_or_default();
    let orig_fmt = app.shape.session.as_ref().and_then(|s| s.bmd.textures.get(ti).map(|h| h.format)).unwrap_or(0);

    theme::section(ui, &th, "Texture", "Which of the model's textures you're painting, its size and how it's saved", true, |ui| {
        let mut sel = ti;
        egui::ComboBox::from_id_salt("paint-tex").selected_text(tex_names.get(ti).cloned().unwrap_or_default()).show_ui(ui, |ui| {
            for (i, n) in tex_names.iter().enumerate() {
                ui.selectable_value(&mut sel, i, n);
            }
        }).response.on_hover_text("Painting on the model picks the texture under the brush by itself");
        if sel != ti {
            app.paint.tex = Some(sel);
        }
        let (w, h) = app.paint.docs.get(&ti).map(|d| (d.width, d.height)).unwrap_or((0, 0));
        ui.horizontal_wrapped(|ui| {
            ui.label(format!("{w}×{h}"));
            if theme::button(ui, &th, "Bigger ×2", "Double the texture's size so there's room for more detail (up to 1024)", false, w < 1024 && h < 1024).clicked() {
                record(app, ti, "Bigger");
                if let Some(d) = app.paint.docs.get_mut(&ti) {
                    d.resize(w * 2, h * 2);
                }
                bump(app);
                push(app, true);
            }
            if theme::button(ui, &th, "Smaller ½", "Halve the texture's size (smaller file)", false, w > 8 && h > 8).clicked() {
                record(app, ti, "Smaller");
                if let Some(d) = app.paint.docs.get_mut(&ti) {
                    d.resize(w / 2, h / 2);
                }
                bump(app);
                push(app, true);
            }
        });
        let cur = app.paint.formats.get(&ti).copied().flatten();
        let label = |f: Option<u8>| match f {
            None => format!("As the game had it ({})", fmt_name(if matches!(orig_fmt, 8 | 9 | 10) { 5 } else { orig_fmt })),
            Some(f) => fmt_name(f).to_string(),
        };
        let mut pick = cur;
        egui::ComboBox::from_id_salt("paint-fmt").selected_text(label(cur)).show_ui(ui, |ui| {
            ui.selectable_value(&mut pick, None, label(None));
            for (f, n) in texedit::FORMATS {
                ui.selectable_value(&mut pick, Some(f), n);
            }
        }).response.on_hover_text("How the texture is stored in the model. CMPR is small; RGBA8 keeps every colour exactly but is 8 times bigger");
        if pick != cur {
            app.paint.formats.insert(ti, pick);
            bump(app);
            push(app, true);
        }
    });

    theme::section(ui, &th, "Brush", "What the brush does and how it feels", true, |ui| {
        ui.horizontal_wrapped(|ui| {
            for t in Tool::ALL {
                let help = match t {
                    Tool::Paint => "Paint with the colour (B)",
                    Tool::Erase => "Rub the layer out to see-through (E)",
                    Tool::Smudge => "Push the colours along as you drag (R)",
                    Tool::Clone => "Copy one part of the picture onto another: Alt+click where to copy from, then paint (S)",
                    Tool::Blur => "Soften",
                    Tool::Sharpen => "Crisp up",
                    Tool::Dodge => "Lighten",
                    Tool::Burn => "Darken",
                    Tool::Replace => "Change the colour but keep the light and dark",
                };
                if theme::button_icon(ui, &th, Some(tool_icon(t)), t.name(), help, app.paint.mode == Mode::Brush && app.paint.brush.tool == t, true).clicked() {
                    app.paint.brush.tool = t;
                    app.paint.mode = Mode::Brush;
                }
            }
        });
        ui.horizontal_wrapped(|ui| {
            for (m, icon, n, help) in [
                (Mode::Fill, Icon::PaintFill, "Fill", "Click to fill an area of one colour (G)"),
                (Mode::Pick, Icon::PaintPick, "Eyedropper", "Click to pick a colour (I, or Alt+click with any brush)"),
                (Mode::MoveImage, Icon::PaintMovePicture, "Move picture", "Drag the picked image layer; Shift+drag turns it; wheel scales it"),
            ] {
                if theme::button_icon(ui, &th, Some(icon), n, help, app.paint.mode == m, true).clicked() {
                    app.paint.mode = m;
                }
            }
        });
        ui.horizontal(|ui| {
            ui.label("Colour");
            colour_edit(ui, &mut app.paint.brush.color);
        });
        ui.add(egui::Slider::new(&mut app.paint.radius, 1.0..=400.0).logarithmic(true).text("size")).on_hover_text("Brush size on screen ([ and ], or Ctrl+wheel)");
        ui.add(egui::Slider::new(&mut app.paint.hardness, 0.0..=1.0).text("hardness")).on_hover_text("1 = hard edge, 0 = soft");
        ui.add(egui::Slider::new(&mut app.paint.brush.opacity, 0.0..=1.0).text("opacity")).on_hover_text("How much paint one stroke puts down");
        if matches!(app.paint.brush.tool, Tool::Smudge | Tool::Blur | Tool::Sharpen | Tool::Dodge | Tool::Burn) {
            ui.add(egui::Slider::new(&mut app.paint.brush.strength, 0.0..=1.0).text("strength")).on_hover_text("How strongly the brush works");
        }
        ui.add(egui::Slider::new(&mut app.paint.spacing, 0.02..=1.0).text("spacing")).on_hover_text("Gap between brush dabs, as part of the brush size");
        if app.paint.brush.tool == Tool::Clone {
            ui.checkbox(&mut app.paint.brush.sample_all, "Copy from everything you can see").on_hover_text("Off = copy only from the picked layer");
        }
        if app.paint.mode == Mode::Fill {
            ui.add(egui::Slider::new(&mut app.paint.tolerance, 0.0..=1.0).text("tolerance")).on_hover_text("How different a colour can be and still be filled");
        }
        ui.checkbox(&mut app.paint.mirror_x, "Mirror (X)").on_hover_text("Paint both sides of the model at once");
        ui.checkbox(&mut app.paint.show_wire, "Show faces in the flat view").on_hover_text("Draw the model's faces over the texture");
    });

    let (layers, active, can_undo, can_redo) = {
        let d = &app.paint.docs[&ti];
        let h = app.paint.history.get(&ti);
        (
            d.layers.iter().map(|l| (l.name.clone(), l.visible, l.opacity, l.blend, l.lock_alpha, l.placed.is_some())).collect::<Vec<_>>(),
            d.active,
            h.and_then(|h| h.can_undo().map(String::from)),
            h.and_then(|h| h.can_redo().map(String::from)),
        )
    };
    theme::section(ui, &th, "Layers", "Stack of pictures, top one first, like Photoshop", true, |ui| {
        ui.horizontal_wrapped(|ui| {
            if b(ui, "+ Layer", "Add an empty layer above the picked one") {
                record(app, ti, "Add layer");
                if let Some(d) = app.paint.docs.get_mut(&ti) {
                    let n = d.layers.len();
                    d.add_layer(&format!("Layer {n}"));
                }
                bump(app);
            }
            if b(ui, "+ Picture…", "Add a PNG or JPG as its own layer (then drag it into place)") {
                import_image(app, ti);
            }
        });
        let mut action: Option<(&str, usize)> = None;
        for i in (0..layers.len()).rev() {
            let (name, vis, _, blend, _, placed) = &layers[i];
            ui.horizontal(|ui| {
                let mut v = *vis;
                if ui.checkbox(&mut v, "").on_hover_text("Show or hide this layer").changed() {
                    action = Some(("toggle", i));
                }
                let label = format!("{}{}", if *placed { "🖼 " } else { "" }, name);
                if theme::button(ui, &th, &label, &format!("Pick this layer ({})", blend.name()), i == active, true).clicked() {
                    action = Some(("pick", i));
                }
            });
        }
        if let Some((what, i)) = action {
            if let Some(d) = app.paint.docs.get_mut(&ti) {
                match what {
                    "toggle" => d.layers[i].visible = !d.layers[i].visible,
                    _ => d.active = i,
                }
            }
            bump(app);
            push(app, true);
        }
        if let Some((name, _, op, blend, lock, placed)) = layers.get(active).cloned() {
            ui.separator();
            let mut nm = name.clone();
            let mut o = op;
            let mut bl = blend;
            let mut lk = lock;
            ui.horizontal(|ui| {
                ui.label("Name");
                ui.text_edit_singleline(&mut nm);
            });
            ui.add(egui::Slider::new(&mut o, 0.0..=1.0).text("opacity")).on_hover_text("How see-through the whole layer is");
            egui::ComboBox::from_label("Blend").selected_text(bl.name()).show_ui(ui, |ui| {
                for m in Blend::ALL {
                    ui.selectable_value(&mut bl, m, m.name());
                }
            }).response.on_hover_text("How the layer mixes with the ones under it");
            ui.checkbox(&mut lk, "Lock see-through").on_hover_text("Paint only where this layer already has something");
            if nm != name || o != op || bl != blend || lk != lock {
                if let Some(l) = app.paint.docs.get_mut(&ti).and_then(|d| d.layers.get_mut(active)) {
                    l.name = nm;
                    l.opacity = o;
                    l.blend = bl;
                    l.lock_alpha = lk;
                }
                bump(app);
                push(app, false);
            }
            if placed {
                if let Some(d) = app.paint.docs.get_mut(&ti) {
                    let mut ch = false;
                    if let Some(pl) = d.layers.get_mut(active).and_then(|l| l.placed.as_mut()) {
                        ui.colored_label(th.text_dim, "Picture: stays adjustable until you paint on it");
                        let mut s = pl.scale[0];
                        let mut a = pl.angle.to_degrees();
                        ch |= ui.add(egui::Slider::new(&mut s, 0.01..=64.0).logarithmic(true).text("scale")).changed();
                        ch |= ui.add(egui::Slider::new(&mut a, -180.0..=180.0).text("turn°")).changed();
                        for (k, n) in ["crop left", "crop top", "crop right", "crop bottom"].iter().enumerate() {
                            ch |= ui.add(egui::Slider::new(&mut pl.crop[k], 0.0..=1.0).text(*n)).changed();
                        }
                        if ch {
                            let ratio = pl.scale[1] / pl.scale[0].max(1e-6);
                            pl.scale = [s, s * ratio];
                            pl.angle = a.to_radians();
                        }
                    }
                    if ch {
                        d.render_placed(active);
                        bump(app);
                        push(app, false);
                    }
                }
            }
            ui.horizontal_wrapped(|ui| {
                let n = layers.len();
                for (op, help, ok) in [
                    ("Up", "Move the layer up", active + 1 < n),
                    ("Down", "Move the layer down", active > 0),
                    ("Duplicate", "Copy the layer", true),
                    ("Merge down", "Fold this layer into the one under it", active > 0),
                    ("Delete", "Remove the layer", n > 1),
                ] {
                    if theme::button(ui, &th, op, help, false, ok).clicked() {
                        record(app, ti, op);
                        if let Some(d) = app.paint.docs.get_mut(&ti) {
                            match op {
                                "Up" => d.move_layer(active, true),
                                "Down" => d.move_layer(active, false),
                                "Duplicate" => d.duplicate_layer(active),
                                "Merge down" => d.merge_down(active),
                                _ => d.remove_layer(active),
                            }
                        }
                        bump(app);
                        push(app, true);
                    }
                }
            });
        }
        ui.horizontal_wrapped(|ui| {
            if theme::button_icon(ui, &th, Some(Icon::Undo), "Undo", &format!("Undo {} (Ctrl+Z)", can_undo.as_deref().unwrap_or("-")), false, can_undo.is_some()).clicked() {
                undo(app, false);
            }
            if theme::button_icon(ui, &th, Some(Icon::Redo), "Redo", &format!("Redo {} (Ctrl+Shift+Z)", can_redo.as_deref().unwrap_or("-")), false, can_redo.is_some()).clicked() {
                undo(app, true);
            }
        });
    });

    theme::section(ui, &th, "Save", "Keeping your painting", true, |ui| {
        ui.colored_label(th.text_dim, "The painting is already in the model: save it from the Shape tab or with the archive (View → Save).");
        ui.horizontal_wrapped(|ui| {
            if b(ui, "Save layers…", "Keep every layer in a .cubpaint file so you can carry on painting later") {
                save_layers(app);
            }
            if b(ui, "Open layers…", "Carry on from a .cubpaint file") {
                open_layers(app);
            }
            if b(ui, "Export PNG…", "Save this texture, flattened, as a PNG") {
                export_png(app, ti);
            }
        });
    });
    if !app.paint.msg.is_empty() {
        ui.colored_label(th.text_dim, &app.paint.msg);
    }
}

fn fmt_name(f: u8) -> &'static str {
    texedit::FORMATS.iter().find(|x| x.0 == f).map(|x| x.1).unwrap_or("?")
}

fn tool_icon(t: Tool) -> Icon {
    match t {
        Tool::Paint => Icon::PaintBrush,
        Tool::Erase => Icon::PaintErase,
        Tool::Smudge => Icon::PaintSmudge,
        Tool::Clone => Icon::PaintClone,
        Tool::Blur => Icon::PaintBlur,
        Tool::Sharpen => Icon::PaintSharpen,
        Tool::Dodge => Icon::PaintDodge,
        Tool::Burn => Icon::PaintBurn,
        Tool::Replace => Icon::PaintReplace,
    }
}
