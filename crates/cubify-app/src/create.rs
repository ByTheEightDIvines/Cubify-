//! Building from nothing, as in Blender: New model, the Add Mesh menu (Shift+A), points (Ctrl+right-click), the 3D
//! cursor (Shift+right-click), the floor grid, the navigation gizmo in the view's corner and world coordinates.
//! Everything here is also an MCP / link command (see COMMANDS).

use cubify_mesh::mesh::{self as m3, V3};
use cubify_mesh::tools::{self, Primitive};
use eframe::egui::{self, Color32, Pos2, Stroke};
use serde_json::{json, Value};

use crate::{theme, App};

pub const COMMANDS: [&str; 6] = ["new_model", "add_mesh", "add_point", "cursor", "view_axis", "grid"];

const X_COL: Color32 = Color32::from_rgb(230, 60, 60);
const Y_COL: Color32 = Color32::from_rgb(70, 200, 70);
const Z_COL: Color32 = Color32::from_rgb(70, 120, 240);

pub struct CreateState {
    /// Blender's 3D cursor: where new points and meshes go.
    pub cursor: V3,
    pub hide_grid: bool,
    pub hide_coords: bool,
    pub kind: Primitive,
    pub size: f32,
    pub segments: usize,
    /// Shift+A was pressed: the Add Mesh menu is open at this spot.
    pub add_menu: Option<Pos2>,
    gizmo_drag: bool,
    /// The selection's centre as typed in the Item panel.
    item: Option<V3>,
}

impl Default for CreateState {
    fn default() -> Self {
        Self { cursor: [0.0; 3], hide_grid: false, hide_coords: false, kind: Primitive::Cube, size: 100.0, segments: 32, add_menu: None, gizmo_drag: false, item: None }
    }
}

fn f3(v: V3) -> String {
    let z = |x: f32| if x.abs() < 0.05 { 0.0 } else { x };
    format!("{:.1}, {:.1}, {:.1}", z(v[0]), z(v[1]), z(v[2]))
}

// ---- New model ----

/// A new, empty model to build in, being edited in the Shape tab. It has one plain material.
pub fn new_model(app: &mut App, name: Option<&str>) -> Result<String, String> {
    use cubify_formats::import::{self, Material, Mesh, Place, Scene, IDENT};
    let stem: String = name.unwrap_or("new_model").trim_end_matches(".bmd").chars().map(|c| if c.is_ascii_alphanumeric() || c == '_' || c == '-' { c } else { '_' }).collect();
    let stem = if stem.is_empty() { "new_model".to_string() } else { stem };
    let taken = |n: &str| app.view.as_ref().is_some_and(|v| v.models.iter().any(|m| m.name == n)) || app.edited_models.contains_key(n) || app.imports.iter().any(|i| i.name == n);
    let mut model = format!("{stem}.bmd");
    let mut k = 2;
    while taken(&model) {
        model = format!("{stem}_{k}.bmd");
        k += 1;
    }
    // one triangle facing up (right-hand rule, normals along it) carries the material and which way faces face
    let tri = Mesh { name: "template".into(), object: "template".into(), material: Some(0), pos: vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 0.0, -1.0]], nrm: vec![[0.0, 1.0, 0.0]; 3], tris: vec![[0, 1, 2]], ..Default::default() };
    let scene = Scene { metres: 1.0, materials: vec![Material { name: "material".into(), ..Default::default() }], meshes: vec![tri], ..Default::default() };
    let (bytes, _) = import::to_bmd(&scene, Place { scale: 1.0, up_z: false, align: IDENT }).map_err(|e| e.to_string())?;
    app.shape.session = None;
    crate::shape::begin_bytes(app, &model, bytes, true)?;
    app.tab = crate::Tab::Shape;
    Ok(model)
}

// ---- adding ----

