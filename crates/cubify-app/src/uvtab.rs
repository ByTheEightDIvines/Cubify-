use std::collections::{HashMap, HashSet};

use cubify_mesh::mesh::{Mesh, SelMode};
use cubify_mesh::uv;
use eframe::egui::{self, Color32, Pos2, Stroke, Vec2};

use crate::{shape, theme, App};
use crate::icons::Icon;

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
    before: Mesh,
    by_mouse: bool,
}

pub struct UvState {
    pub set: usize,
    pub margin: f32,
    pub zoom: f32,
    pub pan: Vec2,
    pub show_texture: bool,
    pub show_stretch: bool,
    pub pick_piece: bool,
    pub texture: Option<usize>,
    drag: Option<Drag>,
    box_start: Option<Pos2>,
    tex: HashMap<(String, usize), Option<egui::TextureHandle>>,
}

impl Default for UvState {
    fn default() -> Self {
        Self {
            set: 0,
            margin: 0.01,
            zoom: 1.0,
            pan: Vec2::ZERO,
            show_texture: true,
            show_stretch: false,
            pick_piece: true,
            texture: None,
            drag: None,
            box_start: None,
            tex: HashMap::new(),
        }
    }
}

#[derive(Clone, Copy)]
struct Square {
    min: Pos2,
    side: f32,
}

impl Square {
    fn new(app: &App, rect: egui::Rect) -> Self {
        let side = rect.width().min(rect.height()) * 0.86 * app.uv.zoom;
        Square { min: rect.center() - egui::vec2(side, side) * 0.5 + app.uv.pan, side }
    }
    fn to_screen(&self, u: [f32; 2]) -> Pos2 {
        self.min + egui::vec2(u[0], u[1]) * self.side
    }
    fn to_uv(&self, p: Pos2) -> [f32; 2] {
        let d = (p - self.min) / self.side;
        [d.x, d.y]
    }
}

fn tri_uv(m: &Mesh, f: usize, set: usize) -> [[f32; 2]; 3] {
    m.tris[f].c.map(|c| m.corners[c as usize].uv[set])
}

fn in_tri(p: [f32; 2], t: [[f32; 2]; 3]) -> bool {
    let s = |a: [f32; 2], b: [f32; 2]| (b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0]);
    let (d0, d1, d2) = (s(t[0], t[1]), s(t[1], t[2]), s(t[2], t[0]));
    (d0 >= 0.0 && d1 >= 0.0 && d2 >= 0.0) || (d0 <= 0.0 && d1 <= 0.0 && d2 <= 0.0)
}

fn face_texture(s: &shape::Session, f: usize) -> Option<usize> {
    let shape_i = s.mesh.tris.get(f)?.shape as usize;
    let mat = *s.bmd.shape_material.get(&shape_i)?;
    s.bmd.materials.get(mat)?.tex_no[0].map(|t| t as usize)
}

fn texture_handle(app: &mut App, ctx: &egui::Context, ti: usize) -> Option<egui::TextureHandle> {
    let s = app.shape.session.as_ref()?;
    let key = (s.model.clone(), ti);
    if let Some(h) = app.uv.tex.get(&key) {
        return h.clone();
    }
    let h = (|| {
        let h = s.bmd.textures.get(ti)?;
        let lv = cubify_formats::gxtex::levels(&s.original, h).ok()?;
        let l0 = lv.into_iter().next()?;
        let img = egui::ColorImage::from_rgba_unmultiplied([l0.width as usize, l0.height as usize], &l0.rgba);
        Some(ctx.load_texture(format!("uv-{}-{ti}", s.model), img, egui::TextureOptions::NEAREST))
    })();
    app.uv.tex.insert(key, h.clone());
    h
}

fn shown_faces(app: &App, tex: Option<usize>) -> Vec<usize> {
    let Some(s) = app.shape.session.as_ref() else { return vec![] };
    (0..s.mesh.tris.len()).filter(|&f| tex.is_none() || face_texture(s, f) == tex).collect()
}

fn current_texture(app: &App) -> Option<usize> {
    let s = app.shape.session.as_ref()?;
    if app.uv.texture.is_some() {
        return app.uv.texture;
    }
    let f = s.mesh.selected_faces().first().copied().unwrap_or(0);
    face_texture(s, f)
}

