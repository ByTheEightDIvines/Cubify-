use std::path::{Path, PathBuf};
use std::sync::Arc;

use eframe::egui::{self, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Rect, Shadow, Stroke, TextStyle};

const DOTGOTHIC: &[u8] = include_bytes!("../assets/fonts/DotGothic16-Regular.ttf");
const PRESSSTART: &[u8] = include_bytes!("../assets/fonts/PressStart2P-Regular.ttf");

#[derive(Clone, Debug, PartialEq)]
pub struct Theme {
    pub name: String,
    pub author: String,
    pub font: String,
    pub font_size: f32,
    pub bevel: u8,
    pub corner: u8,
    pub face: Color32,
    pub light: Color32,
    pub shadow: Color32,
    pub dark: Color32,
    pub text: Color32,
    pub text_dim: Color32,
    pub title_a: Color32,
    pub title_b: Color32,
    pub title_text: Color32,
    pub field: Color32,
    pub field_text: Color32,
    pub accent: Color32,
    pub accent_text: Color32,
    pub view: Color32,
    pub tip: Color32,
    pub tip_text: Color32,
    pub status: Color32,
    pub pattern: Option<PathBuf>,
    pub mascot: Option<PathBuf>,
    pub file: Option<PathBuf>,
}

pub fn hex(c: Color32) -> String {
    format!("#{:02x}{:02x}{:02x}", c.r(), c.g(), c.b())
}

pub fn parse_hex(s: &str) -> Option<Color32> {
    let s = s.trim().trim_start_matches('#');
    if s.len() != 6 || !s.is_ascii() {
        return None;
    }
    let v = u32::from_str_radix(s, 16).ok()?;
    Some(Color32::from_rgb((v >> 16) as u8, (v >> 8) as u8, v as u8))
}

const SLOTS: [&str; 17] = [
    "face", "light", "shadow", "dark", "text", "text_dim", "title_a", "title_b", "title_text", "field", "field_text", "accent", "accent_text", "view", "tip",
    "tip_text", "status",
];

pub const SLOT_HELP: [(&str, &str); 17] = [
    ("face", "Panels and buttons"),
    ("light", "The bright edge of raised bevels"),
    ("shadow", "The dark edge of raised bevels"),
    ("dark", "Outlines and the darkest bevel edge"),
    ("text", "Text"),
    ("text_dim", "Greyed-out text"),
    ("title_a", "Title bars, left end"),
    ("title_b", "Title bars, right end"),
    ("title_text", "Title bar text"),
    ("field", "Text boxes and lists"),
    ("field_text", "Text inside boxes"),
    ("accent", "Selected and active things"),
    ("accent_text", "Text on selected things"),
    ("view", "The 3D view's empty background"),
    ("tip", "Hover help boxes"),
    ("tip_text", "Hover help text"),
    ("status", "The status bar"),
];

impl Theme {
    pub fn get(&self, slot: &str) -> Color32 {
        match slot {
            "face" => self.face,
            "light" => self.light,
            "shadow" => self.shadow,
            "dark" => self.dark,
            "text" => self.text,
            "text_dim" => self.text_dim,
            "title_a" => self.title_a,
            "title_b" => self.title_b,
            "title_text" => self.title_text,
            "field" => self.field,
            "field_text" => self.field_text,
            "accent" => self.accent,
            "accent_text" => self.accent_text,
            "view" => self.view,
            "tip" => self.tip,
            "tip_text" => self.tip_text,
            _ => self.status,
        }
    }

    pub fn slot_mut(&mut self, slot: &str) -> &mut Color32 {
        match slot {
            "face" => &mut self.face,
            "light" => &mut self.light,
            "shadow" => &mut self.shadow,
            "dark" => &mut self.dark,
            "text" => &mut self.text,
            "text_dim" => &mut self.text_dim,
            "title_a" => &mut self.title_a,
            "title_b" => &mut self.title_b,
            "title_text" => &mut self.title_text,
            "field" => &mut self.field,
            "field_text" => &mut self.field_text,
            "accent" => &mut self.accent,
            "accent_text" => &mut self.accent_text,
            "view" => &mut self.view,
            "tip" => &mut self.tip,
            "tip_text" => &mut self.tip_text,
            _ => &mut self.status,
        }
    }