fn new_shape(app: &App, want: Option<u32>) -> u32 {
    let Some(s) = app.shape.session.as_ref() else { return 0 };
    let m = &s.mesh;
    let n = m.shape_count.max(1) as u32;
    if let Some(w) = want.filter(|&w| w < n) {
        return w;
    }
    // the material of what's selected, else the first
    m.tris.iter().find(|t| m.tri_points(t).iter().any(|&p| m.sel[p as usize])).map(|t| t.shape).unwrap_or(0)
}

pub fn add_mesh(app: &mut App, kind: Primitive, at: Option<V3>, size: f32, seg: usize, shape: Option<u32>) -> Result<String, String> {
    let at = at.unwrap_or(app.create.cursor);
    let sh = new_shape(app, shape);
    let s = app.shape.session.as_mut().ok_or("edit a model first (or New model)")?;
    crate::shape::record(s, &format!("Add {}", kind.name()));
    let n = tools::add_primitive(&mut s.mesh, kind, at, size.max(0.001), seg, sh);
    s.changed();
    let msg = format!("Added a {} ({n} faces) at {}", kind.name(), f3(at));
    app.shape.msg = msg.clone();
    Ok(msg)
}

pub fn add_point(app: &mut App, at: V3, extend: bool) -> Result<String, String> {
    let s = app.shape.session.as_mut().ok_or("edit a model first (or New model)")?;
    crate::shape::record(s, "Add point");
    let k = tools::add_point_at(&mut s.mesh, at, extend);
    s.changed();
    let n = s.mesh.selected_count();
    let msg = format!("Point {k} added at {} ({n} selected: Fill (F) makes a face from 3 or more). A point no face uses is dropped when the model is saved.", f3(at));
    app.shape.msg = msg.clone();
    Ok(msg)
}

fn selection_centre(app: &App) -> Option<V3> {
    let s = app.shape.session.as_ref()?;
    (s.mesh.selected_count() > 0).then(|| s.mesh.pivot())
}

/// Moves the selection so its centre is at `to`.
pub fn move_selection_to(app: &mut App, to: V3) -> Result<(), String> {
    let s = app.shape.session.as_mut().ok_or("edit a model first")?;
    if s.mesh.selected_count() == 0 {
        return Err("select something first".into());
    }
    crate::shape::record(s, "Move to");
    let d = m3::sub(to, s.mesh.pivot());
    let t = s.mesh.begin_transform(&Default::default(), false, None);
    s.mesh.preview(&t, cubify_mesh::Xform::Move(d));
    s.changed();
    Ok(())
}

// ---- where the mouse points ----

/// The spot under a pixel: the surface there, else the floor (height 0), else the plane through the 3D cursor.
pub fn spot_under(app: &App, rect: egui::Rect, p: Pos2) -> V3 {
    let q = p - rect.min;
    let (o, d) = app.camera.ray(q.x, q.y, rect.width(), rect.height());
    if let Some(h) = app.view.as_ref().and_then(|v| v.pick(o, d)) {
        return m3::add(o, m3::scale(d, h.3));
    }
    floor_under(app, o, d).unwrap_or_else(|| {
        let (f, _, _) = app.camera.basis();
        let t = m3::dot(m3::sub(app.create.cursor, o), f) / m3::dot(d, f).max(1e-6);
        m3::add(o, m3::scale(d, t))
    })
}

fn floor_under(app: &App, o: V3, d: V3) -> Option<V3> {
    if d[1].abs() < 1e-5 {
        return None;
    }
    let t = -o[1] / d[1];
    (t > 0.0 && t < app.camera.distance * 50.0).then(|| m3::add(o, m3::scale(d, t)))
}

// ---- view input: the gizmo, Shift+right-click (cursor), Ctrl+right-click (point) ----

/// The web viewer on a phone leaves it out: it would cover the model.
fn shows_gizmo(_ctx: &egui::Context) -> bool {
    #[cfg(target_arch = "wasm32")]
    return !crate::web::phone(_ctx);
    #[cfg(not(target_arch = "wasm32"))]
    true
}