pub fn view(app: &mut App, ctx: &egui::Context, ui: &mut egui::Ui, rect: egui::Rect) {
    let th = app.themes.theme().clone();
    let resp = ui.interact(rect, ui.id().with("uv-view"), egui::Sense::click_and_drag());
    let p = ui.painter_at(rect);
    p.rect_filled(rect, 0.0, Color32::from_rgb(38, 38, 44));
    if app.shape.session.is_none() {
        p.text(rect.center(), egui::Align2::CENTER_CENTER, "Click a model on the right to lay out its texture", egui::TextStyle::Body.resolve(ui.style()), th.title_text);
        return;
    }
    let mouse = ctx.input(|i| i.pointer.hover_pos()).unwrap_or(rect.center());
    let typing = ctx.wants_keyboard_input();

    if resp.dragged_by(egui::PointerButton::Middle) || (resp.dragged_by(egui::PointerButton::Secondary) && app.uv.drag.is_none()) {
        app.uv.pan += resp.drag_delta();
    }
    if resp.hovered() {
        let scroll = ctx.input(|i| i.smooth_scroll_delta.y);
        if scroll != 0.0 {
            let before = Square::new(app, rect).to_uv(mouse);
            app.uv.zoom = (app.uv.zoom * (1.0 + scroll * 0.002)).clamp(0.05, 60.0);
            let after = Square::new(app, rect).to_screen(before);
            app.uv.pan += mouse - after;
        }
    }
    let sq = Square::new(app, rect);
    let set = app.uv.set;

    let tex = current_texture(app);
    let r01 = egui::Rect::from_min_size(sq.min, egui::vec2(sq.side, sq.side));
    let handle = if app.uv.show_texture { tex.and_then(|t| texture_handle(app, ctx, t)) } else { None };
    match handle {
        Some(h) => {
            for dy in -1..=1 {
                for dx in -1..=1 {
                    let r = r01.translate(egui::vec2(dx as f32, dy as f32) * sq.side);
                    let tint = if dx == 0 && dy == 0 { Color32::WHITE } else { Color32::from_gray(70) };
                    p.image(h.id(), r, egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)), tint);
                }
            }
        }
        None => {
            let n = 8;
            let c = sq.side / n as f32;
            for j in 0..n {
                for i in 0..n {
                    let g = if (i + j) % 2 == 0 { 90 } else { 120 };
                    p.rect_filled(egui::Rect::from_min_size(sq.min + egui::vec2(i as f32, j as f32) * c, egui::vec2(c, c)), 0.0, Color32::from_gray(g));
                }
            }
        }
    }
    p.rect_stroke(r01, 0.0, Stroke::new(1.0, Color32::from_gray(200)), egui::StrokeKind::Outside);

    if app.uv.drag.is_some() {
        drag_update(app, ctx, &sq, mouse, &resp, typing);
    } else {
        if !typing && resp.hovered() {
            uv_keys(app, ctx, mouse);
        }
        if app.uv.drag.is_none() {
            let shift = ctx.input(|i| i.modifiers.shift);
            let ctrl = ctx.input(|i| i.modifiers.ctrl);
            if resp.drag_started_by(egui::PointerButton::Primary) {
                let at = resp.interact_pointer_pos().unwrap_or(mouse);
                let on_sel = face_at(app, &sq, at, tex).is_some_and(|f| {
                    let s = app.shape.session.as_ref().expect("session");
                    s.mesh.tri_points(&s.mesh.tris[f]).iter().all(|&q| s.mesh.sel[q as usize])
                });
                if on_sel && !shift && !ctrl {
                    start(app, Kind::Move, at, true);
                } else {
                    app.uv.box_start = Some(at);
                }
            }
            if let (Some(a), true) = (app.uv.box_start, resp.drag_stopped_by(egui::PointerButton::Primary)) {
                box_pick(app, &sq, egui::Rect::from_two_pos(a, mouse), tex, shift, ctrl);
                app.uv.box_start = None;
            } else if resp.clicked_by(egui::PointerButton::Primary) {
                click_pick(app, &sq, mouse, tex, shift);
            }
        }
    }

    let Some(s) = app.shape.session.as_ref() else { return };
    let m = &s.mesh;
    let faces = shown_faces(app, tex);
    let stretch = if app.uv.show_stretch { uv::stretch(m, set, &faces) } else { vec![] };
    let wire = Color32::from_rgba_unmultiplied(230, 230, 240, 90);
    let sel_col = Color32::from_rgb(255, 160, 40);
    let sel_fill = Color32::from_rgba_unmultiplied(255, 160, 40, 45);
    let seam = Stroke::new(2.0, Color32::from_rgb(230, 40, 40));
    let mut drawn: HashSet<([i32; 2], [i32; 2])> = HashSet::new();
    let key = |q: Pos2| [(q.x * 4.0) as i32, (q.y * 4.0) as i32];
    let (stretch_at, sel_at) = (p.add(egui::Shape::Noop), p.add(egui::Shape::Noop));
    let (mut stretch_mesh, mut sel_mesh) = (egui::Mesh::default(), egui::Mesh::default());
    for (k, &f) in faces.iter().enumerate() {
        let t = &m.tris[f];
        let pt = m.tri_points(t);
        let q = tri_uv(m, f, set).map(|u| sq.to_screen(u));
        let fsel = pt.iter().all(|&x| m.sel[x as usize]);
        if let Some(&st) = stretch.get(k) {
            theme::push_tri(&mut stretch_mesh, [q[0], q[1], q[2]], stretch_colour(st));
        }
        if fsel {
            theme::push_tri(&mut sel_mesh, [q[0], q[1], q[2]], sel_fill);
        }
        for i in 0..3 {
            let (a, b) = (q[i], q[(i + 1) % 3]);
            let e = if pt[i] < pt[(i + 1) % 3] { (pt[i], pt[(i + 1) % 3]) } else { (pt[(i + 1) % 3], pt[i]) };
            let is_seam = m.seams.contains(&e);
            let es = m.sel[pt[i] as usize] && m.sel[pt[(i + 1) % 3] as usize];
            let (ka, kb) = (key(a), key(b));
            let dk = if ka < kb { (ka, kb) } else { (kb, ka) };
            if !fsel && !is_seam && !drawn.insert(dk) {
                continue;
            }
            let stroke = if is_seam {
                seam
            } else if es && fsel {
                Stroke::new(1.5, sel_col)
            } else {
                Stroke::new(1.0, wire)
            };
            p.line_segment([a, b], stroke);
        }
    }
    p.set(stretch_at, egui::Shape::mesh(stretch_mesh));
    p.set(sel_at, egui::Shape::mesh(sel_mesh));
    if let Some(a) = app.uv.box_start {
        p.rect_stroke(egui::Rect::from_two_pos(a, mouse), 0.0, Stroke::new(1.0, Color32::WHITE), egui::StrokeKind::Inside);
    }
    let hint = match app.uv.drag.as_ref().map(|d| (d.kind, d.axis)) {
        Some((k, ax)) => {
            let what = match k {
                Kind::Move => "Move",
                Kind::Rotate => "Turn",
                Kind::Scale => "Scale",
            };
            let lock = match ax {
                Some(0) => " across",
                Some(_) => " up/down",
                None => "",
            };
            format!("{what}{lock}  —  X/Y lock a direction, Ctrl snaps, click or Enter keeps, Esc or right-click cancels")
        }
        None => "Drag the orange pieces to move them · G move, R turn, S scale · U unwrap · wheel zooms, right-drag pans".to_string(),
    };
    p.text(rect.left_top() + egui::vec2(8.0, 8.0), egui::Align2::LEFT_TOP, hint, egui::FontId::proportional(13.0), Color32::WHITE);
    if let Some(name) = tex.and_then(|t| s.bmd.texture_names.get(t)) {
        p.text(rect.left_bottom() + egui::vec2(8.0, -8.0), egui::Align2::LEFT_BOTTOM, name, egui::FontId::proportional(12.0), Color32::from_gray(200));
    }
}