    pub fn from_json(text: &str, base: &Theme, file: Option<&Path>) -> Result<Theme, String> {
        let v: serde_json::Value = serde_json::from_str(text).map_err(|e| format!("not a theme file: {e}"))?;
        let o = v.as_object().ok_or("a theme file is one { ... } object")?;
        let mut t = base.clone();
        t.file = file.map(|p| p.to_path_buf());
        t.pattern = None;
        t.mascot = None;
        let s = |k: &str| o.get(k).and_then(|x| x.as_str()).map(|x| x.to_string());
        if let Some(x) = s("name") {
            t.name = x;
        } else if let Some(f) = file {
            t.name = f.file_stem().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        }
        if let Some(x) = s("author") {
            t.author = x;
        }
        if let Some(x) = s("font") {
            t.font = x;
        }
        if let Some(x) = o.get("font_size").and_then(|x| x.as_f64()) {
            t.font_size = (x as f32).clamp(8.0, 40.0);
        }
        if let Some(x) = o.get("bevel").and_then(|x| x.as_u64()) {
            t.bevel = x.min(2) as u8;
        }
        if let Some(x) = o.get("corner").and_then(|x| x.as_u64()) {
            t.corner = x.min(16) as u8;
        }
        for k in SLOTS {
            if let Some(c) = s(k).and_then(|x| parse_hex(&x)) {
                *t.slot_mut(k) = c;
            }
        }
        let dir = file.and_then(|f| f.parent()).map(|d| d.to_path_buf()).unwrap_or_default();
        t.pattern = s("pattern").map(|p| dir.join(p));
        t.mascot = s("mascot").map(|p| dir.join(p));
        Ok(t)
    }

    pub fn to_json(&self) -> String {
        let mut o = serde_json::Map::new();
        o.insert("name".into(), self.name.clone().into());
        o.insert("author".into(), self.author.clone().into());
        o.insert("font".into(), self.font.clone().into());
        o.insert("font_size".into(), (self.font_size as f64).into());
        o.insert("bevel".into(), (self.bevel as u64).into());
        o.insert("corner".into(), (self.corner as u64).into());
        for k in SLOTS {
            o.insert(k.into(), hex(self.get(k)).into());
        }
        let rel = |p: &Option<PathBuf>| p.as_ref().and_then(|p| p.file_name()).map(|n| n.to_string_lossy().into_owned());
        if let Some(p) = rel(&self.pattern) {
            o.insert("pattern".into(), p.into());
        }
        if let Some(p) = rel(&self.mascot) {
            o.insert("mascot".into(), p.into());
        }
        serde_json::to_string_pretty(&serde_json::Value::Object(o)).unwrap_or_default()
    }

    fn dark_mode(&self) -> bool {
        let l = 0.299 * self.face.r() as f32 + 0.587 * self.face.g() as f32 + 0.114 * self.face.b() as f32;
        l < 110.0
    }