fn gizmo_centre(rect: egui::Rect) -> (Pos2, f32) {
    (rect.right_top() + egui::vec2(-62.0, 62.0), 46.0)
}

/// The six axis ends of the navigation gizmo on screen: (spot, colour, label, view yaw/pitch, positive?).
fn gizmo_axes(app: &App, rect: egui::Rect) -> Vec<(Pos2, Color32, &'static str, (f32, f32), bool)> {
    let (c, r) = gizmo_centre(rect);
    let (_, right, up) = app.camera.basis();
    let mut out = Vec::new();
    use std::f32::consts::{FRAC_PI_2, PI};
    for (a, col, name, pos_view, neg_view) in [
        ([1.0, 0.0, 0.0], X_COL, "X", (FRAC_PI_2, 0.0), (-FRAC_PI_2, 0.0)),
        ([0.0, 1.0, 0.0], Y_COL, "Y", (0.0, 1.55), (0.0, -1.55)),
        ([0.0, 0.0, 1.0], Z_COL, "Z", (0.0, 0.0), (PI, 0.0)),
    ] {
        for (sign, view) in [(1.0f32, pos_view), (-1.0, neg_view)] {
            let v = m3::scale(a, sign);
            let p = c + egui::vec2(m3::dot(v, right), -m3::dot(v, up)) * (r - 12.0);
            out.push((p, col, name, view, sign > 0.0));
        }
    }
    // farther ends first, so nearer ones are drawn on top
    let (f, _, _) = app.camera.basis();
    out.sort_by(|a, b| {
        let depth = |x: &(Pos2, Color32, &str, (f32, f32), bool)| -> f32 {
            let ax = match x.2 {
                "X" => [1.0, 0.0, 0.0],
                "Y" => [0.0, 1.0, 0.0],
                _ => [0.0, 0.0, 1.0],
            };
            m3::dot(m3::scale(ax, if x.4 { 1.0 } else { -1.0 }), f)
        };
        depth(b).partial_cmp(&depth(a)).unwrap_or(std::cmp::Ordering::Equal)
    });
    out
}

pub fn look_from(app: &mut App, yaw: f32, pitch: f32) {
    let act = crate::numpad::Action::Angles { yaw, pitch, axis: true };
    app.numpad.apply(&mut app.camera, &[act]);
}

/// Runs before the tab's own view input; true = used up (the tab doesn't see it).
pub fn view_input(app: &mut App, ctx: &egui::Context, rect: egui::Rect, resp: &egui::Response) -> bool {
    let (c, r) = gizmo_centre(rect);
    let press = resp.interact_pointer_pos();
    let gizmo = shows_gizmo(ctx);
    let on_gizmo = |p: Option<Pos2>| gizmo && p.is_some_and(|p| p.distance(c) <= r);
    if resp.drag_started_by(egui::PointerButton::Primary) && on_gizmo(press) {
        app.create.gizmo_drag = true;
    }
    if app.create.gizmo_drag {
        let d = resp.drag_delta();
        app.camera.orbit(d.x, d.y);
        if resp.drag_stopped() || !resp.dragged() {
            app.create.gizmo_drag = false;
        }
        return true;
    }
    if resp.clicked_by(egui::PointerButton::Primary) && on_gizmo(press) {
        let p = press.unwrap_or(c);
        let hit = gizmo_axes(app, rect).into_iter().rev().find(|a| a.0.distance(p) <= 11.0).map(|a| a.3);
        if let Some((yaw, pitch)) = hit {
            look_from(app, yaw, pitch);
        }
        return true;
    }
    if resp.clicked_by(egui::PointerButton::Secondary) {
        let (shift, ctrl) = ctx.input(|i| (i.modifiers.shift, i.modifiers.command));
        let at = press.map(|p| spot_under(app, rect, p));
        if let (true, Some(at), false) = (shift, at, crate::WEB) {
            app.create.cursor = at;
            return true;
        }
        if let (true, Some(at), true) = (ctrl, at, app.tab == crate::Tab::Shape && app.shape.session.is_some()) {
            if let Err(e) = add_point(app, at, true) {
                app.shape.msg = e;
            }
            return true;
        }
    }
    false
}

