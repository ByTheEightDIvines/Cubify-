use std::collections::{HashMap, HashSet};

use cubify_mesh::mesh;
use cubify_paint::project::{self, Options, ProjTri, Stencil};
use eframe::egui::{self, Color32, Pos2, Stroke};
use serde_json::{json, Value};

use crate::camera::Camera;
use crate::{painttab, shape, theme, App};
use crate::icons::Icon;

pub struct ProjectState {
    pub stencil: Option<Stencil>,
    pub name: String,
    pub opts: Options,
    pub only_picked: bool,
    pub protect_picked: bool,
    pub preview: f32,
    pub bookmarks: Vec<(String, Camera)>,
    pub view_size: [f32; 2],
    stamps: u32,
    drag: Option<(Pos2, [f32; 2])>,
    tex: Option<(egui::TextureHandle, usize)>,
    revision: usize,
    pub msg: String,
}

impl Default for ProjectState {
    fn default() -> Self {
        Self {
            stencil: None,
            name: String::new(),
            opts: Options::default(),
            only_picked: false,
            protect_picked: false,
            preview: 0.6,
            bookmarks: Vec::new(),
            view_size: [1280.0, 720.0],
            stamps: 0,
            drag: None,
            tex: None,
            revision: 0,
            msg: String::new(),
        }
    }
}

pub fn load_picture(app: &mut App, path: &std::path::Path) -> Result<(), String> {
    let (w, h, rgba) = painttab::decode_picture(path)?;
    let keep = app.project.stencil.take();
    let mut s = Stencil::new(w, h, cubify_paint::from_rgba8(&rgba));
    if let Some(k) = keep {
        s.center = k.center;
        s.size = k.size;
        s.angle = k.angle;
        s.opacity = k.opacity;
    }
    app.project.stencil = Some(s);
    app.project.name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    app.project.revision += 1;
    app.project.msg = format!("Picture {} ({w}×{h}): drag it into place, then Stamp", app.project.name);
    Ok(())
}

fn choose_picture(app: &mut App) {
    if let Some(p) = rfd::FileDialog::new().add_filter("Picture", &["png", "jpg", "jpeg"]).pick_file() {
        if let Err(e) = load_picture(app, &p) {
            app.project.msg = format!("Can't open that picture: {e}");
        }
    }
}