    pub fn apply(&self, ctx: &egui::Context) {
        let mut fonts = FontDefinitions::default();
        let font_bytes: Option<Vec<u8>> = match self.font.as_str() {
            "dotgothic" | "" => Some(DOTGOTHIC.to_vec()),
            "pressstart" => Some(PRESSSTART.to_vec()),
            "plain" => None,
            path => std::fs::read(path).ok(),
        };
        if let Some(bytes) = font_bytes {
            fonts.font_data.insert("theme".into(), Arc::new(FontData::from_owned(bytes)));
            for fam in [FontFamily::Proportional, FontFamily::Monospace] {
                if let Some(list) = fonts.families.get_mut(&fam) {
                    list.insert(0, "theme".into());
                }
            }
        }
        ctx.set_fonts(fonts);

        let mut style = (*ctx.style()).clone();
        let size = self.font_size;
        style.text_styles = [
            (TextStyle::Small, FontId::proportional((size * 0.75).round())),
            (TextStyle::Body, FontId::proportional(size)),
            (TextStyle::Button, FontId::proportional(size)),
            (TextStyle::Heading, FontId::proportional(size)),
            (TextStyle::Monospace, FontId::monospace(size)),
        ]
        .into();
        style.interaction.tooltip_delay = 0.25;
        style.spacing.button_padding = egui::vec2(8.0, 3.0);
        style.spacing.item_spacing = egui::vec2(6.0, 4.0);

        let mut v = if self.dark_mode() { egui::Visuals::dark() } else { egui::Visuals::light() };
        let r = CornerRadius::same(self.corner);
        v.override_text_color = Some(self.text);
        v.panel_fill = self.face;
        v.window_fill = self.face;
        v.faint_bg_color = self.face;
        v.extreme_bg_color = self.field;
        v.code_bg_color = self.field;
        v.window_stroke = Stroke::new(1.0_f32, self.dark);
        v.window_shadow = Shadow::NONE;
        v.popup_shadow = Shadow::NONE;
        v.window_corner_radius = r;
        v.menu_corner_radius = r;
        v.selection.bg_fill = self.accent;
        v.selection.stroke = Stroke::new(1.0_f32, self.accent_text);
        v.hyperlink_color = self.accent;
        let hover = lerp(self.face, self.light, 0.35);
        let press = lerp(self.face, self.shadow, 0.45);
        v.widgets.noninteractive.bg_fill = self.face;
        v.widgets.noninteractive.weak_bg_fill = self.face;
        v.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, self.shadow);
        v.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, self.text);
        v.widgets.inactive.bg_fill = self.field;
        v.widgets.inactive.weak_bg_fill = self.face;
        v.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, self.dark);
        v.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, self.text);
        v.widgets.hovered.bg_fill = hover;
        v.widgets.hovered.weak_bg_fill = hover;
        v.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, self.accent);
        v.widgets.hovered.fg_stroke = Stroke::new(1.5_f32, self.text);
        v.widgets.active.bg_fill = press;
        v.widgets.active.weak_bg_fill = press;
        v.widgets.active.bg_stroke = Stroke::new(1.0_f32, self.dark);
        v.widgets.active.fg_stroke = Stroke::new(1.5_f32, self.text);
        v.widgets.open = v.widgets.active;
        for w in [&mut v.widgets.noninteractive, &mut v.widgets.inactive, &mut v.widgets.hovered, &mut v.widgets.active, &mut v.widgets.open] {
            w.corner_radius = r;
            w.expansion = 0.0;
        }
        style.visuals = v;
        ctx.set_style(style);
    }
}

pub fn lerp(a: Color32, b: Color32, t: f32) -> Color32 {
    let m = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round().clamp(0.0, 255.0) as u8;
    Color32::from_rgb(m(a.r(), b.r()), m(a.g(), b.g()), m(a.b(), b.b()))
}

fn theme(name: &str, author: &str, font: &str, bevel: u8, corner: u8, c: [&str; 17]) -> Theme {
    let p = |i: usize| parse_hex(c[i]).unwrap_or(Color32::MAGENTA);
    Theme {
        name: name.into(),
        author: author.into(),
        font: font.into(),
        font_size: 16.0,
        bevel,
        corner,
        face: p(0),
        light: p(1),
        shadow: p(2),
        dark: p(3),
        text: p(4),
        text_dim: p(5),
        title_a: p(6),
        title_b: p(7),
        title_text: p(8),
        field: p(9),
        field_text: p(10),
        accent: p(11),
        accent_text: p(12),
        view: p(13),
        tip: p(14),
        tip_text: p(15),
        status: p(16),
        pattern: None,
        mascot: None,
        file: None,
    }
}