// ---- drawing over the view: cursor, gizmo, coordinates, the Add Mesh menu ----

pub fn overlay(app: &mut App, ui: &egui::Ui, rect: egui::Rect, mouse: Option<Pos2>) {
    let p = ui.painter_at(rect);
    let to_screen = |w: V3| -> Option<Pos2> {
        let (q, front) = app.camera.project(w, rect.width(), rect.height());
        front.then(|| rect.min + egui::vec2(q[0], q[1]))
    };
    // the 3D cursor: Blender's red-and-white ring with a cross
    if let Some(c) = to_screen(app.create.cursor).filter(|_| !crate::WEB) {
        for k in 0..8 {
            let (a0, a1) = (k as f32 / 8.0 * std::f32::consts::TAU, (k + 1) as f32 / 8.0 * std::f32::consts::TAU);
            let col = if k % 2 == 0 { Color32::from_rgb(230, 50, 50) } else { Color32::WHITE };
            let pts: Vec<Pos2> = (0..=6).map(|i| {
                let a = a0 + (a1 - a0) * i as f32 / 6.0;
                c + egui::vec2(a.cos(), a.sin()) * 10.0
            }).collect();
            p.add(egui::Shape::line(pts, Stroke::new(2.0, col)));
        }
        for d in [egui::vec2(1.0, 0.0), egui::vec2(0.0, 1.0)] {
            p.line_segment([c - d * 16.0, c - d * 12.0], Stroke::new(1.0, Color32::BLACK));
            p.line_segment([c + d * 12.0, c + d * 16.0], Stroke::new(1.0, Color32::BLACK));
        }
    }
    // the navigation gizmo
    let (gc, gr) = gizmo_centre(rect);
    if shows_gizmo(ui.ctx()) {
        let hover = mouse.filter(|m| m.distance(gc) <= gr);
        p.circle_filled(gc, gr, Color32::from_rgba_unmultiplied(40, 40, 50, if hover.is_some() { 110 } else { 60 }));
        for (at, col, name, _, positive) in gizmo_axes(app, rect) {
            let hot = hover.is_some_and(|m| m.distance(at) <= 11.0);
            if positive {
                p.line_segment([gc, at], Stroke::new(2.0, col));
                p.circle_filled(at, if hot { 11.0 } else { 9.0 }, col);
                p.text(at, egui::Align2::CENTER_CENTER, name, egui::FontId::proportional(11.0), Color32::BLACK);
            } else {
                p.circle_filled(at, if hot { 9.0 } else { 7.0 }, col.gamma_multiply(0.35));
                p.circle_stroke(at, if hot { 9.0 } else { 7.0 }, Stroke::new(1.5, col));
                if hot {
                    p.text(at, egui::Align2::CENTER_CENTER, format!("-{name}"), egui::FontId::proportional(10.0), Color32::WHITE);
                }
            }
        }
    }
    // world coordinates
    if !app.create.hide_coords {
        let mut lines = Vec::new();
        if let Some(m) = mouse.filter(|m| rect.contains(*m) && m.distance(gc) > gr) {
            let q = m - rect.min;
            let (o, d) = app.camera.ray(q.x, q.y, rect.width(), rect.height());
            if let Some(w) = floor_under(app, o, d) {
                let z = |x: f32| if x.abs() < 0.05 { 0.0 } else { x };
                lines.push(format!("Mouse on grid  X {:.1}  Z {:.1}", z(w[0]), z(w[2])));
            }
        }
        if !crate::WEB {
            lines.push(format!("3D cursor  {}", f3(app.create.cursor)));
        }
        if let Some(c) = selection_centre(app) {
            lines.push(format!("Selection  {}", f3(c)));
        }
        let text = lines.join("\n");
        let at = rect.left_bottom() + egui::vec2(10.0, -10.0);
        let font = egui::FontId::monospace(12.0);
        let g = ui.painter().layout_no_wrap(text.clone(), font.clone(), Color32::WHITE);
        p.rect_filled(egui::Rect::from_min_size(at - egui::vec2(4.0, g.size().y + 4.0), g.size() + egui::vec2(8.0, 8.0)), 4.0, Color32::from_black_alpha(120));
        p.text(at, egui::Align2::LEFT_BOTTOM, text, font, Color32::WHITE);
    }
    // Shift+A: the Add Mesh menu where the mouse was
    if let Some(at) = app.create.add_menu {
        let mut chosen = None;
        let mut close = false;
        let r = egui::Area::new(egui::Id::new("add_mesh_menu")).fixed_pos(at).order(egui::Order::Foreground).show(ui.ctx(), |ui| {
            egui::Frame::popup(ui.style()).show(ui, |ui| {
                ui.label(egui::RichText::new("Add Mesh").strong());
                for k in Primitive::ALL {
                    if ui.button(k.name()).clicked() {
                        chosen = Some(k);
                    }
                }
                if ui.button("Point at the 3D cursor").clicked() {
                    close = true;
                    let c = app.create.cursor;
                    if let Err(e) = add_point(app, c, true) {
                        app.shape.msg = e;
                    }
                }
            });
        });
        if let Some(k) = chosen {
            app.create.kind = k;
            let (size, seg) = (app.create.size, app.create.segments);
            if let Err(e) = add_mesh(app, k, None, size, seg, None) {
                app.shape.msg = e;
            }
            close = true;
        }
        let esc = ui.ctx().input(|i| i.key_pressed(egui::Key::Escape));
        let away = ui.ctx().input(|i| i.pointer.any_pressed()) && !r.response.rect.contains(ui.ctx().input(|i| i.pointer.interact_pos()).unwrap_or(at));
        if close || esc || (away && chosen.is_none()) {
            app.create.add_menu = None;
        }
    }
}

