use std::path::{Path, PathBuf};

use eframe::egui::{self, Color32, TextureHandle};

use crate::theme::{self, Theme};

pub struct Themes {
    pub list: Vec<Theme>,
    pub current: usize,
    pub problems: Vec<String>,
    applied: Option<Theme>,
    mascot: Option<(PathBuf, TextureHandle)>,
    pattern: Option<(PathBuf, TextureHandle)>,
    maker_open: bool,
    draft: Theme,
    maker_msg: String,
    logo: Option<TextureHandle>,
}

impl Default for Themes {
    fn default() -> Self {
        let (list, problems) = theme::all();
        let current = theme::saved_choice().and_then(|n| list.iter().position(|t| t.name == n)).unwrap_or(0);
        let draft = list[current].clone();
        Self { list, current, problems, applied: None, mascot: None, pattern: None, maker_open: false, draft, maker_msg: String::new(), logo: None }
    }
}

pub fn load_png(path: &Path) -> Result<egui::ColorImage, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    decode_png(&bytes)
}

pub fn decode_rgba(bytes: &[u8]) -> Result<(u32, u32, Vec<u8>), String> {
    let mut dec = png::Decoder::new(std::io::Cursor::new(bytes));
    dec.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut r = dec.read_info().map_err(|e| e.to_string())?;
    let mut buf = vec![0; r.output_buffer_size().ok_or("png too large")?];
    let info = r.next_frame(&mut buf).map_err(|e| e.to_string())?;
    let ch = match info.color_type {
        png::ColorType::Rgba => 4,
        png::ColorType::Rgb => 3,
        png::ColorType::GrayscaleAlpha => 2,
        png::ColorType::Grayscale => 1,
        _ => return Err("unsupported png colour type".into()),
    };
    let mut rgba = Vec::with_capacity((info.width * info.height * 4) as usize);
    for px in buf[..(info.width * info.height) as usize * ch].chunks(ch) {
        rgba.extend_from_slice(&match ch {
            4 => [px[0], px[1], px[2], px[3]],
            3 => [px[0], px[1], px[2], 255],
            2 => [px[0], px[0], px[0], px[1]],
            _ => [px[0], px[0], px[0], 255],
        });
    }
    Ok((info.width, info.height, rgba))
}

pub fn decode_png(bytes: &[u8]) -> Result<egui::ColorImage, String> {
    let (w, h, rgba) = decode_rgba(bytes)?;
    Ok(egui::ColorImage::from_rgba_unmultiplied([w as usize, h as usize], &rgba))
}

pub const LOGO_512: &[u8] = include_bytes!("../assets/icon/cubify_512.png");
pub const LOGO_256: &[u8] = include_bytes!("../assets/icon/cubify_256.png");

pub fn window_icon() -> Option<egui::IconData> {
    let (width, height, rgba) = decode_rgba(LOGO_256).ok()?;
    Some(egui::IconData { rgba, width, height })
}

fn texture(ctx: &egui::Context, slot: &mut Option<(PathBuf, TextureHandle)>, want: &Option<PathBuf>, name: &str, opts: egui::TextureOptions) {
    match want {
        None => *slot = None,
        Some(p) if slot.as_ref().is_some_and(|(q, _)| q == p) => {}
        Some(p) => {
            *slot = load_png(p).ok().map(|img| (p.clone(), ctx.load_texture(name, img, opts)));
        }
    }
}

impl Themes {
    pub fn theme(&self) -> &Theme {
        if self.maker_open {
            &self.draft
        } else {
            &self.list[self.current.min(self.list.len() - 1)]
        }
    }

    pub fn apply(&mut self, ctx: &egui::Context) {
        let t = self.theme().clone();
        if self.applied.as_ref() != Some(&t) {
            t.apply(ctx);
            texture(ctx, &mut self.mascot, &t.mascot, "theme mascot", egui::TextureOptions::NEAREST);
            texture(ctx, &mut self.pattern, &t.pattern, "theme pattern", egui::TextureOptions::NEAREST_REPEAT);
            self.applied = Some(t);
        }
    }

    pub fn picker(&mut self, ui: &mut egui::Ui) {
        let name = self.list[self.current].name.clone();
        egui::ComboBox::from_id_salt("theme")
            .selected_text(format!("Theme: {name}"))
            .show_ui(ui, |ui| {
                let mut pick = None;
                for (i, t) in self.list.iter().enumerate() {
                    let label = if t.file.is_some() { format!("{}  (by {})", t.name, if t.author.is_empty() { "you" } else { &t.author }) } else { t.name.clone() };
                    if ui.selectable_label(i == self.current, label).clicked() {
                        pick = Some(i);
                    }
                }
                if !crate::WEB {
                ui.separator();
                if ui.selectable_label(false, "Make a theme…").on_hover_text("Open the theme maker: pick every colour, the font and the bevels, then save it").clicked() {
                    self.draft = self.list[self.current].clone();
                    self.draft.name = format!("{} (mine)", self.draft.name);
                    self.draft.author = String::new();
                    self.draft.file = None;
                    self.maker_open = true;
                }
                if ui.selectable_label(false, "Reload themes").on_hover_text("Read the themes folder again (after adding or editing a theme file)").clicked() {
                    self.reload();
                }
                if ui.selectable_label(false, "Show themes folder").on_hover_text(format!("Theme files live here: {}", theme::folder().display())).clicked() {
                    let dir = theme::folder();
                    let _ = std::fs::create_dir_all(&dir);
                    open_folder(&dir);
                }
                }
                if let Some(i) = pick {
                    self.current = i;
                    theme::save_choice(&self.list[i].name);
                }
            })
            .response
            .on_hover_text("Change how Cubify looks. Cute and cool themes are built in; you can make your own");
    }

