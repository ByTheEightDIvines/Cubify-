use std::sync::Arc;

use cubify_formats::{bmd, bmdedit};
use cubify_mesh::{self as mesh, tools, Falloff, History, Mesh, Proportional, SelMode, Transform, Xform, V3};
use eframe::egui::{self, Color32, Pos2, Stroke};

use crate::theme;
use crate::App;
use crate::icons::Icon;

#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub enum Tool {
    #[default]
    Select,
    Brush,
    Knife,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Move,
    Rotate,
    Scale,
}

struct Drag {
    kind: Kind,
    axis: Option<usize>,
    start: Pos2,
    t: Transform,
    before: Mesh,
    label: &'static str,
    by_gizmo: bool,
    last_angle: std::cell::Cell<Option<f32>>,
    turned: std::cell::Cell<f32>,
}

pub struct Session {
    pub model: String,
    pub(crate) original: Vec<u8>,
    pub(crate) bmd: bmd::Bmd,
    pub(crate) template: bmdedit::EditModel,
    pub mesh: Mesh,
    pub history: History,
    pub(crate) revision: u64,
    shown: u64,
    pub archive: Option<(String, String)>,
    pub textures: std::collections::HashMap<usize, cubify_formats::texedit::NewTexture>,
}

pub struct ShapeState {
    pub session: Option<Session>,
    pub prop: Proportional,
    pub x_mirror: bool,
    pub tool: Tool,
    pub brush: f32,
    pub inset: f32,
    pub merge_dist: f32,
    pub smooth: f32,
    pub bevel: f32,
    pub cuts: usize,
    pub slide: f32,
    drag: Option<Drag>,
    box_start: Option<Pos2>,
    confirm_delete: bool,
    pub msg: String,
    pub uv_tab: bool,
    pub assign_mat: String,
}

impl Default for ShapeState {
    fn default() -> Self {
        Self {
            session: None,
            prop: Proportional::default(),
            x_mirror: false,
            tool: Tool::Select,
            brush: 30.0,
            inset: 2.0,
            merge_dist: 0.5,
            smooth: 0.5,
            bevel: 2.0,
            cuts: 1,
            slide: 0.5,
            drag: None,
            box_start: None,
            confirm_delete: false,
            msg: String::new(),
            uv_tab: false,
            assign_mat: String::new(),
        }
    }
}

const AXES: [(V3, Color32, &str); 3] = [
    ([1.0, 0.0, 0.0], Color32::from_rgb(230, 60, 60), "X"),
    ([0.0, 1.0, 0.0], Color32::from_rgb(70, 200, 70), "Y"),
    ([0.0, 0.0, 1.0], Color32::from_rgb(70, 120, 240), "Z"),
];

pub fn begin(app: &mut App, model: &str) -> Result<(), String> {
    let v = app.view.as_ref().ok_or("nothing is open")?;
    let gm = v.models.iter().find(|m| m.name == model).ok_or_else(|| format!("no model {model}"))?;
    let original = gm.file.as_ref().clone();
    let bmd = bmd::read(&original, model).map_err(|e| e.to_string())?;
    let template = bmdedit::EditModel::from_bmd(&bmd).map_err(|e| e.to_string())?;
    let mesh = Mesh::from_edit(&template);
    let archive = model.rsplit_once(':').map(|(a, p)| (a.to_string(), p.to_string())).filter(|(a, p)| !p.contains(':') && app.archives.iter().any(|(n, _)| n == a));
    app.shape.msg = format!("Editing {model}: {} points, {} faces", mesh.points.len(), mesh.tris.len());
    app.shape.session = Some(Session { model: model.to_string(), original, bmd, template, mesh, history: History::default(), revision: 0, shown: 0, archive, textures: Default::default() });
    Ok(())
}

/// Starts editing a model that isn't in the view yet (a new one): it's shown at the next refresh.
pub fn begin_bytes(app: &mut App, model: &str, original: Vec<u8>, empty: bool) -> Result<(), String> {
    let bmd = bmd::read(&original, model).map_err(|e| e.to_string())?;
    let template = bmdedit::EditModel::from_bmd(&bmd).map_err(|e| e.to_string())?;
    let mut mesh = Mesh::from_edit(&template);
    if empty {
        // the template's one triangle only carries the material and the facing: start with nothing
        Arc::make_mut(&mut mesh.tris).clear();
        mesh.compact();
    }
    app.shape.msg = format!("New model {model}: add a mesh (Shift+A) or points (Ctrl+right-click)");
    app.shape.session = Some(Session { model: model.to_string(), original, bmd, template, mesh, history: History::default(), revision: 1, shown: 0, archive: None, textures: Default::default() });
    Ok(())
}

pub fn ship(bytes: Vec<u8>, original: Option<&[u8]>) -> Result<(Vec<u8>, String), String> {
    let (out, rep) = cubify_formats::check::failsafe(&bytes, original).map_err(|e| format!("the TP checklist couldn't read the model: {e}"))?;
    if !rep.is_clean() {
        return Err(format!("not saved: {}", rep.summary()));
    }
    let mut line = rep.summary();
    if !rep.notes.is_empty() {
        line.push_str(&format!(" (notes: {})", rep.notes.join("; ")));
    }
    Ok((out, line))
}

impl Session {
    pub fn bytes(&self) -> Result<Vec<u8>, String> {
        let mut edit = self.mesh.to_edit(&self.template);
        // a model can't be written with no faces: keep one zero-size triangle so it stays in the view (and in Save)
        if let Some(sh) = edit.shapes.first_mut().filter(|_| self.mesh.tris.is_empty()) {
            let v = bmdedit::EditVertex { pos: [0.0; 3], nrm: [0.0, 1.0, 0.0], c0: [1.0; 4], c1: [1.0; 4], uv: [[0.0; 2]; 8], skin: bmdedit::Skin::Rigid(0) };
            sh.verts = vec![v.clone(), v.clone(), v];
            sh.tris = vec![[0, 1, 2]];
        }
        let out = bmdedit::write(&self.original, &self.bmd, &edit).map_err(|e| e.to_string())?;
        if self.textures.is_empty() {
            return Ok(out);
        }
        let b = bmd::read(&out, &self.model).map_err(|e| e.to_string())?;
        cubify_formats::texedit::replace_textures(&out, &b, &self.textures).map_err(|e| e.to_string())
    }
    pub(crate) fn changed(&mut self) {
        self.revision += 1;
    }
}

pub fn refresh(app: &mut App, rs: &eframe::egui_wgpu::RenderState) {
    let Some(s) = app.shape.session.as_mut() else { return };
    if s.revision == s.shown || app.shape.drag.is_some() {
        return;
    }
    s.shown = s.revision;
    match s.bytes() {
        Ok(bytes) => {
            let name = s.model.clone();
            app.edited_models.insert(name.clone(), bytes.clone());
            if let Some(v) = app.view.as_mut() {
                v.models.retain(|m| m.name != name);
            }
            app.read_model(name, bytes);
            app.flush(rs);
        }
        Err(e) => app.shape.msg = format!("Can't write the model: {e}"),
    }
}

pub(crate) fn record(s: &mut Session, label: &str) {
    let m = s.mesh.clone();
    s.history.push(label, &m);
}

struct ViewGeom {
    rect: egui::Rect,
    w: f32,
    h: f32,
}

impl ViewGeom {
    fn to_screen(&self, app: &App, p: V3) -> Option<Pos2> {
        let (q, front) = app.camera.project(p, self.w, self.h);
        front.then(|| self.rect.min + egui::vec2(q[0], q[1]))
    }
}