// ---- panels ----

fn xyz(ui: &mut egui::Ui, v: &mut V3) -> bool {
    // no "-0" in the boxes
    for x in v.iter_mut() {
        if x.abs() < 0.005 {
            *x = 0.0;
        }
    }
    let mut ch = false;
    for (k, (lab, col)) in [("X", X_COL), ("Y", Y_COL), ("Z", Z_COL)].iter().enumerate() {
        ui.colored_label(*col, *lab);
        ch |= ui.add(egui::DragValue::new(&mut v[k]).speed(1.0).max_decimals(2)).changed();
    }
    ch
}

/// Grid and coordinates switches (the View tab and the Shape tab).
pub fn view_settings(app: &mut App, ui: &mut egui::Ui) {
    ui.horizontal_wrapped(|ui| {
        let mut g = !app.create.hide_grid;
        if ui.checkbox(&mut g, "Floor grid").on_hover_text("Blender's floor grid at height 0: red X and blue Z lines through the middle; its squares grow and shrink as you zoom").changed() {
            app.create.hide_grid = !g;
        }
        let mut c = !app.create.hide_coords;
        if ui.checkbox(&mut c, "Coordinates").on_hover_text("World coordinates in the view's corner: the mouse on the grid, the 3D cursor and the selection's centre (game units)").changed() {
            app.create.hide_coords = !c;
        }
    });
}

