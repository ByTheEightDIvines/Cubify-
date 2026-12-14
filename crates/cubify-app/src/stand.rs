use eframe::egui;

use crate::camera::Camera;
use crate::{linkrig, shape, theme, App};

pub struct StandState {
    pub actor: Option<String>,
    pub with: Vec<String>,
    pub pos: [f32; 3],
    pub yaw: f32,
    pub armed: bool,
    pub actor_cam: bool,
    pub choice: Option<String>,
}

impl Default for StandState {
    fn default() -> Self {
        Self { actor: None, with: Vec::new(), pos: [0.0; 3], yaw: 0.0, armed: false, actor_cam: false, choice: None }
    }
}

pub fn matrix(pos: [f32; 3], yaw: f32) -> [f32; 16] {
    let (s, c) = yaw.sin_cos();
    [c, 0.0, -s, 0.0, 0.0, 1.0, 0.0, 0.0, s, 0.0, c, 0.0, pos[0], pos[1], pos[2], 1.0]
}

fn rot(v: [f32; 3], a: f32) -> [f32; 3] {
    let (s, c) = a.sin_cos();
    [v[0] * c + v[2] * s, v[1], -v[0] * s + v[2] * c]
}

pub fn point_to_model(st: &StandState, p: [f32; 3]) -> [f32; 3] {
    rot([p[0] - st.pos[0], p[1] - st.pos[1], p[2] - st.pos[2]], -st.yaw)
}

pub fn point_to_world(st: &StandState, p: [f32; 3]) -> [f32; 3] {
    let r = rot(p, st.yaw);
    [r[0] + st.pos[0], r[1] + st.pos[1], r[2] + st.pos[2]]
}

pub fn to_model(st: &StandState, c: &Camera) -> Camera {
    Camera { target: point_to_model(st, c.target), yaw: c.yaw - st.yaw, ..c.clone() }
}

pub fn to_world(st: &StandState, c: &Camera) -> Camera {
    Camera { target: point_to_world(st, c.target), yaw: c.yaw + st.yaw, ..c.clone() }
}

pub fn editing_stood(app: &App) -> bool {
    match (&app.stand.actor, app.shape.session.as_ref()) {
        (Some(a), Some(s)) => &s.model == a || app.stand.with.iter().any(|w| w == &s.model),
        _ => false,
    }
}