fn stretch_colour(st: f32) -> Color32 {
    let k = st.max(1e-3).log2().clamp(-2.0, 2.0) / 2.0;
    let (r, g, b) = if k >= 0.0 { (80.0 + 175.0 * k, 200.0 * (1.0 - k), 60.0) } else { (60.0, 200.0 * (1.0 + k), 80.0 - 175.0 * k) };
    Color32::from_rgba_unmultiplied(r as u8, g as u8, b as u8, 110)
}

fn face_at(app: &App, sq: &Square, at: Pos2, tex: Option<usize>) -> Option<usize> {
    let s = app.shape.session.as_ref()?;
    let u = sq.to_uv(at);
    let faces = shown_faces(app, tex);
    let sel = |f: usize| s.mesh.tri_points(&s.mesh.tris[f]).iter().all(|&q| s.mesh.sel[q as usize]);
    faces.iter().copied().filter(|&f| sel(f)).chain(faces.iter().copied()).find(|&f| in_tri(u, tri_uv(&s.mesh, f, app.uv.set)))
}

fn piece_of(m: &Mesh, f: usize, faces: &[usize]) -> Vec<usize> {
    uv::charts(m, faces).into_iter().find(|c| c.contains(&f)).unwrap_or_else(|| vec![f])
}

fn select_faces(app: &mut App, faces: &[usize], add: bool, remove: bool, label: &str) {
    let Some(s) = app.shape.session.as_mut() else { return };
    shape::record(s, label);
    let pts: Vec<u32> = faces.iter().flat_map(|&f| s.mesh.tri_points(&s.mesh.tris[f])).collect();
    if remove {
        let sel = std::sync::Arc::make_mut(&mut s.mesh.sel);
        for p in pts {
            sel[p as usize] = false;
        }
    } else {
        s.mesh.set_selection(&pts, add);
    }
    s.mesh.mode = SelMode::Face;
}