/// The Shape tab's Add, Item and 3D cursor sections.
pub fn panel(app: &mut App, ui: &mut egui::Ui) {
    let th = app.themes.theme().clone();
    let mut act: Option<&str> = None;
    theme::section(ui, &th, "Add", "Build from nothing, like Blender: meshes (Shift+A), points (Ctrl+right-click), a new model", true, |ui| {
        ui.horizontal_wrapped(|ui| {
            egui::ComboBox::from_id_salt("add_kind").selected_text(app.create.kind.name()).show_ui(ui, |ui| {
                for k in Primitive::ALL {
                    ui.selectable_value(&mut app.create.kind, k, k.name());
                }
            });
            if theme::button(ui, &th, "Add mesh", "Add it at the 3D cursor, selected (Shift+A in the view opens the same menu)", false, true).clicked() {
                act = Some("mesh");
            }
        });
        ui.horizontal_wrapped(|ui| {
            ui.label("Size");
            ui.add(egui::DragValue::new(&mut app.create.size).speed(1.0).range(0.01..=100000.0)).on_hover_text("Width in game units (Link is 163 tall)");
            if matches!(app.create.kind, Primitive::Circle | Primitive::UvSphere | Primitive::Cylinder | Primitive::Cone | Primitive::Torus) {
                ui.label("Segments");
                ui.add(egui::DragValue::new(&mut app.create.segments).range(3..=256));
            }
        });
        ui.horizontal_wrapped(|ui| {
            if theme::button(ui, &th, "Point at cursor", "A new point at the 3D cursor, added to the selection (Ctrl+right-click adds one under the mouse). Select 3 or more and Fill (F) to make a face", false, true).clicked() {
                act = Some("point");
            }
            if theme::button(ui, &th, "New model", "Stop editing this one and start an empty model", false, true).clicked() {
                act = Some("new");
            }
        });
        ui.colored_label(th.text_dim, "Cubify keeps faces only: a point no face uses is dropped when the model is saved. Extrude (E) pulls faces, open edges or points.");
    });
    theme::section(ui, &th, "Item & 3D cursor", "Exact positions in game units, like Blender's N panel", true, |ui| {
        let centre = selection_centre(app);
        ui.label("Selection centre");
        match centre {
            Some(c) => {
                let mut v = app.create.item.unwrap_or(c);
                let r = ui.horizontal(|ui| xyz(ui, &mut v)).inner;
                if r {
                    app.create.item = Some(v);
                }
                if app.create.item.is_some() && !ui.ctx().is_using_pointer() && !ui.ctx().wants_keyboard_input() {
                    act = Some("item");
                }
            }
            None => {
                app.create.item = None;
                ui.colored_label(th.text_dim, "Nothing selected");
            }
        }
        ui.label("3D cursor");
        ui.horizontal(|ui| {
            let mut c = app.create.cursor;
            if xyz(ui, &mut c) {
                app.create.cursor = c;
            }
        });
        ui.horizontal_wrapped(|ui| {
            if theme::button(ui, &th, "Cursor to selection", "Put the 3D cursor at the selection's centre", false, centre.is_some()).clicked() {
                act = Some("c2s");
            }
            if theme::button(ui, &th, "Selection to cursor", "Move the selection so its centre is at the 3D cursor", false, centre.is_some()).clicked() {
                act = Some("s2c");
            }
            if theme::button(ui, &th, "Reset cursor", "Back to the origin (0, 0, 0)", false, true).clicked() {
                act = Some("reset");
            }
        });
        ui.colored_label(th.text_dim, "Shift+right-click in the view places the cursor on the surface (or the floor).");
        view_settings(app, ui);
    });
    let r = match act {
        Some("mesh") => {
            let (k, size, seg) = (app.create.kind, app.create.size, app.create.segments);
            add_mesh(app, k, None, size, seg, None).map(|_| ())
        }
        Some("point") => {
            let c = app.create.cursor;
            add_point(app, c, true).map(|_| ())
        }
        Some("new") => new_model(app, None).map(|_| ()),
        Some("item") => {
            let v = app.create.item.take();
            match v {
                Some(v) if selection_centre(app).is_some_and(|c| m3::len(m3::sub(c, v)) > 1e-4) => move_selection_to(app, v),
                _ => Ok(()),
            }
        }
        Some("c2s") => {
            if let Some(c) = selection_centre(app) {
                app.create.cursor = c;
            }
            Ok(())
        }
        Some("s2c") => {
            let c = app.create.cursor;
            move_selection_to(app, c)
        }
        Some("reset") => {
            app.create.cursor = [0.0; 3];
            Ok(())
        }
        _ => Ok(()),
    };
    if let Err(e) = r {
        app.shape.msg = e;
    }
}