pub fn apply(app: &mut App) {
    let m = app.stand.actor.as_ref().map(|_| matrix(app.stand.pos, app.stand.yaw));
    let names: Vec<String> = app.stand.actor.iter().cloned().chain(app.stand.with.iter().cloned()).collect();
    if let Some(v) = app.view.as_mut() {
        for gm in &mut v.models {
            gm.stand = if names.iter().any(|n| n == &gm.name) { m } else { None };
        }
    }
    if app.stand.actor_cam {
        if let Some((c, _)) = actor_bounds(app).map(|(lo, hi)| ([(lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0, (lo[2] + hi[2]) / 2.0], hi)) {
            app.camera.target = c;
        }
    }
}

pub fn actor_bounds(app: &App) -> Option<([f32; 3], [f32; 3])> {
    let name = app.stand.actor.as_ref().or(app.stand.choice.as_ref()).or(app.shape.session.as_ref().map(|s| &s.model))?;
    let v = app.view.as_ref()?;
    let gm = v.models.iter().find(|m| &m.name == name)?;
    let stood = app.stand.actor.as_deref() == Some(name.as_str());
    let mut lo = [f32::MAX; 3];
    let mut hi = [f32::MIN; 3];
    for x in [gm.min[0], gm.max[0]] {
        for y in [gm.min[1], gm.max[1]] {
            for z in [gm.min[2], gm.max[2]] {
                let p = if stood { point_to_world(&app.stand, [x, y, z]) } else { [x, y, z] };
                for k in 0..3 {
                    lo[k] = lo[k].min(p[k]);
                    hi[k] = hi[k].max(p[k]);
                }
            }
        }
    }
    Some((lo, hi))
}

pub fn frame_actor(app: &mut App) {
    if let Some((lo, hi)) = actor_bounds(app) {
        app.camera.frame(lo, hi);
        let size = ((hi[0] - lo[0]).powi(2) + (hi[1] - lo[1]).powi(2) + (hi[2] - lo[2]).powi(2)).sqrt();
        app.camera.distance = (size * 1.4).max(20.0);
    }
}

pub fn stand_at(app: &mut App, name: &str, pos: [f32; 3]) -> Result<(), String> {
    let eye = app.camera.eye();
    app.stand.yaw = (eye[0] - pos[0]).atan2(eye[2] - pos[2]);
    app.stand.pos = pos;
    app.stand.actor = Some(name.to_string());
    app.stand.with = match linkrig::part_of(name) {
        Some(linkrig::Part::Body) => {
            let arc = name.split_once(':').map(|x| x.0.to_string());
            app.view
                .as_ref()
                .map(|v| v.models.iter().filter(|m| m.name != name && m.name.split_once(':').map(|x| x.0.to_string()) == arc && !matches!(linkrig::part_of(&m.name), Some(linkrig::Part::Face | linkrig::Part::Head)) && !m.sky).map(|m| m.name.clone()).collect())
                .unwrap_or_default()
        }
        _ => Vec::new(),
    };
    if linkrig::part_of(name).is_some() {
        app.linkrig.whole = true;
    }
    if app.shape.session.as_ref().map(|s| s.model.as_str()) != Some(name) {
        shape::begin(app, name)?;
    }
    apply(app);
    if app.stand.actor_cam {
        frame_actor(app);
    }
    Ok(())
}

pub fn click(app: &mut App, rect: egui::Rect, mouse: egui::Pos2) -> bool {
    if !app.stand.armed {
        return false;
    }
    app.stand.armed = false;
    let Some(name) = app.stand.choice.clone() else { return true };
    let q = mouse - rect.min;
    let (o, d) = app.camera.ray(q.x, q.y, rect.width(), rect.height());
    let hit = app.view.as_ref().and_then(|v| v.pick(o, d).filter(|h| v.models[h.0].name != name).map(|h| h.3));
    let t = hit.or_else(|| (d[1].abs() > 1e-6).then(|| -o[1] / d[1]).filter(|t| *t > 0.0));
    match t {
        Some(t) => {
            let p = [o[0] + d[0] * t, o[1] + d[1] * t, o[2] + d[2] * t];
            if let Err(e) = stand_at(app, &name, p) {
                app.status = e;
            } else {
                app.status = format!("{} stands at ({:.0}, {:.0}, {:.0})", short(&name), p[0], p[1], p[2]);
            }
        }
        None => app.status = "Nothing there to stand on".into(),
    }
    true
}

fn short(n: &str) -> &str {
    n.rsplit(['/', '\\', ':']).next().unwrap_or(n)
}

pub fn bar(app: &mut App, ui: &mut egui::Ui) {
    let th = app.themes.theme().clone();
    let names: Vec<String> = app.view.as_ref().map(|v| v.models.iter().filter(|m| !m.sky).map(|m| m.name.clone()).collect()).unwrap_or_default();
    if names.is_empty() {
        return;
    }
    ui.separator();
    if app.stand.choice.as_ref().is_none_or(|c| !names.contains(c)) {
        app.stand.choice = app.shape.session.as_ref().map(|s| s.model.clone()).filter(|m| names.contains(m)).or_else(|| names.iter().find(|n| linkrig::part_of(n) == Some(linkrig::Part::Body)).cloned()).or_else(|| names.first().cloned());
    }
    let cur = app.stand.choice.clone().unwrap_or_default();
    egui::ComboBox::from_id_salt("actor").width(140.0).selected_text(short(&cur)).show_ui(ui, |ui| {
        for n in &names {
            ui.selectable_value(&mut app.stand.choice, Some(n.clone()), short(n));
        }
    }).response.on_hover_text("The actor: the model to stand in the scene and edit");
    if theme::button(ui, &th, "Stand here", "Then click a spot in the scene: the actor stands there, facing you, ready to edit", app.stand.armed, true).clicked() {
        app.stand.armed = !app.stand.armed;
    }
    let stood = app.stand.actor.is_some();
    if stood {
        let mut deg = app.stand.yaw.to_degrees();
        if ui.add(egui::DragValue::new(&mut deg).speed(1.0).suffix("°")).on_hover_text("Turn the actor (drag)").changed() {
            app.stand.yaw = deg.rem_euclid(360.0).to_radians();
        }
    }
    let was = app.stand.actor_cam;
    if theme::button(ui, &th, "Actor camera", "The camera orbits round the actor, as if no scene were loaded (F frames it)", app.stand.actor_cam, true).clicked() {
        app.stand.actor_cam = !was;
        if app.stand.actor_cam {
            frame_actor(app);
        }
    }
    if stood && theme::button(ui, &th, "Unstand", "Put the actor back where it was loaded", false, true).clicked() {
        app.stand.actor = None;
        app.stand.with.clear();
        apply(app);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn camera_round_trip_and_alignment() {
        let st = StandState { actor: Some("a".into()), pos: [100.0, 5.0, -40.0], yaw: 0.7, ..Default::default() };
        let c = Camera { target: [10.0, 20.0, 30.0], yaw: 0.3, pitch: 0.2, distance: 150.0, fovy: 0.9, ortho: false, fly_speed: 3000.0 };
        let back = to_world(&st, &to_model(&st, &c));
        for k in 0..3 {
            assert!((back.target[k] - c.target[k]).abs() < 1e-3);
        }
        assert!((back.yaw - c.yaw).abs() < 1e-6);
        let p = [3.0, 7.0, -2.0];
        let (a, _) = to_model(&st, &c).project(p, 800.0, 600.0);
        let (b, _) = c.project(point_to_world(&st, p), 800.0, 600.0);
        assert!((a[0] - b[0]).abs() < 0.05 && (a[1] - b[1]).abs() < 0.05, "{a:?} vs {b:?}");
        let m = matrix(st.pos, st.yaw);
        let w = point_to_world(&st, p);
        let mx = [m[0] * p[0] + m[4] * p[1] + m[8] * p[2] + m[12], m[1] * p[0] + m[5] * p[1] + m[9] * p[2] + m[13], m[2] * p[0] + m[6] * p[1] + m[10] * p[2] + m[14]];
        for k in 0..3 {
            assert!((mx[k] - w[k]).abs() < 1e-4);
        }
    }
}