pub fn built_in() -> Vec<Theme> {
    vec![
        theme("Workstation 98", "Cubify", "dotgothic", 2, 0, [
            "#d4d0c8", "#ffffff", "#808080", "#404040", "#000000", "#808080", "#000080", "#1084d0", "#ffffff", "#ffffff", "#000000", "#000080", "#ffffff",
            "#52606b", "#ffffe1", "#000000", "#d4d0c8",
        ]),
        theme("Sakura", "Cubify", "dotgothic", 2, 4, [
            "#fbe3ea", "#ffffff", "#e3a6b8", "#9c5a70", "#5a2a3a", "#b88898", "#e86a92", "#ffb3c9", "#ffffff", "#fffafc", "#5a2a3a", "#e86a92", "#ffffff",
            "#7a5a68", "#fff0f5", "#5a2a3a", "#f7d3de",
        ]),
        theme("Melon Soda", "Cubify", "dotgothic", 2, 4, [
            "#dff5e3", "#ffffff", "#9ccfa6", "#4f8a5b", "#1f4a2a", "#7aa486", "#2fae5f", "#a6e8b8", "#ffffff", "#f8fff9", "#1f4a2a", "#2fae5f", "#ffffff",
            "#5d7a66", "#fbfff0", "#1f4a2a", "#cdeed4",
        ]),
        theme("Lavender Pudding", "Cubify", "dotgothic", 2, 4, [
            "#ebe4f7", "#ffffff", "#b6a6d8", "#6b5a96", "#33285a", "#9a8fba", "#8a6ad6", "#f2c46b", "#ffffff", "#fdfbff", "#33285a", "#8a6ad6", "#ffffff",
            "#625a78", "#fff9e8", "#33285a", "#dfd5f2",
        ]),
        theme("Midnight Chrome", "Cubify", "dotgothic", 1, 2, [
            "#1c2230", "#4a5878", "#0c0f16", "#000000", "#dce6ff", "#7080a0", "#0a1a40", "#2a7ad8", "#ffffff", "#0e121a", "#cfe0ff", "#2a9df4", "#ffffff",
            "#202838", "#0e1830", "#cfe0ff", "#141a26",
        ]),
        theme("Aqua Gel", "Cubify", "dotgothic", 1, 6, [
            "#e8eef5", "#ffffff", "#9fb3c8", "#4a6a8a", "#102a44", "#7a8ea4", "#1f6fd8", "#7fc8ff", "#ffffff", "#ffffff", "#102a44", "#3b8fe8", "#ffffff",
            "#5a6e82", "#eef7ff", "#102a44", "#d6e1ec",
        ]),
        theme("Neon Arcade", "Cubify", "pressstart", 1, 0, [
            "#120a1e", "#5a2a8a", "#05030a", "#000000", "#f0e8ff", "#8a70b0", "#ff2a9a", "#2ad8ff", "#ffffff", "#07040e", "#7cf9ff", "#ff2a9a", "#ffffff",
            "#1a1028", "#200a30", "#7cf9ff", "#0c0614",
        ]),
    ]
}

pub fn folder() -> PathBuf {
    let env = |k: &str| std::env::var_os(k).filter(|v| !v.is_empty()).map(PathBuf::from);
    let home = env("USERPROFILE").or_else(|| env("HOME")).unwrap_or_default();
    let base = if cfg!(target_os = "windows") {
        env("APPDATA").unwrap_or_else(|| home.join("AppData").join("Roaming")).join("Cubify")
    } else if cfg!(target_os = "macos") {
        home.join("Library").join("Application Support").join("Cubify")
    } else {
        env("XDG_DATA_HOME").unwrap_or_else(|| home.join(".local").join("share")).join("cubify")
    };
    base.join("themes")
}

fn settings_file() -> PathBuf {
    folder().parent().map(|p| p.join("settings.json")).unwrap_or_else(|| PathBuf::from("settings.json"))
}

pub fn all() -> (Vec<Theme>, Vec<String>) {
    let mut list = built_in();
    let mut problems = Vec::new();
    let base = list[0].clone();
    if let Ok(rd) = std::fs::read_dir(folder()) {
        let mut files: Vec<PathBuf> = rd.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x.eq_ignore_ascii_case("json"))).collect();
        files.sort();
        for f in files {
            match std::fs::read_to_string(&f).map_err(|e| e.to_string()).and_then(|t| Theme::from_json(&t, &base, Some(&f))) {
                Ok(t) => list.push(t),
                Err(e) => problems.push(format!("theme {}: {e}", f.display())),
            }
        }
    }
    (list, problems)
}

pub fn saved_choice() -> Option<String> {
    #[cfg(target_arch = "wasm32")]
    return crate::web::recall("theme");
    #[cfg(not(target_arch = "wasm32"))]
    {
    let t = std::fs::read_to_string(settings_file()).ok()?;
    let v: serde_json::Value = serde_json::from_str(&t).ok()?;
    v.get("theme").and_then(|x| x.as_str()).map(|s| s.to_string())
    }
}

pub fn save_choice(name: &str) {
    #[cfg(target_arch = "wasm32")]
    crate::web::remember("theme", name);
    let path = settings_file();
    let mut v: serde_json::Value = std::fs::read_to_string(&path).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_else(|| serde_json::json!({}));
    if let Some(o) = v.as_object_mut() {
        o.insert("theme".into(), name.into());
    }
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let _ = std::fs::write(path, serde_json::to_string_pretty(&v).unwrap_or_default());
}