fn visible_points(app: &App, m: &Mesh) -> Vec<bool> {
    let eye = app.camera.eye();
    let mut vis = vec![false; m.points.len()];
    for t in m.tris.iter() {
        let p = m.tri_points(t);
        let c = mesh::scale(mesh::add(mesh::add(m.points[p[0] as usize], m.points[p[1] as usize]), m.points[p[2] as usize]), 1.0 / 3.0);
        if mesh::dot(m.tri_normal(t), mesh::sub(eye, c)) > 0.0 {
            p.iter().for_each(|&q| vis[q as usize] = true);
        }
    }
    vis
}

pub fn view_input(app: &mut App, ctx: &egui::Context, rect: egui::Rect, resp: &egui::Response) {
    let g = ViewGeom { rect, w: rect.width(), h: rect.height() };
    let typing = ctx.wants_keyboard_input();
    let mouse = ctx.input(|i| i.pointer.hover_pos()).unwrap_or(rect.center());

    let d = resp.drag_delta();
    if resp.dragged_by(egui::PointerButton::Secondary) && app.shape.drag.is_none() {
        app.camera.orbit(d.x, d.y);
    } else if resp.dragged_by(egui::PointerButton::Middle) {
        app.camera.pan(d.x, d.y);
    }
    if resp.hovered() {
        let scroll = ctx.input(|i| i.smooth_scroll_delta.y);
        if scroll != 0.0 {
            if app.shape.drag.is_some() && app.shape.prop.on {
                app.shape.prop.radius = (app.shape.prop.radius * (1.0 + scroll * 0.002)).clamp(0.1, 100000.0);
                restart_drag_weights(app);
            } else if ctx.input(|i| i.modifiers.ctrl) && app.shape.tool == Tool::Brush {
                app.shape.brush = (app.shape.brush + scroll * 0.05).clamp(4.0, 300.0);
            } else {
                app.camera.zoom(scroll);
            }
        }
    }

    if app.shape.session.is_none() {
        if resp.clicked_by(egui::PointerButton::Primary) {
            let q = mouse - rect.min;
            let (o, dir) = app.camera.ray(q.x, q.y, g.w, g.h);
            let hit = app.view.as_ref().and_then(|v| v.pick(o, dir)).and_then(|h| app.view.as_ref().map(|v| v.models[h.0].name.clone()));
            if let Some(name) = hit {
                if let Err(e) = begin(app, &name) {
                    app.shape.msg = e;
                }
            }
        }
        return;
    }

    if app.shape.drag.is_some() {
        drag_update(app, ctx, &g, mouse, resp, typing);
        return;
    }

    if resp.drag_started_by(egui::PointerButton::Primary) && !app.shape.uv_tab {
        if let Some(axis) = gizmo_hit(app, &g, resp.interact_pointer_pos().unwrap_or(mouse)) {
            start_drag(app, Kind::Move, Some(axis), resp.interact_pointer_pos().unwrap_or(mouse), "Move", true);
            return;
        }
    }

    if !typing && resp.hovered() {
        if app.shape.uv_tab {
            select_keys(app, ctx);
        } else {
            keys(app, ctx, mouse);
        }
        if app.shape.drag.is_some() {
            return;
        }
    }

    let shift = ctx.input(|i| i.modifiers.shift);
    let ctrl = ctx.input(|i| i.modifiers.ctrl);
    match app.shape.tool {
        Tool::Select => {
            if resp.drag_started_by(egui::PointerButton::Primary) {
                app.shape.box_start = resp.interact_pointer_pos();
            }
            if let (Some(a), true) = (app.shape.box_start, resp.drag_stopped_by(egui::PointerButton::Primary)) {
                let r = egui::Rect::from_two_pos(a, mouse);
                box_select(app, &g, r, shift, ctrl);
                app.shape.box_start = None;
            } else if resp.clicked_by(egui::PointerButton::Primary) {
                click_select(app, &g, mouse, shift);
            }
        }
        Tool::Knife => {
            if resp.drag_started_by(egui::PointerButton::Primary) {
                app.shape.box_start = resp.interact_pointer_pos();
            }
            if let (Some(a), true) = (app.shape.box_start, resp.drag_stopped_by(egui::PointerButton::Primary)) {
                knife_cut(app, &g, a, mouse);
                app.shape.box_start = None;
            }
        }
        Tool::Brush => {
            if resp.dragged_by(egui::PointerButton::Primary) || resp.clicked_by(egui::PointerButton::Primary) {
                let started = resp.drag_started_by(egui::PointerButton::Primary) || resp.clicked_by(egui::PointerButton::Primary);
                brush_select(app, &g, mouse, ctrl, started);
            }
        }
    }
}

pub fn frame_selection(app: &mut App) {
    if let Some(s) = &app.shape.session {
        let (lo, hi) = bounds(&s.mesh, true);
        app.camera.frame(lo, hi);
    }
}

fn mode_keys(app: &mut App, ctx: &egui::Context) -> bool {
    use egui::Key;
    let mods = ctx.input(|i| i.modifiers.command || i.modifiers.alt || i.modifiers.shift);
    if mods {
        return false;
    }
    for (d, key, md) in [(1, Key::Num1, SelMode::Vertex), (2, Key::Num2, SelMode::Edge), (3, Key::Num3, SelMode::Face)] {
        if ctx.input(|i| i.key_pressed(key)) && !app.numpad.digit_down(d) {
            if let Some(s) = app.shape.session.as_mut() {
                s.mesh.mode = md;
            }
            return true;
        }
    }
    false
}

pub(crate) fn select_keys(app: &mut App, ctx: &egui::Context) {
    use egui::Key;
    if mode_keys(app, ctx) {
        return;
    }
    let (shift, ctrl, alt) = ctx.input(|i| (i.modifiers.shift, i.modifiers.command, i.modifiers.alt));
    let k = |key: Key| ctx.input(|i| i.key_pressed(key));
    if ctrl && k(Key::Z) {
        if shift {
            redo(app);
        } else {
            undo(app);
        }
    } else if ctrl && k(Key::Y) {
        redo(app);
    } else if ctrl && k(Key::I) {
        select_op(app, "Invert");
    } else if alt && k(Key::A) {
        select_op(app, "None");
    } else if k(Key::A) {
        select_op(app, "All");
    } else if k(Key::L) {
        select_op(app, "Linked");
    } else if ctrl && (k(Key::Plus) || k(Key::Equals)) {
        select_op(app, "Grow");
    } else if ctrl && k(Key::Minus) {
        select_op(app, "Shrink");
    } else if k(Key::Home) {
        if let Some(s) = &app.shape.session {
            let (lo, hi) = bounds(&s.mesh, true);
            app.camera.frame(lo, hi);
        }
    } else if k(Key::Escape) {
        app.shape.box_start = None;
    }
}