// ---- the floor grid's lines (drawn in the 3D view by grid.rs) ----

/// The grid's spacing for this camera: a power of ten, so the squares stay about the same size on screen.
pub fn grid_step(distance: f32) -> f32 {
    let raw = (distance / 20.0).max(1.0);
    10f32.powf(raw.log10().floor())
}

/// Line segments of the floor grid round the camera's target: (from, to, colour) in world space.
pub fn grid_lines(cam: &crate::camera::Camera) -> Vec<(V3, V3, [f32; 4])> {
    let step = grid_step(cam.distance);
    let n = 60i32;
    let cx = (cam.target[0] / step).round() as i32;
    let cz = (cam.target[2] / step).round() as i32;
    let (lo_x, hi_x) = ((cx - n) as f32 * step, (cx + n) as f32 * step);
    let (lo_z, hi_z) = ((cz - n) as f32 * step, (cz + n) as f32 * step);
    let mut out = Vec::new();
    let col = |i: i32| -> [f32; 4] { if i % 10 == 0 { [0.72, 0.72, 0.76, 0.85] } else { [0.6, 0.6, 0.65, 0.55] } };
    for i in -n..=n {
        let x = (cx + i) as f32 * step;
        let z = (cz + i) as f32 * step;
        if cx + i != 0 {
            out.push(([x, 0.0, lo_z], [x, 0.0, hi_z], col(cx + i)));
        }
        if cz + i != 0 {
            out.push(([lo_x, 0.0, z], [hi_x, 0.0, z], col(cz + i)));
        }
    }
    // the axis lines through the origin: X red (along X), Z blue (along Z)
    out.push(([lo_x.min(-step), 0.0, 0.0], [hi_x.max(step), 0.0, 0.0], [0.9, 0.25, 0.25, 0.9]));
    out.push(([0.0, 0.0, lo_z.min(-step)], [0.0, 0.0, hi_z.max(step)], [0.3, 0.45, 0.95, 0.9]));
    out
}

// ---- MCP / link commands ----

fn v3(v: Option<&Value>) -> Option<V3> {
    let a = v?.as_array()?;
    Some([a.first()?.as_f64()? as f32, a.get(1)?.as_f64()? as f32, a.get(2)?.as_f64()? as f32])
}

fn state(app: &App) -> Value {
    json!({
        "cursor": app.create.cursor,
        "selection_centre": selection_centre(app),
        "selected_points": app.shape.session.as_ref().map(|s| s.mesh.selected_count()),
        "editing": app.shape.session.as_ref().map(|s| s.model.clone()),
        "points": app.shape.session.as_ref().map(|s| s.mesh.points.len()),
        "faces": app.shape.session.as_ref().map(|s| s.mesh.tris.len()),
        "grid": if app.create.hide_grid { Value::Null } else { json!(grid_step(app.camera.distance)) },
        "message": app.shape.msg,
    })
}