    fn reload(&mut self) {
        let name = self.list[self.current].name.clone();
        let (list, problems) = theme::all();
        self.current = list.iter().position(|t| t.name == name).unwrap_or(0);
        self.list = list;
        self.problems = problems;
    }

    pub fn maker(&mut self, ctx: &egui::Context) {
        if !self.maker_open {
            return;
        }
        let mut open = true;
        egui::Window::new("Theme maker").open(&mut open).default_width(420.0).resizable(true).show(ctx, |ui| {
            ui.label("Change anything below; the whole window shows it live. Save puts it in your Theme list.");
            ui.add_space(4.0);
            egui::Grid::new("theme_top").num_columns(2).show(ui, |ui| {
                ui.label("Name").on_hover_text("What the theme is called in the Theme list");
                ui.text_edit_singleline(&mut self.draft.name);
                ui.end_row();
                ui.label("Made by").on_hover_text("Your name (shown next to the theme)");
                ui.text_edit_singleline(&mut self.draft.author);
                ui.end_row();
                ui.label("Font").on_hover_text("The lettering everywhere in Cubify");
                ui.horizontal(|ui| {
                    for (key, label, help) in [
                        ("dotgothic", "Dot Gothic", "A crisp 90s Japanese pixel font"),
                        ("pressstart", "Press Start", "Chunky arcade pixel letters"),
                        ("plain", "Plain", "A smooth modern font"),
                    ] {
                        if ui.selectable_label(self.draft.font == key, label).on_hover_text(help).clicked() {
                            self.draft.font = key.into();
                        }
                    }
                    if ui.button("Font file…").on_hover_text("Use any .ttf or .otf font file").clicked() {
                        if let Some(p) = rfd::FileDialog::new().add_filter("Fonts", &["ttf", "otf"]).pick_file() {
                            self.draft.font = p.display().to_string();
                        }
                    }
                });
                ui.end_row();
                ui.label("Text size").on_hover_text("How big the lettering is (16 keeps pixel fonts sharp)");
                ui.add(egui::Slider::new(&mut self.draft.font_size, 10.0..=28.0).step_by(1.0));
                ui.end_row();
                ui.label("Bevels").on_hover_text("The raised 3D edges on buttons and panels");
                ui.horizontal(|ui| {
                    for (v, label, help) in [(0u8, "Flat", "No 3D edges"), (1, "Thin", "A one-pixel edge"), (2, "Chunky", "Thick 90s edges")] {
                        if ui.selectable_label(self.draft.bevel == v, label).on_hover_text(help).clicked() {
                            self.draft.bevel = v;
                        }
                    }
                });
                ui.end_row();
                ui.label("Round corners").on_hover_text("0 = square corners");
                ui.add(egui::Slider::new(&mut self.draft.corner, 0..=12));
                ui.end_row();
                ui.label("Mascot").on_hover_text("A small picture shown in the status bar at the bottom (PNG)");
                ui.horizontal(|ui| {
                    if ui.button("Choose PNG…").on_hover_text("Pick a picture for the status bar").clicked() {
                        if let Some(p) = rfd::FileDialog::new().add_filter("PNG", &["png"]).pick_file() {
                            self.draft.mascot = Some(p);
                        }
                    }
                    if self.draft.mascot.is_some() && ui.button("Remove").on_hover_text("No mascot").clicked() {
                        self.draft.mascot = None;
                    }
                });
                ui.end_row();
                ui.label("Pattern").on_hover_text("A small picture tiled softly behind the side panels (PNG)");
                ui.horizontal(|ui| {
                    if ui.button("Choose PNG…").on_hover_text("Pick a picture to tile behind the panels").clicked() {
                        if let Some(p) = rfd::FileDialog::new().add_filter("PNG", &["png"]).pick_file() {
                            self.draft.pattern = Some(p);
                        }
                    }
                    if self.draft.pattern.is_some() && ui.button("Remove").on_hover_text("No pattern").clicked() {
                        self.draft.pattern = None;
                    }
                });
                ui.end_row();
            });
            ui.add_space(6.0);
            let t = self.draft.clone();
            theme::title_bar(ui, &t, "Colours");
            egui::ScrollArea::vertical().max_height(320.0).show(ui, |ui| {
                egui::Grid::new("theme_colours").num_columns(3).striped(false).show(ui, |ui| {
                    for (slot, help) in theme::SLOT_HELP {
                        let c = self.draft.slot_mut(slot);
                        egui::color_picker::color_edit_button_srgba(ui, c, egui::color_picker::Alpha::Opaque).on_hover_text(help);
                        ui.label(help);
                        ui.monospace(theme::hex(*c));
                        ui.end_row();
                    }
                });
            });
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if theme::button(ui, &t, "Save theme", "Save it into your themes folder and add it to the Theme list", false, true).clicked() {
                    match theme::save_theme(&self.draft) {
                        Ok(file) => {
                            let name = self.draft.name.clone();
                            self.reload();
                            if let Some(i) = self.list.iter().position(|x| x.name == name) {
                                self.current = i;
                                theme::save_choice(&name);
                            }
                            self.maker_msg = format!("Saved: {}", file.display());
                        }
                        Err(e) => self.maker_msg = format!("Could not save: {e}"),
                    }
                }
                if theme::button(ui, &t, "Start from current", "Throw away these changes and copy the theme in use", false, true).clicked() {
                    self.draft = self.list[self.current].clone();
                }
            });
            if !self.maker_msg.is_empty() {
                ui.label(&self.maker_msg);
            }
        });
        if !open {
            self.maker_open = false;
            self.maker_msg.clear();
        }
    }

    pub fn status_bar(&self, ctx: &egui::Context, status: &str) {
        let t = self.theme().clone();
        egui::TopBottomPanel::bottom("status").frame(egui::Frame::default().fill(t.status).inner_margin(egui::Margin::symmetric(6, 3))).show(ctx, |ui| {
            ui.horizontal(|ui| {
                let h = ui.text_style_height(&egui::TextStyle::Body) + 4.0;
                let (rect, _) = ui.allocate_exact_size(egui::vec2((ui.available_width() - if ctx.screen_rect().width() > 640.0 { 190.0 } else { 0.0 }).max(100.0), h), egui::Sense::hover());
                ui.painter().rect_filled(rect, 0.0, t.status);
                theme::bevel(ui.painter(), rect, &t, false);
                let msg = if status.is_empty() { "Ready." } else { status };
                ui.painter_at(rect).text(rect.left_center() + egui::vec2(6.0, 0.0), egui::Align2::LEFT_CENTER, msg, egui::TextStyle::Body.resolve(ui.style()), t.text);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if let Some((_, tex)) = &self.mascot {
                        let s = tex.size_vec2();
                        let k = (h + 6.0) / s.y.max(1.0);
                        ui.image((tex.id(), s * k));
                    }
                    if ui.ctx().screen_rect().width() > 640.0 {
                    ui.colored_label(t.text_dim, format!("CUBIFY  Ver {}", env!("CARGO_PKG_VERSION")));
                    }
                });
            });
        });
    }

    pub fn logo(&mut self, ctx: &egui::Context) -> Option<TextureHandle> {
        if self.logo.is_none() {
            self.logo = decode_png(LOGO_512).ok().map(|img| ctx.load_texture("cubify logo", img, egui::TextureOptions::LINEAR));
        }
        self.logo.clone()
    }

    pub fn welcome(&mut self, ctx: &egui::Context, ui: &egui::Ui, rect: egui::Rect) {
        let t = self.theme().clone();
        let p = ui.painter();
        p.rect_filled(rect, 0.0, t.view);
        let font = egui::TextStyle::Body.resolve(ui.style());
        let size = (rect.height() * 0.45).min(rect.width() * 0.5).clamp(96.0, 360.0);
        let top = rect.center() - egui::vec2(size / 2.0, size * 0.62);
        if let Some(tex) = self.logo(ctx) {
            p.image(tex.id(), egui::Rect::from_min_size(top, egui::vec2(size, size)), egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)), Color32::WHITE);
        }
        let y = top.y + size + 18.0;
        p.text(egui::pos2(rect.center().x, y), egui::Align2::CENTER_TOP, format!("Ver {}", env!("CARGO_PKG_VERSION")), font.clone(), lerp_text(t.view));
        p.text(egui::pos2(rect.center().x, y + font.size * 1.8), egui::Align2::CENTER_TOP, if crate::WEB { "Pick an example model, or drop in your own (.arc .bmd .glb .obj …)" } else { "Drag in an .arc, .bmd, .bdl or a stage folder, or use Open…" }, font, Color32::WHITE);
    }

    pub fn paint_pattern(&self, ui: &egui::Ui) {
        let Some((_, tex)) = &self.pattern else { return };
        let rect = ui.max_rect();
        let s = tex.size_vec2().max(egui::vec2(4.0, 4.0));
        let uv = egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(rect.width() / s.x, rect.height() / s.y));
        let mut m = egui::Mesh::with_texture(tex.id());
        m.add_rect_with_uv(rect, uv, Color32::from_white_alpha(40));
        ui.painter().add(egui::Shape::mesh(m));
    }
}

fn lerp_text(bg: Color32) -> Color32 {
    crate::theme::lerp(bg, Color32::WHITE, 0.6)
}

fn open_folder(dir: &Path) {
    let cmd = if cfg!(target_os = "windows") {
        "explorer"
    } else if cfg!(target_os = "macos") {
        "open"
    } else {
        "xdg-open"
    };
    let _ = std::process::Command::new(cmd).arg(dir).spawn();
}