fn keys(app: &mut App, ctx: &egui::Context, mouse: Pos2) {
    use egui::Key;
    if mode_keys(app, ctx) {
        return;
    }
    let (shift, ctrl, alt) = ctx.input(|i| (i.modifiers.shift, i.modifiers.command, i.modifiers.alt));
    let k = |key: Key| ctx.input(|i| i.key_pressed(key));
    if ctrl && k(Key::Z) {
        if shift {
            redo(app);
        } else {
            undo(app);
        }
        return;
    }
    if ctrl && k(Key::Y) {
        redo(app);
        return;
    }
    if ctrl && k(Key::R) {
        run_tool(app, "Loop cut");
        return;
    }
    if ctrl && k(Key::B) {
        run_tool(app, if shift { "Bevel corners" } else { "Bevel edges" });
        return;
    }
    if k(Key::G) {
        start_drag(app, Kind::Move, None, mouse, "Move", false);
    } else if k(Key::R) {
        start_drag(app, Kind::Rotate, None, mouse, "Rotate", false);
    } else if k(Key::S) {
        start_drag(app, Kind::Scale, None, mouse, "Scale", false);
    } else if k(Key::E) {
        let faces = app.shape.session.as_ref().is_some_and(|s| !s.mesh.selected_faces().is_empty());
        run_tool(app, "Extrude");
        if faces {
            start_drag_along_normal(app, mouse);
        } else {
            // edges and points move freely, as Blender's do
            start_drag(app, Kind::Move, None, mouse, "Extrude", false);
        }
    } else if k(Key::I) && !ctrl {
        run_tool(app, "Inset");
    } else if ctrl && k(Key::I) {
        select_op(app, "Invert");
    } else if k(Key::F) {
        run_tool(app, "Fill");
    } else if k(Key::M) {
        run_tool(app, "Merge at centre");
    } else if k(Key::X) || k(Key::Delete) {
        app.shape.confirm_delete = true;
    } else if shift && k(Key::D) {
        run_tool(app, "Duplicate");
        start_drag(app, Kind::Move, None, mouse, "Move", false);
    } else if k(Key::O) {
        app.shape.prop.on = !app.shape.prop.on;
    } else if shift && k(Key::A) {
        app.create.add_menu = Some(mouse);
    } else if alt && k(Key::A) {
        select_op(app, "None");
    } else if k(Key::A) {
        select_op(app, "All");
    } else if k(Key::L) {
        select_op(app, "Linked");
    } else if ctrl && (k(Key::Plus) || k(Key::Equals)) {
        select_op(app, "Grow");
    } else if ctrl && k(Key::Minus) {
        select_op(app, "Shrink");
    } else if k(Key::Home) {
        if let Some(s) = &app.shape.session {
            let (lo, hi) = bounds(&s.mesh, true);
            app.camera.frame(lo, hi);
        }
    } else if k(Key::Escape) {
        app.shape.box_start = None;
    }
}

fn bounds(m: &Mesh, selection_first: bool) -> (V3, V3) {
    let sel = m.selected();
    let pts: Vec<V3> = if selection_first && !sel.is_empty() { sel.iter().map(|&p| m.points[p as usize]).collect() } else { m.points.to_vec() };
    let (mut lo, mut hi) = ([f32::MAX; 3], [f32::MIN; 3]);
    for p in pts {
        for k in 0..3 {
            lo[k] = lo[k].min(p[k]);
            hi[k] = hi[k].max(p[k]);
        }
    }
    (lo, hi)
}

fn click_select(app: &mut App, g: &ViewGeom, mouse: Pos2, shift: bool) {
    let mode = app.shape.session.as_ref().map(|s| s.mesh.mode).unwrap_or_default();
    let q = mouse - g.rect.min;
    let (o, dir) = app.camera.ray(q.x, q.y, g.w, g.h);
    let model = app.shape.session.as_ref().map(|s| s.model.clone()).unwrap_or_default();
    let hit = app.view.as_ref().and_then(|v| v.pick(o, dir)).filter(|h| app.view.as_ref().is_some_and(|v| v.models[h.0].name == model)).map(|h| [o[0] + dir[0] * h.3, o[1] + dir[1] * h.3, o[2] + dir[2] * h.3]);
    let Some(s) = app.shape.session.as_ref() else { return };
    let m = &s.mesh;
    let vis = visible_points(app, m);
    let mut picked: Vec<u32> = Vec::new();
    if let Some(hp) = hit {
        let near_tri = m
            .tris
            .iter()
            .min_by(|a, b| {
                let c = |t: &mesh::Tri| {
                    let p = m.tri_points(t);
                    let cen = mesh::scale(mesh::add(mesh::add(m.points[p[0] as usize], m.points[p[1] as usize]), m.points[p[2] as usize]), 1.0 / 3.0);
                    mesh::len(mesh::sub(cen, hp))
                };
                c(a).partial_cmp(&c(b)).unwrap_or(std::cmp::Ordering::Equal)
            })
            .copied();
        if let Some(t) = near_tri {
            let p = m.tri_points(&t);
            match mode {
                SelMode::Face => picked = p.to_vec(),
                SelMode::Edge => {
                    let mut best = (f32::MAX, [p[0], p[1]]);
                    for k in 0..3 {
                        let (a, b) = (p[k], p[(k + 1) % 3]);
                        if let (Some(sa), Some(sb)) = (g.to_screen(app, m.points[a as usize]), g.to_screen(app, m.points[b as usize])) {
                            let d = seg_dist(mouse, sa, sb);
                            if d < best.0 {
                                best = (d, [a, b]);
                            }
                        }
                    }
                    picked = best.1.to_vec();
                }
                SelMode::Vertex => {
                    let best = p.iter().copied().min_by(|&a, &b| {
                        let d = |x: u32| g.to_screen(app, m.points[x as usize]).map(|s| s.distance(mouse)).unwrap_or(f32::MAX);
                        d(a).partial_cmp(&d(b)).unwrap_or(std::cmp::Ordering::Equal)
                    });
                    picked = best.into_iter().collect();
                }
            }
        }
    } else {
        let mut best = (16.0f32, None);
        for (i, &p) in m.points.iter().enumerate() {
            if !vis[i] {
                continue;
            }
            if let Some(sp) = g.to_screen(app, p) {
                let d = sp.distance(mouse);
                if d < best.0 {
                    best = (d, Some(i as u32));
                }
            }
        }
        picked = best.1.into_iter().collect();
    }
    let Some(s) = app.shape.session.as_mut() else { return };
    record(s, "Select");
    if shift && !picked.is_empty() && picked.iter().all(|&p| s.mesh.sel[p as usize]) {
        s.mesh.deselect(&picked);
    } else {
        s.mesh.set_selection(&picked, shift);
    }
}

fn knife_cut(app: &mut App, g: &ViewGeom, a: Pos2, b: Pos2) {
    if a.distance(b) < 4.0 {
        return;
    }
    let (qa, qb) = (a - g.rect.min, b - g.rect.min);
    let (eye, da) = app.camera.ray(qa.x, qa.y, g.w, g.h);
    let (_, db) = app.camera.ray(qb.x, qb.y, g.w, g.h);
    let Some(s) = app.shape.session.as_mut() else { return };
    let before = s.mesh.clone();
    let n = tools::knife(&mut s.mesh, eye, da, db);
    if n > 0 {
        s.history.push("Knife", &before);
        s.changed();
        app.shape.msg = format!("Knife: {n} faces cut");
    } else {
        app.shape.msg = "Knife: the line didn't cross any face facing you".into();
    }
}

fn seg_dist(p: Pos2, a: Pos2, b: Pos2) -> f32 {
    let ab = b - a;
    let t = ((p - a).dot(ab) / ab.length_sq().max(1e-6)).clamp(0.0, 1.0);
    p.distance(a + ab * t)
}

fn box_select(app: &mut App, g: &ViewGeom, r: egui::Rect, add: bool, remove: bool) {
    let Some(s) = app.shape.session.as_ref() else { return };
    let vis = visible_points(app, &s.mesh);
    let inside: Vec<u32> = s.mesh.points.iter().enumerate().filter(|(i, &p)| vis[*i] && g.to_screen(app, p).is_some_and(|q| r.contains(q))).map(|(i, _)| i as u32).collect();
    let Some(s) = app.shape.session.as_mut() else { return };
    record(s, "Box select");
    if remove {
        s.mesh.deselect(&inside);
    } else {
        s.mesh.set_selection(&inside, add);
    }
}