pub fn run(app: &mut App, cmd: &str, b: &Value) -> Result<Value, String> {
    match cmd {
        "new_model" => {
            let name = new_model(app, b.get("name").and_then(|v| v.as_str()))?;
            let mut out = state(app);
            out["model"] = json!(name);
            out["next"] = json!("add_mesh {kind}, add_point {at}, then shape {select, move, tool: Extrude | Fill ...}; save with export or Save .bmd");
            Ok(out)
        }
        "add_mesh" => {
            let kind = b.get("kind").and_then(|v| v.as_str()).ok_or("add_mesh needs kind: plane | cube | circle | uv_sphere | cylinder | cone | torus")?;
            let k = Primitive::parse(kind).ok_or_else(|| format!("no mesh kind {kind}: plane | cube | circle | uv_sphere | cylinder | cone | torus"))?;
            let size = b.get("size").and_then(|v| v.as_f64()).map(|x| x as f32).unwrap_or(app.create.size);
            let seg = b.get("segments").and_then(|v| v.as_u64()).map(|x| x as usize).unwrap_or(app.create.segments);
            let shape = b.get("shape").and_then(|v| v.as_u64()).map(|x| x as u32);
            add_mesh(app, k, v3(b.get("at")), size, seg, shape)?;
            Ok(state(app))
        }
        "add_point" => {
            let at = v3(b.get("at")).unwrap_or(app.create.cursor);
            let extend = b.get("add_to_selection").and_then(|v| v.as_bool()).unwrap_or(true);
            add_point(app, at, extend)?;
            Ok(state(app))
        }
        "cursor" => {
            if let Some(p) = v3(b.get("set")) {
                app.create.cursor = p;
            }
            if b.get("to_selection").and_then(|v| v.as_bool()) == Some(true) {
                app.create.cursor = selection_centre(app).ok_or("nothing selected")?;
            }
            if b.get("reset").and_then(|v| v.as_bool()) == Some(true) {
                app.create.cursor = [0.0; 3];
            }
            if b.get("selection_to_cursor").and_then(|v| v.as_bool()) == Some(true) {
                let c = app.create.cursor;
                move_selection_to(app, c)?;
            }
            Ok(state(app))
        }
        "view_axis" => {
            use std::f32::consts::{FRAC_PI_2, PI};
            let a = b.get("axis").and_then(|v| v.as_str()).ok_or("view_axis needs axis: x | -x | y | -y | z | -z")?;
            let (yaw, pitch) = match a.to_ascii_lowercase().as_str() {
                "x" | "+x" => (FRAC_PI_2, 0.0),
                "-x" => (-FRAC_PI_2, 0.0),
                "y" | "+y" | "top" => (0.0, 1.55),
                "-y" | "bottom" => (0.0, -1.55),
                "z" | "+z" | "front" => (0.0, 0.0),
                "-z" | "back" => (PI, 0.0),
                other => return Err(format!("no axis {other}: x | -x | y | -y | z | -z")),
            };
            look_from(app, yaw, pitch);
            Ok(json!({ "looking_from": a, "camera": { "target": app.camera.target, "yaw": app.camera.yaw.to_degrees(), "pitch": app.camera.pitch.to_degrees(), "distance": app.camera.distance, "ortho": app.camera.ortho } }))
        }
        "grid" => {
            if let Some(on) = b.get("on").and_then(|v| v.as_bool()) {
                app.create.hide_grid = !on;
            }
            if let Some(on) = b.get("coordinates").and_then(|v| v.as_bool()) {
                app.create.hide_coords = !on;
            }
            Ok(json!({ "grid": !app.create.hide_grid, "spacing": grid_step(app.camera.distance), "coordinates": !app.create.hide_coords }))
        }
        other => Err(format!("unknown command {other}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grid_spacing_follows_zoom() {
        assert_eq!(grid_step(100.0), 1.0);
        assert_eq!(grid_step(2000.0), 100.0);
        assert_eq!(grid_step(25000.0), 1000.0);
        let cam = crate::camera::Camera::default();
        let lines = grid_lines(&cam);
        assert!(lines.len() > 200);
        assert!(lines.iter().all(|l| l.0[1] == 0.0 && l.1[1] == 0.0));
    }
}