pub fn stamp(app: &mut App, vw: f32, vh: f32) -> Result<Value, String> {
    painttab::sync_model(app);
    let stencil = app.project.stencil.clone().ok_or("choose a picture first")?;
    let s = app.shape.session.as_ref().ok_or("click a model first")?;
    let m = &s.mesh;
    let picked: HashSet<usize> = if app.project.only_picked || app.project.protect_picked { m.selected_faces().into_iter().collect() } else { HashSet::new() };
    let mut opts = app.project.opts.clone();
    if app.project.only_picked {
        if picked.is_empty() {
            return Err("\"only the picked faces\" is on but no faces are picked".into());
        }
        opts.only = Some(picked.clone());
    }
    if app.project.protect_picked {
        opts.protect.extend(picked.iter().copied());
    }
    let mut faces_by_tex: HashMap<usize, Vec<usize>> = HashMap::new();
    let mut tris: Vec<ProjTri> = Vec::with_capacity(m.tris.len());
    for (f, t) in m.tris.iter().enumerate() {
        let pt = m.tri_points(t);
        if let Some(ti) = painttab::face_texture(s, f) {
            faces_by_tex.entry(ti).or_default().push(f);
        }
        tris.push(ProjTri { uv: t.c.map(|c| m.corners[c as usize].uv[0]), pos: pt.map(|p| m.points[p as usize]), normal: m.tri_normal(t), face: f, target: false });
    }
    let face_tex: Vec<Option<usize>> = (0..m.tris.len()).map(|f| painttab::face_texture(s, f)).collect();
    let cam = app.camera.clone();
    let (fwd, _, _) = cam.basis();
    let eye = cam.eye();
    let (w, h) = (vw.max(16.0), vh.max(16.0));
    let to_screen = |p: [f32; 3]| -> Option<[f32; 3]> {
        let (q, front) = cam.project(p, w, h);
        front.then(|| [q[0], q[1], mesh::dot(mesh::sub(p, eye), fwd)])
    };
    let bias = cam.distance * 0.004;
    let mut textures: Vec<usize> = faces_by_tex.keys().copied().collect();
    textures.sort_unstable();
    let mut out = Vec::new();
    app.project.stamps += 1;
    let n = app.project.stamps;
    for ti in textures {
        if !painttab::ensure_doc(app, ti) {
            continue;
        }
        let (tw, th) = {
            let d = &app.paint.docs[&ti];
            (d.width, d.height)
        };
        for (f, tr) in tris.iter_mut().enumerate() {
            tr.target = face_tex[f] == Some(ti);
        }
        let mut layer = vec![[0.0f32; 4]; (tw * th) as usize];
        let rep = project::project(&mut layer, tw, th, &tris, &stencil, w as u32, h as u32, eye, &to_screen, &opts, bias);
        if rep.texels == 0 {
            continue;
        }
        painttab::record(app, ti, "Stamp");
        let meta = json!({
            "stamp": n,
            "picture": app.project.name,
            "camera": { "target": cam.target, "yaw": cam.yaw, "pitch": cam.pitch, "distance": cam.distance, "fov": cam.fovy },
            "view": [w, h],
            "stencil": { "center": stencil.center, "size": stencil.size, "aspect": stencil.aspect, "angle": stencil.angle, "opacity": stencil.opacity, "flip_x": stencil.flip_x, "flip_y": stencil.flip_y },
            "options": { "max_angle": opts.max_angle, "fade": opts.fade, "padding": opts.padding, "only_picked": app.project.only_picked, "protect_picked": app.project.protect_picked },
        });
        let tex_name = app.shape.session.as_ref().and_then(|s| s.bmd.texture_names.get(ti).cloned()).unwrap_or_default();
        if let Some(d) = app.paint.docs.get_mut(&ti) {
            let at = d.layers.len();
            let mut l = cubify_paint::Layer::empty(&format!("Stamp {n}: {}", app.project.name), tw, th);
            l.pixels = layer;
            l.meta = meta.to_string();
            d.layers.insert(at, l);
            d.active = at;
        }
        out.push(json!({ "texture": ti, "name": tex_name, "texels": rep.texels, "faces": rep.faces, "hidden_faces": rep.hidden, "turned_away_faces": rep.turned_away }));
    }
    if out.is_empty() {
        return Err("the picture didn't land on any face you can see (move it over the model, or turn the camera)".into());
    }
    painttab::bump(app);
    painttab::push(app, true);
    let total: usize = out.iter().map(|o| o["texels"].as_u64().unwrap_or(0) as usize).sum();
    app.project.msg = format!("Stamp {n}: {total} texels on {} textures (each is a layer in the Paint tab)", out.len());
    Ok(json!({ "stamp": n, "textures": out }))
}

pub fn view_input(app: &mut App, ctx: &egui::Context, rect: egui::Rect, resp: &egui::Response) {
    app.project.view_size = [rect.width(), rect.height()];
    let mouse = ctx.input(|i| i.pointer.hover_pos()).unwrap_or(rect.center());
    let d = resp.drag_delta();
    if resp.dragged_by(egui::PointerButton::Secondary) {
        app.camera.orbit(d.x, d.y);
    } else if resp.dragged_by(egui::PointerButton::Middle) {
        app.camera.pan(d.x, d.y);
    }
    if resp.hovered() {
        let (scroll, shift, ctrl) = ctx.input(|i| (i.smooth_scroll_delta.y + i.smooth_scroll_delta.x, i.modifiers.shift, i.modifiers.ctrl));
        if scroll != 0.0 {
            match (app.project.stencil.as_mut(), shift, ctrl) {
                (Some(s), true, _) => s.size = (s.size * (1.0 + scroll * 0.002)).clamp(0.01, 20.0),
                (Some(s), _, true) => s.angle += scroll * 0.003,
                _ => app.camera.zoom(scroll),
            }
        }
        if !ctx.wants_keyboard_input() && ctx.input(|i| i.key_pressed(egui::Key::Enter)) {
            if let Err(e) = stamp(app, rect.width(), rect.height()) {
                app.project.msg = e;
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
                    app.project.msg = e;
                }
            }
        }
        return;
    }
    if resp.drag_started_by(egui::PointerButton::Primary) {
        if let Some(s) = &app.project.stencil {
            app.project.drag = Some((mouse, s.center));
        }
    }
    if let (Some((start, c0)), Some(s)) = (app.project.drag, app.project.stencil.as_mut()) {
        let dv = mouse - start;
        s.center = [c0[0] + dv.x / rect.width(), c0[1] + dv.y / rect.height()];
        if !ctx.input(|i| i.pointer.primary_down()) {
            app.project.drag = None;
        }
    }
}