fn brush_select(app: &mut App, g: &ViewGeom, mouse: Pos2, remove: bool, started: bool) {
    let r = app.shape.brush;
    let Some(s) = app.shape.session.as_ref() else { return };
    let vis = visible_points(app, &s.mesh);
    let inside: Vec<u32> = s.mesh.points.iter().enumerate().filter(|(i, &p)| vis[*i] && g.to_screen(app, p).is_some_and(|q| q.distance(mouse) <= r)).map(|(i, _)| i as u32).collect();
    let Some(s) = app.shape.session.as_mut() else { return };
    if started {
        record(s, "Brush select");
    }
    if remove {
        s.mesh.deselect(&inside);
    } else {
        s.mesh.set_selection(&inside, true);
    }
}

fn gizmo_axes(app: &App, g: &ViewGeom) -> Option<(Pos2, [(Pos2, Color32, &'static str); 3])> {
    let s = app.shape.session.as_ref()?;
    if s.mesh.selected_count() == 0 {
        return None;
    }
    let pv = s.mesh.pivot();
    let c = g.to_screen(app, pv)?;
    let scale = mesh::len(mesh::sub(app.camera.eye(), pv)) * 0.12;
    let mut out = [(c, Color32::WHITE, ""); 3];
    for (k, (ax, col, name)) in AXES.iter().enumerate() {
        let tip = g.to_screen(app, mesh::add(pv, mesh::scale(*ax, scale)))?;
        out[k] = (tip, *col, name);
    }
    Some((c, out))
}

fn gizmo_hit(app: &App, g: &ViewGeom, p: Pos2) -> Option<usize> {
    let (c, axes) = gizmo_axes(app, g)?;
    let mut best = (9.0f32, None);
    for (k, (tip, _, _)) in axes.iter().enumerate() {
        let d = seg_dist(p, c, *tip);
        if d < best.0 {
            best = (d, Some(k));
        }
    }
    best.1
}

fn start_drag(app: &mut App, kind: Kind, axis: Option<usize>, mouse: Pos2, label: &'static str, by_gizmo: bool) {
    let prop = app.shape.prop;
    let mirror = app.shape.x_mirror;
    let Some(s) = app.shape.session.as_ref() else { return };
    if s.mesh.selected_count() == 0 {
        app.shape.msg = "Select something first".into();
        return;
    }
    let t = s.mesh.begin_transform(&prop, mirror, None);
    let before = s.mesh.clone();
    app.shape.drag = Some(Drag { kind, axis, start: mouse, t, before, label, by_gizmo, last_angle: Default::default(), turned: Default::default() });
}

fn start_drag_along_normal(app: &mut App, mouse: Pos2) {
    let n = app.shape.session.as_ref().map(|s| s.mesh.selection_normal()).unwrap_or([0.0, 1.0, 0.0]);
    let axis = (0..3).max_by(|&a, &b| n[a].abs().partial_cmp(&n[b].abs()).unwrap_or(std::cmp::Ordering::Equal));
    start_drag(app, Kind::Move, axis, mouse, "Extrude", false);
}

fn restart_drag_weights(app: &mut App) {
    let prop = app.shape.prop;
    let mirror = app.shape.x_mirror;
    if let (Some(d), Some(s)) = (app.shape.drag.as_mut(), app.shape.session.as_mut()) {
        s.mesh.cancel(&d.t);
        d.t = s.mesh.begin_transform(&prop, mirror, None);
    }
}

fn drag_update(app: &mut App, ctx: &egui::Context, g: &ViewGeom, mouse: Pos2, resp: &egui::Response, typing: bool) {
    use egui::Key;
    if !typing {
        for (k, key) in [Key::X, Key::Y, Key::Z].iter().enumerate() {
            if ctx.input(|i| i.key_pressed(*key)) {
                if let Some(d) = app.shape.drag.as_mut() {
                    d.axis = if d.axis == Some(k) { None } else { Some(k) };
                }
            }
        }
    }
    let cancel = ctx.input(|i| i.key_pressed(Key::Escape)) || resp.clicked_by(egui::PointerButton::Secondary);
    let by_gizmo = app.shape.drag.as_ref().is_some_and(|d| d.by_gizmo);
    let confirm = if by_gizmo {
        resp.drag_stopped_by(egui::PointerButton::Primary) || !ctx.input(|i| i.pointer.primary_down())
    } else {
        ctx.input(|i| i.key_pressed(Key::Enter)) || resp.clicked_by(egui::PointerButton::Primary)
    };
    let Some(d) = app.shape.drag.as_ref() else { return };
    let pv = d.before.pivot();
    let mut x = xform_for(app, g, d, pv, mouse);
    let snap = ctx.input(|i| i.modifiers.ctrl) && d.kind == Kind::Move;
    if snap {
        if let Some(target) = snap_target(app, g, &d.before, mouse) {
            x = Xform::Move(mesh::sub(target, pv));
        }
    }
    let Some(s) = app.shape.session.as_mut() else { return };
    let d = app.shape.drag.as_ref().expect("drag");
    s.mesh.preview(&d.t, x);
    if cancel {
        s.mesh.cancel(&d.t);
        app.shape.drag = None;
        app.shape.msg = "Cancelled".into();
    } else if confirm {
        let d = app.shape.drag.take().expect("drag");
        s.history.push(d.label, &d.before);
        s.changed();
        app.shape.msg = format!("{} done", d.label);
    }
}

fn snap_target(app: &App, g: &ViewGeom, before: &Mesh, mouse: Pos2) -> Option<V3> {
    let vis = visible_points(app, before);
    let mut best = (20.0f32, None);
    for (i, &p) in before.points.iter().enumerate() {
        if before.sel[i] || !vis[i] {
            continue;
        }
        if let Some(q) = g.to_screen(app, p) {
            let dd = q.distance(mouse);
            if dd < best.0 {
                best = (dd, Some(p));
            }
        }
    }
    best.1
}

fn xform_for(app: &App, g: &ViewGeom, d: &Drag, pivot: V3, mouse: Pos2) -> Xform {
    let (_, right, up) = app.camera.basis();
    let world_per_px = app.camera.world_per_px(pivot, g.h);
    let delta = mouse - d.start;
    let c = g.to_screen(app, pivot).unwrap_or(g.rect.center());
    match d.kind {
        Kind::Move => {
            let free = mesh::add(mesh::scale(right, delta.x * world_per_px), mesh::scale(up, -delta.y * world_per_px));
            match d.axis {
                None => Xform::Move(free),
                Some(k) => {
                    let ax = AXES[k].0;
                    let tip = g.to_screen(app, mesh::add(pivot, ax)).unwrap_or(c);
                    let sdir = tip - c;
                    let per = sdir.length().max(1e-4);
                    let amount = delta.dot(sdir / per) / per;
                    Xform::Move(mesh::scale(ax, amount))
                }
            }
        }
        Kind::Rotate => {
            let a1 = (mouse - c).angle();
            let a0 = d.last_angle.get().unwrap_or_else(|| (d.start - c).angle());
            let mut step = a1 - a0;
            while step > std::f32::consts::PI {
                step -= std::f32::consts::TAU;
            }
            while step < -std::f32::consts::PI {
                step += std::f32::consts::TAU;
            }
            d.last_angle.set(Some(a1));
            d.turned.set(d.turned.get() + step);
            let (f, _, _) = app.camera.basis();
            let axis = match d.axis {
                Some(k) => AXES[k].0,
                None => mesh::scale(f, -1.0),
            };
            Xform::Rotate(axis, -d.turned.get())
        }
        Kind::Scale => {
            let r0 = (d.start - c).length().max(4.0);
            let k = (mouse - c).length() / r0;
            match d.axis {
                None => Xform::Scale([k, k, k]),
                Some(a) => {
                    let mut s = [1.0; 3];
                    s[a] = k;
                    Xform::Scale(s)
                }
            }
        }
    }
}

pub fn paint_overlay(app: &App, ui: &egui::Ui, rect: egui::Rect, mouse: Option<Pos2>) {
    let Some(s) = app.shape.session.as_ref() else {
        let t = app.themes.theme();
        ui.painter().text(rect.center_top() + egui::vec2(0.0, 24.0), egui::Align2::CENTER_TOP, "Click a model to edit its shape", egui::TextStyle::Body.resolve(ui.style()), t.title_text);
        return;
    };
    let g = ViewGeom { rect, w: rect.width(), h: rect.height() };
    let m = &s.mesh;
    let p = ui.painter_at(rect);
    let eye = app.camera.eye();
    let scr: Vec<Option<Pos2>> = m.points.iter().map(|&q| g.to_screen(app, q)).collect();
    let mut vis = vec![false; m.points.len()];
    let wire = Color32::from_rgba_unmultiplied(20, 20, 30, 150);
    let sel_col = Color32::from_rgb(255, 160, 40);
    let sel_face = Color32::from_rgba_unmultiplied(255, 160, 40, 50);
    let many = m.tris.len() > 60000;
    let fill_at = p.add(egui::Shape::Noop);
    let mut fill = egui::Mesh::default();
    for t in m.tris.iter() {
        let pt = m.tri_points(t);
        let c = mesh::scale(mesh::add(mesh::add(m.points[pt[0] as usize], m.points[pt[1] as usize]), m.points[pt[2] as usize]), 1.0 / 3.0);
        if mesh::dot(m.tri_normal(t), mesh::sub(eye, c)) <= 0.0 {
            continue;
        }
        let (Some(a), Some(b), Some(c2)) = (scr[pt[0] as usize], scr[pt[1] as usize], scr[pt[2] as usize]) else { continue };
        pt.iter().for_each(|&q| vis[q as usize] = true);
        let fsel = pt.iter().all(|&q| m.sel[q as usize]);
        if fsel {
            theme::push_tri(&mut fill, [a, b, c2], sel_face);
        }
        if !many || fsel {
            for (x, y, i, j) in [(a, b, 0, 1), (b, c2, 1, 2), (c2, a, 2, 0)] {
                let es = m.sel[pt[i] as usize] && m.sel[pt[j] as usize];
                p.line_segment([x, y], Stroke::new(if es { 1.5 } else { 1.0 }, if es { sel_col } else { wire }));
            }
        }
    }
    p.set(fill_at, egui::Shape::mesh(fill));
    if m.mode == SelMode::Vertex {
        for (i, q) in scr.iter().enumerate() {
            if let (true, Some(q)) = (vis[i], q) {
                let on = m.sel[i];
                p.rect_filled(egui::Rect::from_center_size(*q, egui::vec2(if on { 5.0 } else { 3.0 }, if on { 5.0 } else { 3.0 })), 0.0, if on { sel_col } else { Color32::BLACK });
            }
        }
    }
    if app.shape.uv_tab {
        let seam = Stroke::new(2.0, Color32::from_rgb(230, 40, 40));
        for &(a, b) in m.seams.iter() {
            if let (true, true, Some(x), Some(y)) = (vis[a as usize], vis[b as usize], scr[a as usize], scr[b as usize]) {
                p.line_segment([x, y], seam);
            }
        }
    }
    if let Some((c, axes)) = gizmo_axes(app, &g).filter(|_| !app.shape.uv_tab) {
        let axis = app.shape.drag.as_ref().and_then(|d| d.axis);
        for (k, (tip, col, name)) in axes.iter().enumerate() {
            let w = if axis == Some(k) { 4.0 } else { 2.5 };
            p.arrow(c, *tip - c, Stroke::new(w, *col));
            p.text(*tip + (*tip - c).normalized() * 9.0, egui::Align2::CENTER_CENTER, *name, egui::FontId::proportional(13.0), *col);
        }
        if app.shape.prop.on {
            let pv = m.pivot();
            let (_, right, _) = app.camera.basis();
            if let Some(edge) = g.to_screen(app, mesh::add(pv, mesh::scale(right, app.shape.prop.radius))) {
                p.circle_stroke(c, (edge - c).length(), Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 140)));
            }
        }
        if let (Some(k), Some(d)) = (axis, app.shape.drag.as_ref()) {
            let _ = d;
            let (ax, col, _) = AXES[k];
            let pv = m.pivot();
            let far = mesh::len(mesh::sub(eye, pv)) * 4.0;
            if let (Some(a), Some(b)) = (g.to_screen(app, mesh::sub(pv, mesh::scale(ax, far))), g.to_screen(app, mesh::add(pv, mesh::scale(ax, far)))) {
                p.line_segment([a, b], Stroke::new(1.0, col));
            }
        }
    }
    if let (Some(a), Some(mz)) = (app.shape.box_start, mouse) {
        if app.shape.tool == Tool::Knife {
            p.line_segment([a, mz], Stroke::new(2.0, Color32::from_rgb(255, 230, 80)));
        } else {
            let r = egui::Rect::from_two_pos(a, mz);
            p.rect_stroke(r, 0.0, Stroke::new(1.0, Color32::WHITE), egui::StrokeKind::Inside);
        }
    }
    if app.shape.tool == Tool::Brush {
        if let Some(mz) = mouse {
            p.circle_stroke(mz, app.shape.brush, Stroke::new(1.0, Color32::WHITE));
        }
    }
    if let Some(d) = &app.shape.drag {
        let what = match d.kind {
            Kind::Move => "Move",
            Kind::Rotate => "Rotate",
            Kind::Scale => "Scale",
        };
        let lock = d.axis.map(|k| format!(" along {}", AXES[k].2)).unwrap_or_default();
        p.text(rect.left_top() + egui::vec2(10.0, 10.0), egui::Align2::LEFT_TOP, format!("{what}{lock}  —  X/Y/Z lock an axis, click or Enter keeps, Esc or right-click cancels"), egui::FontId::proportional(14.0), Color32::WHITE);
    }
}