fn click_pick(app: &mut App, sq: &Square, at: Pos2, tex: Option<usize>, add: bool) {
    match face_at(app, sq, at, tex) {
        Some(f) => {
            let faces = if app.uv.pick_piece {
                let s = app.shape.session.as_ref().expect("session");
                piece_of(&s.mesh, f, &shown_faces(app, tex))
            } else {
                vec![f]
            };
            select_faces(app, &faces, add, false, "Pick");
        }
        None if !add => select_faces(app, &[], false, false, "Pick nothing"),
        None => {}
    }
}

fn box_pick(app: &mut App, sq: &Square, r: egui::Rect, tex: Option<usize>, add: bool, remove: bool) {
    let Some(s) = app.shape.session.as_ref() else { return };
    let set = app.uv.set;
    let hit: Vec<usize> = shown_faces(app, tex)
        .into_iter()
        .filter(|&f| {
            let u = tri_uv(&s.mesh, f, set);
            let c = [(u[0][0] + u[1][0] + u[2][0]) / 3.0, (u[0][1] + u[1][1] + u[2][1]) / 3.0];
            r.contains(sq.to_screen(c))
        })
        .collect();
    select_faces(app, &hit, add || remove, remove, "Box pick");
}

fn uv_keys(app: &mut App, ctx: &egui::Context, mouse: Pos2) {
    use egui::Key;
    let k = |key: Key| ctx.input(|i| i.key_pressed(key));
    let ctrl = ctx.input(|i| i.modifiers.command);
    if !ctrl && k(Key::G) {
        start(app, Kind::Move, mouse, false);
    } else if !ctrl && k(Key::R) {
        start(app, Kind::Rotate, mouse, false);
    } else if !ctrl && k(Key::S) {
        start(app, Kind::Scale, mouse, false);
    } else if !ctrl && k(Key::U) {
        run(app, "Unwrap");
    } else if k(Key::Home) {
        app.uv.zoom = 1.0;
        app.uv.pan = Vec2::ZERO;
    } else {
        shape::select_keys(app, ctx);
    }
}

fn start(app: &mut App, kind: Kind, at: Pos2, by_mouse: bool) {
    let Some(s) = app.shape.session.as_ref() else { return };
    if s.mesh.selected_faces().is_empty() {
        return;
    }
    app.uv.drag = Some(Drag { kind, axis: None, start: at, before: s.mesh.clone(), by_mouse });
}

