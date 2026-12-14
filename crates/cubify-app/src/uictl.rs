//! Full control for the AI, the same as a person has: a picture of the whole Cubify window (`screen`), and the
//! mouse and keyboard on it (`mouse`, `key`, `type`). The events go in through eframe's raw-input hook, one step a
//! frame, so every panel, button, drag and hotkey sees them exactly as if they came from the real mouse/keyboard.
//! These commands answer a few frames later (after the events have been seen), so they run outside
//! `commands::run`.

use std::collections::VecDeque;
use std::time::Instant;

use eframe::egui::{self, Event, Key, Modifiers, MouseWheelUnit, PointerButton, Pos2, Vec2};
use serde_json::{json, Value};

use crate::link::{self, Command, Link};
use crate::App;

pub const COMMANDS: [&str; 5] = ["screen", "mouse", "key", "type", "locate"];

#[derive(Default)]
pub struct UiCtl {
    /// Events to send, one list a frame, with the modifiers held during that frame.
    queue: VecDeque<(Vec<Event>, Modifiers)>,
    /// The command waiting for its answer.
    waiting: Option<Waiting>,
    /// Physical pixels per egui point of the last frame (pictures are in pixels).
    pub ppp: f32,
    /// Where the 3D view is in the window (points), set every frame.
    pub view_rect: Option<egui::Rect>,
    held: Modifiers,
    last_pos: Option<Pos2>,
}

struct Waiting {
    id: String,
    cmd: String,
    started: Instant,
    shot: bool,
    after: usize,
    report: Value,
}

fn num(b: &Value, k: &str) -> Option<f32> {
    b.get(k).and_then(|v| v.as_f64().or_else(|| v.as_str().and_then(|s| s.trim().parse().ok()))).map(|v| v as f32)
}

fn flag(b: &Value, k: &str) -> bool {
    b.get(k).and_then(|v| v.as_bool()).unwrap_or(false)
}

fn mods(b: &Value) -> Modifiers {
    let ctrl = flag(b, "ctrl");
    Modifiers { alt: flag(b, "alt"), ctrl, shift: flag(b, "shift"), mac_cmd: false, command: ctrl }
}

fn button(b: &Value) -> Result<PointerButton, String> {
    Ok(match b.get("button").and_then(|v| v.as_str()).unwrap_or("left") {
        "left" | "primary" => PointerButton::Primary,
        "right" | "secondary" => PointerButton::Secondary,
        "middle" => PointerButton::Middle,
        o => return Err(format!("button \"{o}\": use left, right or middle")),
    })
}