pub fn overlay(app: &mut App, ui: &egui::Ui, rect: egui::Rect) {
    let p = ui.painter_at(rect);
    if app.shape.session.is_none() {
        let t = app.themes.theme();
        p.text(rect.center_top() + egui::vec2(0.0, 24.0), egui::Align2::CENTER_TOP, "Click a model to project onto it", egui::TextStyle::Body.resolve(ui.style()), t.title_text);
        return;
    }
    let Some(s) = app.project.stencil.as_ref() else {
        p.text(rect.left_top() + egui::vec2(8.0, 8.0), egui::Align2::LEFT_TOP, "Choose a picture (right panel), place it, press Stamp", egui::FontId::proportional(13.0), Color32::WHITE);
        return;
    };
    let need = app.project.tex.as_ref().is_none_or(|(_, r)| *r != app.project.revision);
    if need {
        let img = egui::ColorImage::from_rgba_unmultiplied([s.width as usize, s.height as usize], &cubify_paint::to_rgba8(&s.pixels));
        let h = ui.ctx().load_texture("project-stencil", img, egui::TextureOptions::LINEAR);
        app.project.tex = Some((h, app.project.revision));
    }
    let s = app.project.stencil.as_ref().expect("stencil");
    let c = s.corners(rect.width(), rect.height()).map(|q| rect.min + egui::vec2(q[0], q[1]));
    if let Some((h, _)) = &app.project.tex {
        let mut uv = [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]];
        if s.flip_x {
            uv = uv.map(|u| [1.0 - u[0], u[1]]);
        }
        if s.flip_y {
            uv = uv.map(|u| [u[0], 1.0 - u[1]]);
        }
        let mut mesh = egui::Mesh::with_texture(h.id());
        let tint = Color32::from_white_alpha((app.project.preview * s.opacity * 255.0) as u8);
        for k in 0..4 {
            mesh.vertices.push(egui::epaint::Vertex { pos: c[k], uv: egui::pos2(uv[k][0], uv[k][1]), color: tint });
        }
        mesh.indices.extend_from_slice(&[0, 1, 2, 0, 2, 3]);
        p.add(egui::Shape::mesh(mesh));
    }
    for k in 0..4 {
        p.line_segment([c[k], c[(k + 1) % 4]], Stroke::new(1.0, Color32::from_rgb(80, 220, 255)));
    }
    p.text(rect.left_top() + egui::vec2(8.0, 8.0), egui::Align2::LEFT_TOP, "Left-drag moves the picture · Shift+wheel sizes · Ctrl+wheel turns · right-drag turns the camera · Enter stamps", egui::FontId::proportional(13.0), Color32::WHITE);
}