fn drag_update(app: &mut App, ctx: &egui::Context, sq: &Square, mouse: Pos2, resp: &egui::Response, typing: bool) {
    use egui::Key;
    let k = |key: Key| !typing && ctx.input(|i| i.key_pressed(key));
    let ctrl = ctx.input(|i| i.modifiers.ctrl);
    let Some(d) = app.uv.drag.as_mut() else { return };
    if k(Key::X) {
        d.axis = if d.axis == Some(0) { None } else { Some(0) };
    } else if k(Key::Y) {
        d.axis = if d.axis == Some(1) { None } else { Some(1) };
    }
    let cancel = k(Key::Escape) || (!d.by_mouse && resp.clicked_by(egui::PointerButton::Secondary));
    let done = k(Key::Enter) || if d.by_mouse { resp.drag_stopped_by(egui::PointerButton::Primary) || !ctx.input(|i| i.pointer.primary_down()) } else { resp.clicked_by(egui::PointerButton::Primary) };
    let Some(s) = app.shape.session.as_mut() else { return };
    let set = app.uv.set;
    let mut m = d.before.clone();
    let c = uv::uv_center(&m, set);
    let cs = sq.to_screen(c);
    let (a, b) = (sq.to_uv(d.start), sq.to_uv(mouse));
    let mut off = [0.0f32; 2];
    let mut ang = 0.0f32;
    let mut sc = [1.0f32; 2];
    match d.kind {
        Kind::Move => {
            off = [b[0] - a[0], b[1] - a[1]];
            if ctrl {
                let step = 1.0 / 32.0;
                off = off.map(|x| (x / step).round() * step);
            }
            if let Some(ax) = d.axis {
                off[1 - ax] = 0.0;
            }
        }
        Kind::Rotate => {
            let (va, vb) = (d.start - cs, mouse - cs);
            ang = vb.y.atan2(vb.x) - va.y.atan2(va.x);
            if ctrl {
                let st = 15.0f32.to_radians();
                ang = (ang / st).round() * st;
            }
        }
        Kind::Scale => {
            let f = (mouse - cs).length() / (d.start - cs).length().max(1.0);
            let f = if ctrl { (f * 10.0).round() / 10.0 } else { f };
            sc = match d.axis {
                Some(0) => [f, 1.0],
                Some(_) => [1.0, f],
                None => [f, f],
            };
        }
    }
    uv::transform_uvs(&mut m, set, off, ang, sc);
    if cancel {
        s.mesh = d.before.clone();
        app.uv.drag = None;
        s.changed();
        return;
    }
    s.mesh = m;
    if done {
        let before = d.before.clone();
        let label = match d.kind {
            Kind::Move => "Move uvs",
            Kind::Rotate => "Turn uvs",
            Kind::Scale => "Scale uvs",
        };
        s.history.push(label, &before);
        s.changed();
        app.uv.drag = None;
    }
    ctx.request_repaint();
}

pub fn run(app: &mut App, name: &str) {
    let (right, up) = {
        let (_, r, u) = app.camera.basis();
        (r, u)
    };
    let set = app.uv.set;
    let margin = app.uv.margin;
    let Some(s) = app.shape.session.as_mut() else { return };
    shape::record(s, name);
    let m = &mut s.mesh;
    let msg = match name {
        "Unwrap" => {
            let all = m.selected_faces().is_empty();
            let n = uv::unwrap(m, set, margin);
            format!("Unwrapped {} into {n} pieces", if all { "the whole model" } else { "the selection" })
        }
        "Project from view" => match uv::project_from_view(m, set, right, up) {
            0 => "Pick some faces first".into(),
            _ => "Laid the selection out as the camera sees it".into(),
        },
        "Match neighbours" => match uv::match_neighbours(m, set) {
            0 => "Pick faces next to faces that already have the texture".into(),
            n => format!("Laid the texture on {n} faces the way the faces round them have it"),
        },
        "Mark seam" => format!("Marked {} seam edges", uv::set_seams(m, true)),
        "Clear seam" => format!("Cleared {} seam edges", uv::set_seams(m, false)),
        "Seams from texture" => {
            m.seams = std::sync::Arc::new(m.uv_splits(set));
            format!("{} seams where the texture is already split", m.seams.len())
        }
        "Clear all seams" => {
            m.seams = std::sync::Arc::new(HashSet::new());
            "No seams".into()
        }
        "Flip across" => {
            uv::transform_uvs(m, set, [0.0, 0.0], 0.0, [-1.0, 1.0]);
            "Flipped".into()
        }
        "Flip up/down" => {
            uv::transform_uvs(m, set, [0.0, 0.0], 0.0, [1.0, -1.0]);
            "Flipped".into()
        }
        "Turn 90°" => {
            uv::transform_uvs(m, set, [0.0, 0.0], std::f32::consts::FRAC_PI_2, [1.0, 1.0]);
            "Turned".into()
        }
        "Fit to square" => {
            let cs = uv::selected_corners(m);
            let (mut lo, mut hi) = ([f32::MAX; 2], [f32::MIN; 2]);
            for &c in &cs {
                let u = m.corners[c as usize].uv[set];
                for k in 0..2 {
                    lo[k] = lo[k].min(u[k]);
                    hi[k] = hi[k].max(u[k]);
                }
            }
            if cs.is_empty() {
                "Pick some faces first".into()
            } else {
                let k = 1.0 / (hi[0] - lo[0]).max(hi[1] - lo[1]).max(1e-6);
                let cen = uv::uv_center(m, set);
                let nlo = [cen[0] + (lo[0] - cen[0]) * k, cen[1] + (lo[1] - cen[1]) * k];
                uv::transform_uvs(m, set, [-nlo[0], -nlo[1]], 0.0, [k, k]);
                "Filled the square".into()
            }
        }
        _ => format!("unknown uv tool {name}"),
    };
    s.changed();
    app.shape.msg = msg;
}