/// A command for this module: queue its events. Returns an immediate answer only for errors and `locate`.
pub fn start(app: &mut App, ctx: &egui::Context, cmd: &Command) -> Option<Value> {
    let b = &cmd.body;
    let name = b.get("cmd").and_then(|c| c.as_str()).unwrap_or("").to_string();
    let fail = |e: String| Some(json!({ "id": cmd.id, "cmd": name, "ok": false, "error": e, "images": [], "ms": 0 }));
    let ppp = ctx.pixels_per_point();
    app.uictl.ppp = ppp;
    // positions come in window pixels (as in the `screen` picture); egui works in points
    let at = |k: &str| -> Option<Pos2> {
        let a = b.get(k)?.as_array()?;
        Some(Pos2::new(a.first()?.as_f64()? as f32 / ppp, a.get(1)?.as_f64()? as f32 / ppp))
    };
    let xy = || -> Option<Pos2> { Some(Pos2::new(num(b, "x")? / ppp, num(b, "y")? / ppp)) };
    let m = mods(b);
    let q = &mut app.uictl.queue;
    let mut report = json!({});
    match name.as_str() {
        "screen" => {
            ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(egui::UserData::default()));
        }
        "locate" => {
            let Some(p) = b.get("world").and_then(|v| v.as_array()).and_then(|a| Some([a.first()?.as_f64()? as f32, a.get(1)?.as_f64()? as f32, a.get(2)?.as_f64()? as f32])) else {
                return fail("locate needs \"world\": [x, y, z]".into());
            };
            let Some(r) = app.uictl.view_rect else { return fail("the 3D view isn't showing".into()) };
            let (s, front) = app.camera.project(p, r.width(), r.height());
            let px = [(r.min.x + s[0]) * ppp, (r.min.y + s[1]) * ppp];
            let inside = front && s[0] >= 0.0 && s[1] >= 0.0 && s[0] <= r.width() && s[1] <= r.height();
            return Some(json!({ "id": cmd.id, "cmd": name, "ok": true, "images": [], "ms": 0, "result": {
                "window_pixel": [px[0].round(), px[1].round()], "in_view": inside,
                "view_rect_pixels": [[r.min.x * ppp, r.min.y * ppp], [r.max.x * ppp, r.max.y * ppp]],
            } }));
        }
        "mouse" => {
            let action = b.get("action").and_then(|v| v.as_str()).unwrap_or("click");
            let btn = match button(b) {
                Ok(x) => x,
                Err(e) => return fail(e),
            };
            let Some(p) = xy().or_else(|| at("from")) else { return fail("mouse needs \"x\" and \"y\" (window pixels, as in the screen picture)".into()) };
            let mv = |p: Pos2| Event::PointerMoved(p);
            let press = |p: Pos2, down: bool| Event::PointerButton { pos: p, button: btn, pressed: down, modifiers: m };
            match action {
                "move" => q.push_back((vec![mv(p)], m)),
                "click" => {
                    q.push_back((vec![mv(p)], m));
                    q.push_back((vec![press(p, true)], m));
                    q.push_back((vec![press(p, false)], m));
                }
                "double" => {
                    q.push_back((vec![mv(p)], m));
                    q.push_back((vec![press(p, true)], m));
                    q.push_back((vec![press(p, false)], m));
                    q.push_back((vec![press(p, true)], m));
                    q.push_back((vec![press(p, false)], m));
                }
                "down" => {
                    q.push_back((vec![mv(p)], m));
                    q.push_back((vec![press(p, true)], m));
                }
                "up" => q.push_back((vec![mv(p), press(p, false)], m)),
                "drag" => {
                    let Some(to) = at("to") else { return fail("drag needs \"to\": [x, y] (window pixels)".into()) };
                    let steps = num(b, "steps").unwrap_or(12.0).clamp(2.0, 300.0) as usize;
                    q.push_back((vec![mv(p)], m));
                    q.push_back((vec![press(p, true)], m));
                    for k in 1..=steps {
                        let t = k as f32 / steps as f32;
                        q.push_back((vec![mv(p + (to - p) * t)], m));
                    }
                    q.push_back((vec![press(to, false)], m));
                }
                "scroll" => {
                    let dy = num(b, "amount").unwrap_or(1.0);
                    let dx = num(b, "amount_x").unwrap_or(0.0);
                    q.push_back((vec![mv(p)], m));
                    q.push_back((vec![Event::MouseWheel { unit: MouseWheelUnit::Line, delta: Vec2::new(dx, dy), modifiers: m }], m));
                }
                o => return fail(format!("action \"{o}\": use click, double, down, up, move, drag or scroll")),
            }
            report = json!({ "action": action, "at": [num(b, "x"), num(b, "y")] });
        }
        "key" => {
            let k = b.get("key").and_then(|v| v.as_str()).unwrap_or("");
            let Some(key) = Key::from_name(k).or_else(|| Key::from_name(&k.to_ascii_uppercase())) else {
                return fail(format!("no key \"{k}\": use names like A, Z, F1, Escape, Enter, Delete, Tab, Space, ArrowUp, Num1"));
            };
            let times = num(b, "times").unwrap_or(1.0).clamp(1.0, 100.0) as usize;
            for _ in 0..times {
                let ev = |down| Event::Key { key, physical_key: Some(key), pressed: down, repeat: false, modifiers: m };
                q.push_back((vec![ev(true)], m));
                q.push_back((vec![ev(false)], m));
            }
            report = json!({ "key": k, "times": times });
        }
        "type" => {
            let t = b.get("text").and_then(|v| v.as_str()).unwrap_or("").to_string();
            if t.is_empty() {
                return fail("type needs \"text\"".into());
            }
            q.push_back((vec![Event::Text(t.clone())], m));
            if flag(b, "enter") {
                let ev = |down| Event::Key { key: Key::Enter, physical_key: Some(Key::Enter), pressed: down, repeat: false, modifiers: m };
                q.push_back((vec![ev(true)], m));
                q.push_back((vec![ev(false)], m));
            }
            report = json!({ "typed": t.chars().count() });
        }
        _ => return fail(format!("unknown command {name}")),
    }
    // a picture after the input, when asked (so the result of a click can be seen at once)
    let shot = name == "screen" || flag(b, "screen");
    app.uictl.waiting = Some(Waiting { id: cmd.id.clone(), cmd: name, started: Instant::now(), shot, after: 2, report });
    ctx.request_repaint();
    None
}