pub(crate) fn select_op(app: &mut App, op: &str) {
    let Some(s) = app.shape.session.as_mut() else { return };
    record(s, op);
    let m = &mut s.mesh;
    match op {
        "All" => m.select_all(),
        "None" => m.select_none(),
        "Invert" => m.select_invert(),
        "Linked" => m.select_linked(),
        "Grow" => m.select_grow(),
        "Shrink" => m.select_shrink(),
        _ => {}
    }
}

pub fn run_tool(app: &mut App, name: &str) {
    let (inset, merge, smooth, bevel) = (app.shape.inset, app.shape.merge_dist, app.shape.smooth, app.shape.bevel);
    let (cuts, slide) = (app.shape.cuts, app.shape.slide);
    let eye = app.camera.eye();
    let Some(s) = app.shape.session.as_mut() else { return };
    let before = s.mesh.clone();
    let m = &mut s.mesh;
    let faces = m.selected_faces().len();
    let n_sel = m.selected_count();
    let needs_faces = matches!(name, "Inset" | "Subdivide" | "Flip" | "Duplicate" | "Delete faces");
    if needs_faces && faces == 0 {
        app.shape.msg = format!("{name}: select faces first (all the points of a face)");
        return;
    }
    if n_sel == 0 && name != "Bisect" {
        app.shape.msg = format!("{name}: select something first");
        return;
    }
    let result = match name {
        "Extrude" => {
            let (what, n) = tools::extrude(m);
            match what {
                "faces" => format!("{n} points extruded"),
                "edges" => format!("{n} points pulled out from the open edges as a new strip"),
                _ => format!("{n} points copied: move them, then Fill (F) joins them into faces"),
            }
        }
        "Inset" => format!("{} points inset", tools::inset(m, inset)),
        "Subdivide" => format!("{} faces added", tools::subdivide(m)),
        "Merge at centre" => format!("{} points merged", tools::merge_at_center(m)),
        "Merge by distance" => format!("{} points merged", tools::merge_by_distance(m, merge)),
        "Fill" => format!("{} faces made", tools::fill_toward(m, None, Some(eye)).0),
        "Flip" => format!("{} faces turned round", tools::flip(m)),
        "Smooth" => format!("{} points smoothed", tools::smooth(m, smooth, 1)),
        "Flatten" => format!("{} points flattened", tools::flatten(m)),
        "Mirror X" => format!("{} points mirrored", tools::mirror(m, 0)),
        "Mirror Y" => format!("{} points mirrored", tools::mirror(m, 1)),
        "Mirror Z" => format!("{} points mirrored", tools::mirror(m, 2)),
        "Duplicate" => format!("{} faces copied", tools::duplicate(m)),
        "Delete vertices" => format!("{} faces removed", tools::delete_vertices(m)),
        "Dissolve" => format!("{} faces made to close the holes", tools::dissolve_vertices(m)),
        "Bevel corners" => format!("{} corners bevelled", tools::bevel_vertices(m, bevel)),
        "Bevel edges" => match tools::bevel_edges(m, bevel) {
            Ok(n) => format!("{n} edges bevelled"),
            Err(e) => {
                app.shape.msg = format!("Bevel edges: {e}");
                return;
            }
        },
        "Loop cut" => match tools::loop_cut(m, cuts, slide) {
            Ok(n) => format!("cut across {n} faces"),
            Err(e) => {
                app.shape.msg = format!("Loop cut: {e}");
                return;
            }
        },
        "Delete faces" => format!("{} faces removed", tools::delete_faces(m)),
        "Bisect" => {
            let pv = if n_sel > 0 { m.pivot() } else { [0.0; 3] };
            let up = mesh::norm(mesh::cross(mesh::sub(pv, eye), [0.0, 1.0, 0.0]));
            let normal = if mesh::len(up) < 0.5 { [0.0, 1.0, 0.0] } else { mesh::norm(mesh::cross(up, mesh::sub(pv, eye))) };
            format!("{} faces cut", tools::bisect(m, pv, normal))
        }
        _ => return,
    };
    s.history.push(name, &before);
    s.changed();
    app.shape.msg = format!("{name}: {result}");
}

