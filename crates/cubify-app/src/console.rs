use serde_json::{json, Map, Value};

use eframe::egui;

#[derive(Default)]
pub struct Console {
    pub open: bool,
    input: String,
    history: Vec<String>,
    hist_pos: Option<usize>,
    lines: Vec<(bool, String)>,
    pub pending: Option<Value>,
    pub count: u64,
    image: Option<(String, egui::TextureHandle)>,
    focus: bool,
    gpt: Option<crate::gpt::Job>,
}

fn tokens(s: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut quote = false;
    let mut depth = 0i32;
    for c in s.chars() {
        match c {
            '"' => {
                quote = !quote;
                cur.push(c);
            }
            '[' | '{' if !quote => {
                depth += 1;
                cur.push(c);
            }
            ']' | '}' if !quote => {
                depth -= 1;
                cur.push(c);
            }
            c if c.is_whitespace() && !quote && depth <= 0 => {
                if !cur.is_empty() {
                    out.push(std::mem::take(&mut cur));
                }
            }
            c => cur.push(c),
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

fn value(s: &str) -> Value {
    if s.len() >= 2 && s.starts_with('"') && s.ends_with('"') {
        return Value::String(s[1..s.len() - 1].to_string());
    }
    serde_json::from_str(s).unwrap_or_else(|_| Value::String(s.to_string()))
}

pub fn parse(line: &str) -> Result<Value, String> {
    let line = line.trim();
    if line.starts_with('{') {
        let v: Value = serde_json::from_str(line).map_err(|e| format!("not valid JSON: {e}"))?;
        return if v.get("cmd").is_some() { Ok(v) } else { Err("the JSON needs a \"cmd\"".into()) };
    }
    let t = tokens(line);
    let Some(cmd) = t.first() else { return Err(String::new()) };
    let mut o = Map::new();
    o.insert("cmd".into(), json!(cmd));
    let mut args = Vec::new();
    for tok in &t[1..] {
        match tok.split_once('=') {
            Some((k, v)) if !k.is_empty() && !k.contains('"') => {
                o.insert(k.to_string(), value(v));
            }
            _ => args.push(value(tok)),
        }
    }
    if !args.is_empty() {
        match cmd.as_str() {
            "open" => {
                o.insert("paths".into(), Value::Array(args));
            }
            "mcp" => {
                o.insert("action".into(), args[0].clone());
                if let Some(p) = args.get(1) {
                    o.insert("path".into(), p.clone());
                }
            }
            _ => {
                o.insert("args".into(), Value::Array(args));
            }
        }
    }
    Ok(Value::Object(o))
}

impl Console {
    pub fn keys(&mut self, ctx: &egui::Context) {
        if ctx.input(|i| i.modifiers.ctrl && i.modifiers.shift && i.key_pressed(egui::Key::F12)) {
            self.open = !self.open;
            self.focus = self.open;
        }
    }

    pub fn print(&mut self, ok: bool, text: impl Into<String>) {
        let mut t: String = text.into();
        if t.len() > 6000 {
            t.truncate(6000);
            t.push_str("\n… (cut short)");
        }
        self.lines.push((ok, t));
        if self.lines.len() > 300 {
            self.lines.drain(..self.lines.len() - 300);
        }
    }

    pub fn show_image(&mut self, ctx: &egui::Context, path: &std::path::Path) {
        if let Ok(img) = crate::themewin::load_png(path) {
            let name = path.display().to_string();
            self.image = Some((name.clone(), ctx.load_texture(name, img, egui::TextureOptions::LINEAR)));
        }
    }

    pub fn window(&mut self, ctx: &egui::Context) {
        if !self.open {
            return;
        }
        let mut open = true;
        egui::Window::new("Console").open(&mut open).default_width(640.0).default_height(460.0).resizable(true).show(ctx, |ui| {
            let input_h = ui.text_style_height(&egui::TextStyle::Monospace) + 14.0;
            let img_h = if self.image.is_some() { 170.0 } else { 0.0 };
            egui::ScrollArea::vertical().stick_to_bottom(true).max_height((ui.available_height() - input_h - img_h - 8.0).max(80.0)).show(ui, |ui| {
                for (ok, l) in &self.lines {
                    let c = if *ok { ui.visuals().text_color() } else { ui.visuals().error_fg_color };
                    ui.add(egui::Label::new(egui::RichText::new(l).monospace().color(c)).wrap());
                }
            });
            if let Some((name, tex)) = &self.image {
                let s = tex.size_vec2();
                let k = (160.0 / s.y.max(1.0)).min(ui.available_width() / s.x.max(1.0));
                ui.image((tex.id(), s * k)).on_hover_text(name.as_str());
            }
            let edit = ui.add(egui::TextEdit::singleline(&mut self.input).font(egui::TextStyle::Monospace).desired_width(f32::INFINITY).hint_text("help"));
            if self.focus {
                edit.request_focus();
                self.focus = false;
            }
            let (enter, up, down) = ui.input(|i| (i.key_pressed(egui::Key::Enter), i.key_pressed(egui::Key::ArrowUp), i.key_pressed(egui::Key::ArrowDown)));
            if edit.has_focus() || edit.lost_focus() {
                if up && !self.history.is_empty() {
                    let p = self.hist_pos.map(|p| p.saturating_sub(1)).unwrap_or(self.history.len() - 1);
                    self.hist_pos = Some(p);
                    self.input = self.history[p].clone();
                }
                if down {
                    if let Some(p) = self.hist_pos {
                        if p + 1 < self.history.len() {
                            self.hist_pos = Some(p + 1);
                            self.input = self.history[p + 1].clone();
                        } else {
                            self.hist_pos = None;
                            self.input.clear();
                        }
                    }
                }
            }
            if enter && edit.lost_focus() {
                let line = std::mem::take(&mut self.input);
                self.hist_pos = None;
                self.focus = true;
                if !line.trim().is_empty() {
                    self.history.push(line.clone());
                    self.print(true, format!("> {line}"));
                    self.submit(&line);
                }
            }
        });
        if !open {
            self.open = false;
        }
    }

    fn submit(&mut self, line: &str) {
        let t = line.trim();
        if t == "gpt" || t.starts_with("gpt ") {
            let rest = t[3..].trim();
            match rest {
                "status" | "" => match self.gpt.as_mut().map(crate::gpt::status) {
                    Some((ok, s)) => self.print(ok, s),
                    None => self.print(true, "no gpt job yet: gpt <what to paint>"),
                },
                "stop" => match self.gpt.take() {
                    Some(mut j) => {
                        let _ = j.child.kill();
                        self.print(true, "stopped");
                    }
                    None => self.print(true, "nothing running"),
                },
                p => {
                    if let Some((true, _)) = self.gpt.as_mut().map(crate::gpt::status) {
                        self.print(false, "a gpt job is still running (gpt status / gpt stop)");
                        return;
                    }
                    match crate::gpt::start(p) {
                        Ok(j) => {
                            self.print(true, format!("Codex is on it: \"{p}\"\nIt works in {}\n(gpt status to check, gpt stop to cancel)", j.dir.display()));
                            self.gpt = Some(j);
                        }
                        Err(e) => self.print(false, e),
                    }
                }
            }
            return;
        }
        match line.trim() {
            "clear" => {
                self.lines.clear();
                self.image = None;
                return;
            }
            "help" => {
                let mut s = String::from("Commands (short form `cmd key=value …` or JSON):\n");
                for (name, desc) in crate::mcp::TOOLS.iter().filter(|(n, _)| *n != "cubify") {
                    s.push_str(&format!("  {name:<16} {desc}\n"));
                }
                s.push_str("  mcp install      Add Cubify to Codex / the Claude apps on this PC (restart them once)\n");
                s.push_str("  mcp install \"<file>\"  Use this Claude settings file (from Edit config) if it isn't found\n");
                s.push_str("  mcp remove       Take it out again\n");
                s.push_str("  mcp status       Which AI apps are connected\n");
                s.push_str("  gpt <job>        Have Codex paint the model: it snapshots, makes the picture and stamps it\n");
                s.push_str("  gpt status       How the Codex job is going;  gpt stop  cancels it\n");
                s.push_str("  clear            Clear this window\n");
                s.push_str("Up/Down = earlier commands. Ctrl+Shift+F12 (or the window's x) hides it.");
                self.print(true, s);
                return;
            }
            _ => {}
        }
        match parse(line) {
            Ok(v) if v.get("cmd").and_then(|c| c.as_str()) == Some("mcp") => {
                let action = v.get("action").and_then(|a| a.as_str()).unwrap_or("status").to_string();
                let path = v.get("path").and_then(|p| p.as_str()).map(|p| p.to_string());
                let r = crate::mcp::setup(&action, path.as_deref());
                self.print(r.get("ok").and_then(|o| o.as_bool()).unwrap_or(false), serde_json::to_string_pretty(&r).unwrap_or_default());
            }
            Ok(v) => self.pending = Some(v),
            Err(e) if e.is_empty() => {}
            Err(e) => self.print(false, e),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn short_form() {
        let v = parse("camera yaw=30 target=[1,2,3] name=\"a b\" fast=true").unwrap();
        assert_eq!(v["cmd"], "camera");
        assert_eq!(v["yaw"], 30);
        assert_eq!(v["target"], json!([1, 2, 3]));
        assert_eq!(v["name"], "a b");
        assert_eq!(v["fast"], true);
        let o = parse("open C:\\x\\STG_00.arc \"C:\\my files\\R00_00.arc\"").unwrap();
        assert_eq!(o["paths"][0], "C:\\x\\STG_00.arc");
        assert_eq!(o["paths"][1], "C:\\my files\\R00_00.arc");
        assert_eq!(parse("mcp install").unwrap()["action"], "install");
        assert_eq!(parse("highlight color={\"r\": 1}").unwrap()["color"]["r"], 1);
    }

    #[test]
    fn json_form() {
        assert_eq!(parse(r#"{"cmd": "frame"}"#).unwrap()["cmd"], "frame");
        assert!(parse(r#"{"x": 1}"#).is_err());
        assert!(parse("{nope").is_err());
    }
}