impl UiCtl {
    pub fn busy(&self) -> bool {
        self.waiting.is_some()
    }

    /// eframe's raw-input hook: this frame's events.
    pub fn inject(&mut self, raw: &mut egui::RawInput) {
        if let Some((events, m)) = self.queue.pop_front() {
            for e in &events {
                if let Event::PointerMoved(p) = e {
                    self.last_pos = Some(*p);
                }
            }
            raw.modifiers = m;
            self.held = m;
            raw.events.extend(events);
            raw.focused = true;
        } else if self.held != Modifiers::default() {
            self.held = Modifiers::default();
        }
    }
}

/// Every frame: answer the waiting command once its events have gone through (and its picture has arrived).
pub fn tick(app: &mut App, ctx: &egui::Context, link: &Link) {
    let Some(w) = app.uictl.waiting.as_mut() else { return };
    ctx.request_repaint();
    if !app.uictl.queue.is_empty() {
        return;
    }
    if w.after > 0 {
        w.after -= 1;
        if w.after == 0 && w.shot && w.cmd != "screen" {
            ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(egui::UserData::default()));
        }
        return;
    }
    let mut images: Vec<String> = Vec::new();
    let mut result = w.report.clone();
    if w.shot {
        let shot = ctx.input(|i| {
            i.raw.events.iter().find_map(|e| match e {
                Event::Screenshot { image, .. } => Some(image.clone()),
                _ => None,
            })
        });
        match shot {
            Some(img) => {
                let path = link.image_path(&w.id, 1);
                let px: Vec<u8> = img.pixels.iter().flat_map(|c| [c.r(), c.g(), c.b(), 255]).collect();
                let out = crate::image::Image { w: img.size[0] as u32, h: img.size[1] as u32, px };
                if let Err(e) = link::write_image(&out, &path) {
                    result["picture_error"] = json!(e);
                } else {
                    images.push(path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default());
                }
                let ppp = ctx.pixels_per_point();
                result["window_pixels"] = json!(img.size);
                result["pixels_per_point"] = json!(ppp);
                if let Some(r) = app.uictl.view_rect {
                    result["view_rect_pixels"] = json!([[r.min.x * ppp, r.min.y * ppp], [r.max.x * ppp, r.max.y * ppp]]);
                }
                result["tab"] = json!(format!("{:?}", app.tab));
            }
            None if w.started.elapsed().as_secs_f32() < 5.0 => return,
            None => result["picture_error"] = json!("the window didn't send a picture (is it minimised?)"),
        }
    }
    let answer = json!({ "id": w.id, "cmd": w.cmd, "ok": true, "result": result, "images": images, "ms": w.started.elapsed().as_millis() as u64 });
    link.answer(&w.id, &answer);
    app.uictl.waiting = None;
}