pub fn undo(app: &mut App) {
    if let Some(s) = app.shape.session.as_mut() {
        let mut m = s.mesh.clone();
        if let Some(l) = s.history.undo(&mut m) {
            s.mesh = m;
            s.changed();
            app.shape.msg = format!("Undid {l}");
        }
    }
}

pub fn redo(app: &mut App) {
    if let Some(s) = app.shape.session.as_mut() {
        let mut m = s.mesh.clone();
        if let Some(l) = s.history.redo(&mut m) {
            s.mesh = m;
            s.changed();
            app.shape.msg = format!("Redid {l}");
        }
    }
}

pub fn panel(app: &mut App, ui: &mut egui::Ui) {
    crate::replace::question_ui(app, ui);
    let th = app.themes.theme().clone();
    let b = |ui: &mut egui::Ui, text: &str, help: &str| theme::button(ui, &th, text, help, false, true).clicked();
    let bi = |ui: &mut egui::Ui, icon: Icon, text: &str, help: &str| theme::button_icon(ui, &th, Some(icon), text, help, false, true).clicked();

    if app.shape.session.is_none() {
        theme::title_bar(ui, &th, "Shape");
        ui.label("Click a model in the view to edit its shape, or pick one here:");
        let names: Vec<String> = app.view.as_ref().map(|v| v.models.iter().filter(|m| !m.sky && m.visible).map(|m| m.name.clone()).collect()).unwrap_or_default();
        if names.is_empty() {
            ui.colored_label(th.text_dim, "Open a model first (Open… at the top).");
        }
        for n in names {
            if b(ui, &n, "Edit this model's shape") {
                if let Err(e) = begin(app, &n) {
                    app.shape.msg = e;
                }
            }
        }
        ui.add_space(6.0);
        ui.label("Or start from nothing:");
        if b(ui, "New model", "An empty model to build in: add meshes (Shift+A), points (Ctrl+right-click), extrude and fill") {
            if let Err(e) = crate::create::new_model(app, None) {
                app.shape.msg = e;
            }
        }
        if !app.shape.msg.is_empty() {
            ui.colored_label(th.text_dim, &app.shape.msg);
        }
        crate::create::view_settings(app, ui);
        return;
    }

    let (model, pts, faces, sel, sel_faces, undo_l, redo_l, archive) = {
        let s = app.shape.session.as_ref().expect("session");
        (
            s.model.clone(),
            s.mesh.points.len(),
            s.mesh.tris.len(),
            s.mesh.selected_count(),
            s.mesh.selected_faces().len(),
            s.history.can_undo().map(|x| x.to_string()),
            s.history.can_redo().map(|x| x.to_string()),
            s.archive.clone(),
        )
    };
    theme::section(ui, &th, "Model", "The model you're editing, saving it, and stopping", true, |ui| {
        ui.label(&model);
        ui.colored_label(th.text_dim, format!("{pts} points · {faces} faces · selected {sel} points, {sel_faces} faces"));
        ui.horizontal_wrapped(|ui| {
            if theme::button_icon(ui, &th, Some(Icon::Undo), "Undo", &format!("Undo {} (Ctrl+Z)", undo_l.as_deref().unwrap_or("-")), false, undo_l.is_some()).clicked() {
                undo(app);
            }
            if theme::button_icon(ui, &th, Some(Icon::Redo), "Redo", &format!("Redo {} (Ctrl+Shift+Z)", redo_l.as_deref().unwrap_or("-")), false, redo_l.is_some()).clicked() {
                redo(app);
            }
        });
        ui.horizontal_wrapped(|ui| {
            if b(ui, "Save .bmd…", "Save the edited model as a .bmd file you choose") {
                save_file(app);
            }
            if archive.is_some() && b(ui, "Keep in archive", "Put the edited model back into its archive (then use Save in the View tab to write the archive)") {
                app.shape.msg = format!("{model} will be saved with its archive (View tab → Save)");
            }
            if b(ui, "Stop editing", "Finish editing this model (your changes stay in the view and in Save)") {
                app.shape.session = None;
                app.shape.drag = None;
            }
        });
    });
    crate::create::panel(app, ui);
    theme::section(ui, &th, "Select", "How clicking picks, and quick ways to change the selection", true, |ui| {
        ui.horizontal_wrapped(|ui| {
            let mode = app.shape.session.as_ref().map(|s| s.mesh.mode).unwrap_or_default();
            for (md, icon, label, help) in [
                (SelMode::Vertex, Icon::SelVertex, "Vertex", "Click picks single points"),
                (SelMode::Edge, Icon::SelEdge, "Edge", "Click picks the edge under the mouse"),
                (SelMode::Face, Icon::SelFace, "Face", "Click picks the face under the mouse"),
            ] {
                if theme::button_icon(ui, &th, Some(icon), label, help, mode == md, true).clicked() {
                    if let Some(s) = app.shape.session.as_mut() {
                        s.mesh.mode = md;
                    }
                }
            }
        });
        ui.horizontal_wrapped(|ui| {
            if theme::button_icon(ui, &th, Some(Icon::PickBox), "Click / box", "Click to pick, drag on empty space for a box (Shift adds, Ctrl removes)", app.shape.tool == Tool::Select, true).clicked() {
                app.shape.tool = Tool::Select;
            }
            if theme::button_icon(ui, &th, Some(Icon::PickBrush), "Brush", "Paint over points to select them (Ctrl removes; Ctrl+wheel resizes the brush)", app.shape.tool == Tool::Brush, true).clicked() {
                app.shape.tool = Tool::Brush;
            }
            if theme::button_icon(ui, &th, Some(Icon::Knife), "Knife", "Drag a line across the model to cut the faces it passes over", app.shape.tool == Tool::Knife, true).clicked() {
                app.shape.tool = Tool::Knife;
            }
        });
        if app.shape.tool == Tool::Brush {
            ui.add(egui::Slider::new(&mut app.shape.brush, 4.0..=300.0).text("brush size")).on_hover_text("The brush circle's size on screen");
        }
        ui.horizontal_wrapped(|ui| {
            for (icon, op, help) in [
                (Icon::SelAll, "All", "Select everything (A)"),
                (Icon::SelNone, "None", "Select nothing (Alt+A)"),
                (Icon::SelInvert, "Invert", "Swap selected and unselected (Ctrl+I)"),
                (Icon::SelLinked, "Linked", "Add everything connected to the selection (L)"),
                (Icon::SelGrow, "Grow", "Add the points next to the selection (Ctrl +)"),
                (Icon::SelShrink, "Shrink", "Drop the selection's outer points (Ctrl -)"),
            ] {
                if bi(ui, icon, op, help) {
                    select_op(app, op);
                }
            }
        });
    });
    theme::section(ui, &th, "Move", "Move, rotate and scale the selection, and proportional editing", true, |ui| {
        ui.horizontal_wrapped(|ui| {
            let mouse = ui.ctx().input(|i| i.pointer.hover_pos()).unwrap_or_default();
            if bi(ui, Icon::Move, "Move", "Move the selection with the mouse (G); X/Y/Z lock an axis") {
                start_drag(app, Kind::Move, None, mouse, "Move", false);
            }
            if bi(ui, Icon::Rotate, "Rotate", "Turn the selection round its centre (R); X/Y/Z lock an axis") {
                start_drag(app, Kind::Rotate, None, mouse, "Rotate", false);
            }
            if bi(ui, Icon::Scale, "Scale", "Grow or shrink the selection (S); X/Y/Z lock an axis") {
                start_drag(app, Kind::Scale, None, mouse, "Scale", false);
            }
        });
        ui.checkbox(&mut app.shape.x_mirror, "X mirror").on_hover_text("Moving a point also moves its partner on the other side (left/right)");
        ui.checkbox(&mut app.shape.prop.on, "Proportional editing (O)").on_hover_text("Nearby points follow the selection, fading out across the circle");
        if app.shape.prop.on {
            ui.horizontal(|ui| {
                ui.label("Size").on_hover_text("The circle's radius in game units (the wheel changes it while moving)");
                ui.add(egui::DragValue::new(&mut app.shape.prop.radius).speed(0.5).range(0.1..=100000.0)).on_hover_text("The circle's radius in game units");
                ui.add(egui::Slider::new(&mut app.shape.prop.radius, 0.1..=500.0).logarithmic(true).show_value(false)).on_hover_text("Drag for the circle's size");
            });
            egui::ComboBox::from_id_salt("falloff")
                .selected_text(format!("Falloff: {}", app.shape.prop.falloff.name()))
                .show_ui(ui, |ui| {
                    for f in Falloff::ALL {
                        ui.selectable_value(&mut app.shape.prop.falloff, f, f.name());
                    }
                })
                .response
                .on_hover_text("How the pull fades towards the edge of the circle");
            ui.checkbox(&mut app.shape.prop.connected, "Connected only").on_hover_text("Only spread along the surface, not across gaps to other parts");
        }
    });
    theme::section(ui, &th, "Tools", "Change the mesh: extrude, inset, subdivide, merge, fill, delete…", true, |ui| {
        ui.horizontal_wrapped(|ui| {
            let mouse = ui.ctx().input(|i| i.pointer.hover_pos()).unwrap_or_default();
            if bi(ui, Icon::Extrude, "Extrude", "Pull the selection out (E): faces as a new part joined by walls, open edges as a new strip of faces, points as copies to move and Fill; then move it") {
                run_tool(app, "Extrude");
                start_drag_along_normal(app, mouse);
            }
            if bi(ui, Icon::Duplicate, "Duplicate", "Copy the selected faces, then move the copy (Shift+D)") {
                run_tool(app, "Duplicate");
                start_drag(app, Kind::Move, None, mouse, "Move", false);
            }
            for (icon, name, help) in [
                (Icon::Inset, "Inset", "Make a smaller copy of the selected faces inside them (I)"),
                (Icon::Subdivide, "Subdivide", "Split each selected face into 4"),
                (Icon::MergeCentre, "Merge at centre", "Weld the selected points into one in their middle (M)"),
                (Icon::MergeDistance, "Merge by distance", "Weld selected points that sit closer than the distance below"),
                (Icon::Fill, "Fill", "Make faces between the selected points (F)"),
                (Icon::Dissolve, "Dissolve", "Remove the selected points and close the hole neatly (the surface stays whole)"),
                (Icon::BevelEdges, "Bevel edges", "Round off the selected edges with a strip of new faces (Ctrl+B; size below)"),
                (Icon::BevelCorners, "Bevel corners", "Cut off each selected corner with a small new face (Ctrl+Shift+B; size below)"),
                (Icon::LoopCut, "Loop cut", "Add a new edge loop across the ring of faces through the selected edge (Ctrl+R; cuts/slide below)"),
                (Icon::Bisect, "Bisect", "Cut the selected faces in a straight line across the view, through the selection's middle"),
                (Icon::Flip, "Flip", "Turn the selected faces round (inside out ↔ outside out)"),
                (Icon::Smooth, "Smooth", "Relax the selected points towards their neighbours"),
                (Icon::Flatten, "Flatten", "Press the selected points onto one flat plane"),
                (Icon::MirrorX, "Mirror X", "Mirror the selection left ↔ right"),
                (Icon::MirrorY, "Mirror Y", "Mirror the selection up ↔ down"),
                (Icon::MirrorZ, "Mirror Z", "Mirror the selection front ↔ back"),
            ] {
                if bi(ui, icon, name, help) {
                    run_tool(app, name);
                }
            }
        });
        ui.horizontal(|ui| {
            ui.label("Inset").on_hover_text("How far Inset moves in (game units)");
            ui.add(egui::DragValue::new(&mut app.shape.inset).speed(0.1).range(0.01..=1000.0)).on_hover_text("How far Inset moves in (game units)");
            ui.label("Merge").on_hover_text("Merge by distance welds points closer than this");
            ui.add(egui::DragValue::new(&mut app.shape.merge_dist).speed(0.05).range(0.001..=100.0)).on_hover_text("Merge by distance welds points closer than this");
            ui.label("Bevel").on_hover_text("How far Bevel corners cuts in (game units)");
            ui.add(egui::DragValue::new(&mut app.shape.bevel).speed(0.1).range(0.01..=1000.0)).on_hover_text("How far Bevel corners cuts in (game units)");
            ui.label("Cuts").on_hover_text("How many loops Loop cut adds");
            ui.add(egui::DragValue::new(&mut app.shape.cuts).range(1..=32)).on_hover_text("How many loops Loop cut adds");
            ui.label("Slide").on_hover_text("Where a single loop cut sits between the two sides (0.5 = the middle)");
            ui.add(egui::DragValue::new(&mut app.shape.slide).speed(0.01).range(0.02..=0.98)).on_hover_text("Where a single loop cut sits (0.5 = the middle)");
            ui.label("Smooth").on_hover_text("How strongly Smooth relaxes (0-1)");
            ui.add(egui::DragValue::new(&mut app.shape.smooth).speed(0.01).range(0.0..=1.0)).on_hover_text("How strongly Smooth relaxes (0-1)");
        });
        let mats: Vec<String> = app.shape.session.as_ref().map(|s| s.bmd.materials.iter().map(|m| m.name.clone()).collect()).unwrap_or_default();
        ui.horizontal_wrapped(|ui| {
            ui.label("Material").on_hover_text("Assign material: move the selected faces into this material's part (points, normals, colours and uvs stay; nothing is added). Bring a material in first with Scenery → Material import");
            let shown = if app.shape.assign_mat.is_empty() { "pick one…".to_string() } else { app.shape.assign_mat.clone() };
            egui::ComboBox::from_id_salt("assign_mat").selected_text(shown).show_ui(ui, |ui| {
                for n in &mats {
                    ui.selectable_value(&mut app.shape.assign_mat, n.clone(), n);
                }
            });
            if b(ui, "Assign to selected faces", "Move the selected faces into the material picked on the left, like Blender's Assign. Then lay the texture with the UV tab (Project from view, Match neighbours…)") {
                let m = app.shape.assign_mat.clone();
                app.shape.msg = match if m.is_empty() { Err("pick a material first".to_string()) } else { assign_material(app, &m, None) } {
                    Ok(r) => format!("Assign material: {r}"),
                    Err(e) => format!("Assign material: {e}"),
                };
            }
        });
        ui.horizontal_wrapped(|ui| {
            if bi(ui, Icon::Delete, "Delete…", "Delete the selected points or faces (X / Delete)") {
                app.shape.confirm_delete = true;
            }
        });
        if app.shape.confirm_delete {
            ui.horizontal_wrapped(|ui| {
                ui.colored_label(th.accent, "Delete what?");
                if b(ui, "Points", "Delete the selected points and every face that uses them") {
                    run_tool(app, "Delete vertices");
                    app.shape.confirm_delete = false;
                }
                if b(ui, "Faces", "Delete only the selected faces") {
                    run_tool(app, "Delete faces");
                    app.shape.confirm_delete = false;
                }
                if b(ui, "Cancel", "Don't delete anything") {
                    app.shape.confirm_delete = false;
                }
            });
        }
        ui.colored_label(th.text_dim, "Hold Ctrl while moving to snap onto a point. Loop cut and edge bevel work on four-sided faces (pairs of triangles Cubify finds).");
    });
    if !app.shape.msg.is_empty() {
        ui.add_space(4.0);
        ui.colored_label(th.text_dim, &app.shape.msg);
    }
}