pub fn panel(app: &mut App, ui: &mut egui::Ui) {
    let th = app.themes.theme().clone();
    let b = |ui: &mut egui::Ui, text: &str, help: &str| theme::button(ui, &th, text, help, false, true).clicked();

    if app.shape.session.is_none() {
        theme::title_bar(ui, &th, "UV");
        ui.label("Click a model in the view to lay out its texture, or pick one here:");
        let names: Vec<String> = app.view.as_ref().map(|v| v.models.iter().filter(|m| !m.sky && m.visible).map(|m| m.name.clone()).collect()).unwrap_or_default();
        if names.is_empty() {
            ui.colored_label(th.text_dim, "Open a model first (Open… at the top).");
        }
        for n in names {
            if b(ui, &n, "Lay out this model's texture") {
                if let Err(e) = shape::begin(app, &n) {
                    app.shape.msg = e;
                }
            }
        }
        return;
    }
    let (model, faces, sel_faces, seams, undo_l, redo_l, tex_names, used_sets) = {
        let s = app.shape.session.as_ref().expect("session");
        let mut used: Vec<usize> = (0..8).filter(|&k| s.template.shapes.iter().any(|sh| sh.has_uv[k])).collect();
        if used.is_empty() {
            used.push(0);
        }
        (
            s.model.clone(),
            s.mesh.tris.len(),
            s.mesh.selected_faces().len(),
            s.mesh.seams.len(),
            s.history.can_undo().map(|x| x.to_string()),
            s.history.can_redo().map(|x| x.to_string()),
            s.bmd.texture_names.clone(),
            used,
        )
    };
    theme::section(ui, &th, "Model", "The model whose texture you're laying out", true, |ui| {
        ui.label(&model);
        ui.colored_label(th.text_dim, format!("{faces} faces · {sel_faces} picked · {seams} seam edges"));
        ui.horizontal_wrapped(|ui| {
            if theme::button_icon(ui, &th, Some(Icon::Undo), "Undo", &format!("Undo {} (Ctrl+Z)", undo_l.as_deref().unwrap_or("-")), false, undo_l.is_some()).clicked() {
                shape::undo(app);
            }
            if theme::button_icon(ui, &th, Some(Icon::Redo), "Redo", &format!("Redo {} (Ctrl+Shift+Z)", redo_l.as_deref().unwrap_or("-")), false, redo_l.is_some()).clicked() {
                shape::redo(app);
            }
            if b(ui, "Stop editing", "Finish with this model (your changes stay in the view and in Save)") {
                app.shape.session = None;
                app.uv.drag = None;
            }
        });
    });
    theme::section(ui, &th, "Pick", "Choosing faces: click them on the model or in the flat view", true, |ui| {
        ui.horizontal_wrapped(|ui| {
            if theme::button_icon(ui, &th, Some(Icon::UvPiece), "Whole piece", "A click in the flat view picks the whole piece (everything up to the seams)", app.uv.pick_piece, true).clicked() {
                app.uv.pick_piece = true;
            }
            if theme::button_icon(ui, &th, Some(Icon::UvFace), "One face", "A click in the flat view picks just one face", !app.uv.pick_piece, true).clicked() {
                app.uv.pick_piece = false;
            }
        });
        ui.horizontal_wrapped(|ui| {
            for (op, help) in [("All", "Pick everything (A)"), ("None", "Pick nothing (Alt+A)"), ("Invert", "Swap picked and not picked (Ctrl+I)"), ("Linked", "Add everything joined to the picked faces (L)"), ("Grow", "Pick one ring more (Ctrl +)")] {
                if b(ui, op, help) {
                    shape::select_op(app, op);
                }
            }
        });
    });
    theme::section(ui, &th, "Seams", "Seams are where the surface gets cut so it can lie flat (red lines)", true, |ui| {
        ui.colored_label(th.text_dim, "Pick edges on the model (Shape tab's Edge mode works too), then:");
        ui.horizontal_wrapped(|ui| {
            for (op, help) in [
                ("Mark seam", "Cut the texture along the picked edges"),
                ("Clear seam", "Join the texture back along the picked edges"),
                ("Seams from texture", "Put seams wherever the model's texture is already split (how the game made it)"),
                ("Clear all seams", "Remove every seam"),
            ] {
                if b(ui, op, help) {
                    run(app, op);
                }
            }
        });
    });
    theme::section(ui, &th, "Unwrap", "Lay the picked faces flat (the whole model when nothing is picked)", true, |ui| {
        ui.horizontal_wrapped(|ui| {
            if theme::button_icon(ui, &th, Some(Icon::UvUnwrap), "Unwrap", "Cut at the seams, lay each piece flat with as little stretching as possible, and pack them into the square (U)", false, true).clicked() {
                run(app, "Unwrap");
            }
            if theme::button_icon(ui, &th, Some(Icon::UvProjectView), "Project from view", "Lay the picked faces out exactly as the camera sees them, like a slide projector", false, true).clicked() {
                run(app, "Project from view");
            }
        });
        ui.add(egui::Slider::new(&mut app.uv.margin, 0.0..=0.1).text("gap")).on_hover_text("Space between pieces when they're packed, as a part of the square");
    });
    theme::section(ui, &th, "Arrange", "Move, turn and scale the picked pieces over the texture", true, |ui| {
        ui.colored_label(th.text_dim, "Drag orange pieces in the flat view, or G move, R turn, S scale (X/Y lock, Ctrl snaps)");
        ui.horizontal_wrapped(|ui| {
            for (op, help) in [
                ("Flip across", "Mirror the picked pieces left to right"),
                ("Flip up/down", "Mirror the picked pieces top to bottom"),
                ("Turn 90°", "Turn the picked pieces a quarter turn"),
                ("Fit to square", "Scale and move the picked pieces to fill the texture"),
                ("Match neighbours", "Lay the picked faces' texture (and vertex colour) on so it carries on from the faces round them, e.g. after filling a hole in the ground"),
            ] {
                if b(ui, op, help) {
                    run(app, op);
                }
            }
        });
    });
    theme::section(ui, &th, "Show", "What the flat view shows", true, |ui| {
        ui.checkbox(&mut app.uv.show_texture, "Texture behind").on_hover_text("Show the model's texture under the pieces (a checkerboard when off)");
        ui.checkbox(&mut app.uv.show_stretch, "Stretch colours").on_hover_text("Green = even, red = stretched, blue = squashed");
        if used_sets.len() > 1 {
            ui.horizontal(|ui| {
                ui.label("UV set");
                for k in &used_sets {
                    if theme::button(ui, &th, &k.to_string(), "Which of the model's uv sets to edit (0 is the main texture)", app.uv.set == *k, true).clicked() {
                        app.uv.set = *k;
                    }
                }
            });
        }
        let cur = app.uv.texture;
        egui::ComboBox::from_label("Texture")
            .selected_text(cur.and_then(|t| tex_names.get(t).cloned()).unwrap_or_else(|| "The picked faces' own".into()))
            .show_ui(ui, |ui| {
                ui.selectable_value(&mut app.uv.texture, None, "The picked faces' own");
                for (i, n) in tex_names.iter().enumerate() {
                    ui.selectable_value(&mut app.uv.texture, Some(i), n);
                }
            })
            .response
            .on_hover_text("Which texture is shown behind (only faces that use it are drawn)");
        if b(ui, "Reset view", "Zoom and centre the flat view back to the square (Home)") {
            app.uv.zoom = 1.0;
            app.uv.pan = Vec2::ZERO;
        }
    });
    if !app.shape.msg.is_empty() {
        ui.colored_label(th.text_dim, &app.shape.msg);
    }
}