pub fn save_theme(t: &Theme) -> Result<PathBuf, String> {
    let dir = folder();
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let stem: String = t.name.chars().map(|c| if c.is_alphanumeric() || c == ' ' || c == '-' || c == '_' { c } else { '_' }).collect();
    let stem = if stem.trim().is_empty() { "My theme".to_string() } else { stem.trim().to_string() };
    for p in [&t.pattern, &t.mascot].into_iter().flatten() {
        if let Some(n) = p.file_name() {
            let to = dir.join(n);
            if p != &to {
                std::fs::copy(p, &to).map_err(|e| format!("could not copy {}: {e}", p.display()))?;
            }
        }
    }
    let file = dir.join(format!("{stem}.json"));
    std::fs::write(&file, t.to_json()).map_err(|e| e.to_string())?;
    Ok(file)
}

pub fn bevel(p: &egui::Painter, rect: Rect, t: &Theme, raised: bool) {
    if t.bevel == 0 {
        p.rect_stroke(rect, CornerRadius::same(t.corner), Stroke::new(1.0_f32, t.shadow), egui::StrokeKind::Inside);
        return;
    }
    let (tl_out, br_out, tl_in, br_in) = if raised { (t.light, t.dark, lerp(t.face, t.light, 0.5), t.shadow) } else { (t.shadow, t.light, t.dark, lerp(t.face, t.light, 0.5)) };
    let r = rect.shrink(0.5);
    let line = |a: egui::Pos2, b: egui::Pos2, c: Color32| p.line_segment([a, b], Stroke::new(1.0_f32, c));
    line(r.left_bottom(), r.left_top(), tl_out);
    line(r.left_top(), r.right_top(), tl_out);
    line(r.right_top(), r.right_bottom(), br_out);
    line(r.right_bottom(), r.left_bottom(), br_out);
    if t.bevel >= 2 {
        let r = r.shrink(1.0);
        line(r.left_bottom(), r.left_top(), tl_in);
        line(r.left_top(), r.right_top(), tl_in);
        line(r.right_top(), r.right_bottom(), br_in);
        line(r.right_bottom(), r.left_bottom(), br_in);
    }
}

pub fn gradient(p: &egui::Painter, rect: Rect, a: Color32, b: Color32) {
    let mut m = egui::Mesh::default();
    m.colored_vertex(rect.left_top(), a);
    m.colored_vertex(rect.right_top(), b);
    m.colored_vertex(rect.right_bottom(), b);
    m.colored_vertex(rect.left_bottom(), a);
    m.add_triangle(0, 1, 2);
    m.add_triangle(0, 2, 3);
    p.add(egui::Shape::mesh(m));
}

pub fn button(ui: &mut egui::Ui, t: &Theme, text: &str, help: &str, on: bool, enabled: bool) -> egui::Response {
    button_icon(ui, t, None, text, help, on, enabled)
}

pub fn button_icon(ui: &mut egui::Ui, t: &Theme, icon: Option<crate::icons::Icon>, text: &str, help: &str, on: bool, enabled: bool) -> egui::Response {
    let font = TextStyle::Button.resolve(ui.style());
    let col = if enabled { t.text } else { t.text_dim };
    let galley = ui.painter().layout_no_wrap(text.to_string(), font, col);
    let isz = if icon.is_some() { crate::icons::size(ui) } else { 0.0 };
    let gap = if icon.is_some() && !text.is_empty() { 5.0 } else { 0.0 };
    let content = egui::vec2(isz + gap + galley.size().x, galley.size().y.max(isz));
    let size = content + egui::vec2(16.0, 8.0);
    let sense = if enabled { egui::Sense::click() } else { egui::Sense::hover() };
    let (rect, resp) = ui.allocate_exact_size(size, sense);
    if ui.is_rect_visible(rect) {
        let p = ui.painter();
        let pressed = on || resp.is_pointer_button_down_on();
        let fill = if on {
            lerp(t.face, t.accent, 0.18)
        } else if resp.hovered() && enabled {
            lerp(t.face, t.light, 0.35)
        } else {
            t.face
        };
        p.rect_filled(rect, CornerRadius::same(t.corner), fill);
        bevel(p, rect, t, !pressed);
        let off = if pressed { egui::vec2(1.0, 1.0) } else { egui::Vec2::ZERO };
        let left = rect.center().x - content.x / 2.0 + off.x;
        if let Some(ic) = icon {
            crate::icons::paint(ui, egui::pos2(left, rect.center().y - isz / 2.0 + off.y), isz, ic, enabled);
        }
        let gpos = egui::pos2(left + isz + gap, rect.center().y - galley.size().y / 2.0 + off.y);
        ui.painter().galley(gpos, galley, col);
    }
    if help.is_empty() {
        resp
    } else {
        resp.on_hover_text(help)
    }
}