fn save_file(app: &mut App) {
    let Some(s) = app.shape.session.as_ref() else { return };
    let short = s.model.rsplit(['/', '\\', ':']).next().unwrap_or("model.bmd").to_string();
    match s.bytes().and_then(|b| ship(b, Some(&s.original))) {
        Ok((bytes, report)) => {
            if let Some(out) = rfd::FileDialog::new().set_file_name(&short).add_filter("Model", &["bmd", "bdl"]).save_file() {
                match std::fs::write(&out, &bytes) {
                    Ok(()) => app.shape.msg = format!("Saved {}. {report}", out.display()),
                    Err(e) => app.shape.msg = format!("Save failed: {e}"),
                }
            }
        }
        Err(e) => app.shape.msg = format!("Can't write the model: {e}"),
    }
}

fn plain_part(t: &bmdedit::EditShape) -> bool {
    t.matrix_type == 0 && t.has_normal && t.has_c0 && !t.has_c1 && t.has_uv[0] && t.has_uv[1..].iter().all(|x| !x)
}

/// Assign material, like Blender's: the selected faces (only those now in the parts named in `from`, when given)
/// move into the part that draws with `material`. Their points, normals, vertex colours and uvs stay as they are;
/// nothing is added or removed. A material with no plain part yet gets one (added to the model's draw list).
pub fn assign_material(app: &mut App, material: &str, from: Option<&[String]>) -> Result<String, String> {
    let s = app.shape.session.as_mut().ok_or("edit a model first")?;
    let mi = s.bmd.materials.iter().position(|m| m.name == material).ok_or_else(|| {
        format!("the model has no material {material}: bring it in first with material_import (View tab → Scenery)")
    })?;
    let mat_of = |si: u32| s.bmd.shape_material.get(&(si as usize)).and_then(|&m| s.bmd.materials.get(m)).map(|m| m.name.clone()).unwrap_or_default();
    let faces: Vec<usize> = s
        .mesh
        .selected_faces()
        .into_iter()
        .filter(|&f| from.map_or(true, |list| list.iter().any(|n| *n == mat_of(s.mesh.tris[f].shape))))
        .filter(|&f| s.bmd.shape_material.get(&(s.mesh.tris[f].shape as usize)) != Some(&mi))
        .collect();
    if faces.is_empty() {
        return Err("no selected faces to move (select faces first; with from, only faces of those materials count)".into());
    }
    let target = (0..s.template.shapes.len()).find(|&si| s.bmd.shape_material.get(&si) == Some(&mi) && plain_part(&s.template.shapes[si]));
    let before = s.mesh.clone();
    let si = match target {
        Some(si) => si as u32,
        None => {
            // add one plain part for the material: write the model with it, then carry on editing the new file
            let new_si = s.template.shapes.len() as u32;
            let mut m = s.mesh.clone();
            tools::reassign_faces(&mut m, &faces, new_si);
            let mut tmpl = s.template.clone();
            tmpl.shapes.push(bmdedit::EditShape { matrix_type: 0, has_normal: true, has_c0: true, has_c1: false, has_uv: [true, false, false, false, false, false, false, false], verts: Vec::new(), tris: Vec::new() });
            let edit = m.to_edit(&tmpl);
            let out = bmdedit::write_adding(&s.original, &s.bmd, &edit, &[mi as u16]).map_err(|e| e.to_string())?;
            let b = bmd::read(&out, &s.model).map_err(|e| e.to_string())?;
            let template = bmdedit::EditModel::from_bmd(&b).map_err(|e| e.to_string())?;
            let pts: Vec<V3> = faces.iter().flat_map(|&f| s.mesh.tri_points(&s.mesh.tris[f]).map(|p| s.mesh.points[p as usize])).collect();
            let mut mesh2 = Mesh::from_edit(&template);
            let key = |p: V3| p.map(|x| (x as f64 * 1e3).round() as i64);
            let want: std::collections::HashSet<[i64; 3]> = pts.into_iter().map(key).collect();
            let sel: Vec<u32> = (0..mesh2.points.len() as u32).filter(|&i| want.contains(&key(mesh2.points[i as usize]))).collect();
            mesh2.set_selection(&sel, false);
            mesh2.mode = s.mesh.mode;
            s.original = out;
            s.bmd = b;
            s.template = template;
            s.mesh = mesh2;
            s.history.push("Assign material", &before);
            s.changed();
            return Ok(format!("{} faces moved to {material} (a new part for it was added to the model)", faces.len()));
        }
    };
    let n = tools::reassign_faces(&mut s.mesh, &faces, si);
    s.history.push("Assign material", &before);
    s.changed();
    Ok(format!("{n} faces moved to {material}"))
}