pub fn panel(app: &mut App, ui: &mut egui::Ui) {
    let th = app.themes.theme().clone();
    let b = |ui: &mut egui::Ui, text: &str, help: &str| theme::button(ui, &th, text, help, false, true).clicked();
    theme::title_bar(ui, &th, "Project");
    if app.shape.session.is_none() {
        ui.label("Click a model in the view to project onto it, or pick one here:");
        let names: Vec<String> = app.view.as_ref().map(|v| v.models.iter().filter(|m| !m.sky && m.visible).map(|m| m.name.clone()).collect()).unwrap_or_default();
        for n in names {
            if b(ui, &n, "Project onto this model") {
                if let Err(e) = shape::begin(app, &n) {
                    app.project.msg = e;
                }
            }
        }
        return;
    }
    theme::section(ui, &th, "Picture", "The picture to put on the model", true, |ui| {
        if b(ui, "Choose picture…", "A PNG or JPG to lay onto the model") {
            choose_picture(app);
        }
        if let Some(s) = app.project.stencil.as_mut() {
            ui.label(&app.project.name);
            ui.add(egui::Slider::new(&mut s.size, 0.01..=4.0).logarithmic(true).text("size")).on_hover_text("How tall the picture is on screen (Shift+wheel)");
            let mut deg = s.angle.to_degrees();
            if ui.add(egui::Slider::new(&mut deg, -180.0..=180.0).text("turn°")).on_hover_text("Ctrl+wheel").changed() {
                s.angle = deg.to_radians();
            }
            ui.add(egui::Slider::new(&mut s.aspect, 0.2..=5.0).logarithmic(true).text("stretch")).on_hover_text("Squash or stretch the picture sideways");
            ui.add(egui::Slider::new(&mut s.opacity, 0.0..=1.0).text("strength")).on_hover_text("How strongly the picture is laid on");
            ui.horizontal(|ui| {
                ui.checkbox(&mut s.flip_x, "Flip across");
                ui.checkbox(&mut s.flip_y, "Flip up/down");
            });
            if b(ui, "Centre it", "Put the picture back in the middle of the view") {
                s.center = [0.5, 0.5];
            }
        }
        ui.add(egui::Slider::new(&mut app.project.preview, 0.0..=1.0).text("preview")).on_hover_text("How see-through the picture is over the view (for lining it up)");
    });
    theme::section(ui, &th, "Where it lands", "Keep the picture off places it shouldn't go", true, |ui| {
        ui.add(egui::Slider::new(&mut app.project.opts.max_angle, 10.0..=89.0).text("steepest°")).on_hover_text("Faces turned further than this from the camera get nothing");
        ui.checkbox(&mut app.project.opts.fade, "Fade on steep faces").on_hover_text("Softly fade out as faces turn away, instead of a hard edge");
        let mut pad = app.project.opts.padding as f32;
        if ui.add(egui::Slider::new(&mut pad, 0.0..=8.0).step_by(1.0).text("seam padding")).on_hover_text("Spread a few texels past each piece's edge so seams don't show a line").changed() {
            app.project.opts.padding = pad as u32;
        }
        ui.checkbox(&mut app.project.only_picked, "Only the picked faces").on_hover_text("Pick faces in the Shape or UV tab first");
        ui.checkbox(&mut app.project.protect_picked, "Never the picked faces").on_hover_text("Protect the picked faces (e.g. the eyes) from the picture");
        ui.colored_label(th.text_dim, "Faces hidden behind others never get it.");
    });
    ui.add_space(6.0);
    let size = app.project.view_size;
    if theme::button_icon(ui, &th, Some(Icon::Stamp), "STAMP", "Lay the picture onto the model as you see it (Enter). Each stamp is its own layer in the Paint tab", false, app.project.stencil.is_some()).clicked() {
        if let Err(e) = stamp(app, size[0], size[1]) {
            app.project.msg = e;
        }
    }
    ui.add_space(6.0);
    theme::section(ui, &th, "Camera spots", "Remember camera positions to come back to", false, |ui| {
        if b(ui, "Remember this view", "Save the camera position") {
            let n = app.project.bookmarks.len() + 1;
            app.project.bookmarks.push((format!("View {n}"), app.camera.clone()));
        }
        let mut go = None;
        let mut del = None;
        for (i, (n, _)) in app.project.bookmarks.iter().enumerate() {
            ui.horizontal(|ui| {
                if theme::button(ui, &th, n, "Go back to this camera position", false, true).clicked() {
                    go = Some(i);
                }
                if theme::button(ui, &th, "✕", "Forget it", false, true).clicked() {
                    del = Some(i);
                }
            });
        }
        if let Some(i) = go {
            app.camera = app.project.bookmarks[i].1.clone();
        }
        if let Some(i) = del {
            app.project.bookmarks.remove(i);
        }
    });
    ui.horizontal_wrapped(|ui| {
        let can = app.paint.tex.and_then(|t| app.paint.history.get(&t)).and_then(|h| h.can_undo().map(String::from));
        if theme::button_icon(ui, &th, Some(Icon::Undo), "Undo", &format!("Undo {} on the current texture (Ctrl+Z in the Paint tab)", can.as_deref().unwrap_or("-")), false, can.is_some()).clicked() {
            painttab::undo(app, false);
        }
    });
    if !app.project.msg.is_empty() {
        ui.colored_label(th.text_dim, &app.project.msg);
    }
}