pub fn push_tri(mesh: &mut egui::Mesh, p: [egui::Pos2; 3], c: Color32) {
    let i = mesh.vertices.len() as u32;
    for q in p {
        mesh.colored_vertex(q, c);
    }
    mesh.add_triangle(i, i + 1, i + 2);
}

pub fn title_bar(ui: &mut egui::Ui, t: &Theme, text: &str) {
    let h = ui.text_style_height(&TextStyle::Body) + 6.0;
    let (rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), h), egui::Sense::hover());
    gradient(ui.painter(), rect, t.title_a, t.title_b);
    ui.painter().text(rect.left_center() + egui::vec2(6.0, 0.0), egui::Align2::LEFT_CENTER, text, TextStyle::Body.resolve(ui.style()), t.title_text);
}

pub fn section(ui: &mut egui::Ui, t: &Theme, title: &str, help: &str, default_open: bool, body: impl FnOnce(&mut egui::Ui)) {
    let id = ui.make_persistent_id(("cubify_section", title));
    let mut state = egui::collapsing_header::CollapsingState::load_with_default_open(ui.ctx(), id, default_open);
    let h = ui.text_style_height(&TextStyle::Body) + 6.0;
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(ui.available_width(), h), egui::Sense::click());
    let open = state.is_open();
    let (a, b) = if resp.hovered() { (lerp(t.title_a, t.light, 0.15), lerp(t.title_b, t.light, 0.15)) } else { (t.title_a, t.title_b) };
    gradient(ui.painter(), rect, a, b);
    let mark = if open { "▼" } else { "▶" };
    let font = TextStyle::Body.resolve(ui.style());
    ui.painter().text(rect.left_center() + egui::vec2(6.0, 0.0), egui::Align2::LEFT_CENTER, format!("{mark} {title}"), font, t.title_text);
    let resp = if help.is_empty() { resp } else { resp.on_hover_text(help) };
    if resp.clicked() {
        state.toggle(ui);
    }
    state.store(ui.ctx());
    if state.is_open() {
        ui.add_space(2.0);
        body(ui);
        ui.add_space(4.0);
    }
}

pub fn panel_frame(t: &Theme) -> egui::Frame {
    egui::Frame::default().fill(t.face).inner_margin(egui::Margin::same(6))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hex_round_trip() {
        let c = Color32::from_rgb(0x12, 0xab, 0xef);
        assert_eq!(parse_hex(&hex(c)), Some(c));
        assert_eq!(parse_hex("nope"), None);
    }

    #[test]
    fn json_round_trip_and_defaults() {
        let base = built_in().remove(0);
        let mut t = built_in().remove(1);
        t.file = None;
        let back = Theme::from_json(&t.to_json(), &base, None).unwrap();
        assert_eq!(back.face, t.face);
        assert_eq!(back.name, t.name);
        assert_eq!(back.bevel, t.bevel);
        let only = Theme::from_json(r##"{"name": "x", "accent": "#ff0000"}"##, &base, None).unwrap();
        assert_eq!(only.face, base.face);
        assert_eq!(only.accent, Color32::from_rgb(255, 0, 0));
        assert!(Theme::from_json("[1,2]", &base, None).is_err());
    }

    #[test]
    fn every_built_in_parses() {
        for t in built_in() {
            assert_ne!(t.face, Color32::MAGENTA, "{} has a bad colour", t.name);
            assert!(SLOTS.iter().all(|s| t.get(s) != Color32::MAGENTA), "{}", t.name);
        }
    }
}
