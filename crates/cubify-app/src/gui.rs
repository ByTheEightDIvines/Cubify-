use std::path::PathBuf;

use eframe::egui;

use crate::App;

pub const PICK_HL: [f32; 4] = [1.0, 0.85, 0.1, 0.45];

#[derive(Clone)]
pub struct Sel {
    pub mi: usize,
    pub pi: usize,
    pub model: String,
    pub pos: [f32; 3],
    pub tri: usize,
    pub dist: f32,
}

#[derive(Default)]
pub struct GuiState {
    pub sel: Option<Sel>,
    pub place_filter: String,
    pub confirm_delete: bool,
    pub shot: Option<PathBuf>,
    pub find_open: bool,
}

fn fmt_hour(h: f32) -> String {
    let hh = (h.floor() as i32).rem_euclid(24);
    let m = ((h - h.floor()) * 60.0).round() as i32;
    format!("{hh:02}:{m:02}")
}

fn valid(app: &App, s: &Sel) -> bool {
    app.view.as_ref().is_some_and(|v| v.models.get(s.mi).is_some_and(|m| m.name == s.model && s.pi < m.parts().len()))
}

pub fn clear_pick(app: &mut App) {
    if let Some(s) = app.gui.sel.take() {
        if let Some(v) = app.view.as_mut() {
            if let Some(m) = v.models.get_mut(s.mi) {
                if m.name == s.model {
                    if let Some(p) = m.parts_mut().get_mut(s.pi) {
                        if p.highlight == PICK_HL {
                            p.highlight = [0.0; 4];
                        }
                    }
                }
            }
        }
    }
}

fn ray_box(o: [f32; 3], d: [f32; 3], c: [f32; 3], r: f32) -> Option<f32> {
    let (mut t0, mut t1) = (0.0f32, f32::MAX);
    for k in 0..3 {
        let (lo, hi) = (c[k] - r, c[k] + r);
        if d[k].abs() < 1e-9 {
            if o[k] < lo || o[k] > hi {
                return None;
            }
            continue;
        }
        let (a, b) = ((lo - o[k]) / d[k], (hi - o[k]) / d[k]);
        t0 = t0.max(a.min(b));
        t1 = t1.min(a.max(b));
        if t0 > t1 {
            return None;
        }
    }
    Some(t0)
}

pub fn click(app: &mut App, x: f32, y: f32, w: f32, h: f32, double: bool) {
    let (o, d) = app.camera.ray(x, y, w, h);
    let hit = app.view.as_ref().and_then(|v| v.pick(o, d));
    let mut mark: Option<(usize, f32)> = None;
    if app.env.place_show {
        for (k, p) in app.env.place.iter().enumerate() {
            let dist = crate::place::dist(p.pos, o);
            let r = (dist * 0.008).max(22.0);
            if let Some(t) = ray_box(o, d, p.pos, r) {
                if mark.is_none_or(|m| t < m.1) {
                    mark = Some((k, t));
                }
            }
        }
    }
    if double {
        let at = match (mark, hit) {
            (Some((k, t)), h) if h.is_none_or(|h| t <= h.3) => Some(app.env.place[k].pos),
            (_, Some(h)) => Some([o[0] + d[0] * h.3, o[1] + d[1] * h.3, o[2] + d[2] * h.3]),
            _ => None,
        };
        if let Some(at) = at {
            let eye = app.camera.eye();
            app.camera.look(eye, at);
        }
        return;
    }
    if let Some((k, t)) = mark {
        if hit.is_none_or(|h| t <= h.3) {
            let p = &app.env.place[k];
            app.env.place_sel = Some((p.dz, p.tag.clone(), p.i));
            app.gui.confirm_delete = false;
            return;
        }
    }
    clear_pick(app);
    let Some((mi, pi, ti, dist)) = hit else { return };
    let Some(v) = app.view.as_mut() else { return };
    let m = &mut v.models[mi];
    let name = m.name.clone();
    if let Some(p) = m.parts_mut().get_mut(pi) {
        p.highlight = PICK_HL;
    }
    app.gui.sel = Some(Sel { mi, pi, model: name, pos: [o[0] + d[0] * dist, o[1] + d[1] * dist, o[2] + d[2] * dist], tri: ti, dist });
}

pub fn right_panel(app: &mut App, ctx: &egui::Context) {
    let th = app.themes.theme().clone();
    egui::SidePanel::right("tools").default_width(330.0).width_range(220.0..=700.0).resizable(true).frame(crate::theme::panel_frame(&th)).show_animated(ctx, !app.hide_panels, |ui| {
        app.themes.paint_pattern(ui);
        egui::ScrollArea::vertical().show(ui, |ui| {
            if app.tab == crate::Tab::Shape {
                crate::shape::panel(app, ui);
                return;
            }
            if app.tab == crate::Tab::Uv {
                crate::uvtab::panel(app, ui);
                return;
            }
            if app.tab == crate::Tab::Paint {
                crate::painttab::panel(app, ui);
                return;
            }
            if app.tab == crate::Tab::Project {
                crate::projtab::panel(app, ui);
                return;
            }
            if app.tab == crate::Tab::Sculpt {
                crate::sculpttab::panel(app, ui);
                return;
            }
            if app.tab == crate::Tab::Rig {
                crate::rigtab::panel(app, ui);
                return;
            }
            if app.tab != crate::Tab::View {
                crate::theme::title_bar(ui, &th, app.tab.label());
                ui.add_space(4.0);
                ui.label(app.tab.help());
                ui.add_space(6.0);
                ui.colored_label(th.text_dim, "This tab is being built next. Its tools will appear here.");
                return;
            }
            if crate::WEB {
                viewer_panel(app, ui, &th);
                return;
            }
            crate::importer::panel(app, ui);
            crate::scenery::panel(app, ui);
            crate::coledit::panel(app, ui);
            crate::theme::section(ui, &th, "Grid, cursor & coordinates", "The floor grid, world coordinates in the view's corner, and the 3D cursor (Shift+right-click places it)", false, |ui| {
                crate::create::view_settings(app, ui);
                ui.label(format!("3D cursor: {:.1}, {:.1}, {:.1}", app.create.cursor[0], app.create.cursor[1], app.create.cursor[2]));
                if ui.button("Reset cursor").on_hover_text("Back to the origin (0, 0, 0)").clicked() {
                    app.create.cursor = [0.0; 3];
                }
            });
            crate::theme::section(ui, &th, "Picked", "What you clicked in the view: its model, material and textures, and buttons to hide or isolate it", true, |ui| picked_ui(app, ui));
            crate::theme::section(ui, &th, "Time and weather", "The stage's time of day, weather, room and lighting switches", true, |ui| env_ui(app, ui));
            crate::theme::section(ui, &th, "Animations", "Play, pause and scrub the loaded animations", false, |ui| anim_ui(app, ui));
            crate::theme::section(ui, &th, "Placements", "The stage's placed actors: find, move, edit, duplicate or delete them", false, |ui| place_ui(app, ui));
            if app.env.collision.files > 0 {
                crate::theme::section(ui, &th, "Collision", "The loaded collision (.kcl / .dzb) drawn see-through over the scene: green floor, blue wall, red ceiling", false, |ui| collision_ui(app, ui));
            }
            crate::theme::section(ui, &th, "Save", "Save edited stage and room files back into archives", false, |ui| save_ui(app, ui));
        });
    });
}

/// The right side of the web viewer: what there is to look at, nothing to edit or save.
fn viewer_panel(app: &mut App, ui: &mut egui::Ui, th: &crate::theme::Theme) {
    crate::theme::section(ui, th, "Picked", "What you clicked in the view: its model, material and textures", true, |ui| picked_ui(app, ui));
    crate::theme::section(ui, th, "Animations", "Play, pause and scrub the loaded animations", true, |ui| anim_ui(app, ui));
    crate::theme::section(ui, th, "Time and weather", "The stage's time of day, weather, room and lighting switches", app.env.stage.is_some(), |ui| env_ui(app, ui));
    crate::theme::section(ui, th, "Grid & coordinates", "The floor grid, and world coordinates in the view's corner", false, |ui| crate::create::view_settings(app, ui));
    if app.env.collision.files > 0 {
        crate::theme::section(ui, th, "Collision", "The loaded collision (.kcl / .dzb) drawn see-through over the scene: green floor, blue wall, red ceiling", false, |ui| collision_ui(app, ui));
    }
}

fn picked_ui(app: &mut App, ui: &mut egui::Ui) {
    if app.gui.sel.as_ref().is_some_and(|s| !valid(app, s)) {
        app.gui.sel = None;
    }
    let Some(s) = app.gui.sel.clone() else {
        ui.label("Click a piece in the view to pick it. Double-click sets the orbit point. Esc clears.");
        if ui.button("Show all hidden pieces").on_hover_text("Bring back every piece you hid").clicked() {
            show_all(app);
        }
        return;
    };
    let v = app.view.as_ref().expect("checked");
    let m = &v.models[s.mi];
    let p = &m.parts()[s.pi];
    let mat = m.bmd.materials.get(p.material);
    let textures: Vec<String> = mat.map(|mat| mat.tex_no.iter().flatten().filter_map(|&t| m.bmd.texture_names.get(t as usize).cloned()).collect()).unwrap_or_default();
    egui::Grid::new("picked").num_columns(2).show(ui, |ui| {
        ui.label("Model");
        ui.label(&m.name);
        ui.end_row();
        ui.label("Shape");
        ui.label(p.shape.to_string());
        ui.end_row();
        ui.label("Material");
        ui.label(mat.map(|m| m.name.as_str()).unwrap_or("?"));
        ui.end_row();
        ui.label("Textures");
        ui.label(if textures.is_empty() { "none".to_string() } else { textures.join(", ") });
        ui.end_row();
        ui.label("Triangle");
        ui.label(s.tri.to_string());
        ui.end_row();
        ui.label("Position");
        ui.label(format!("{:.1}, {:.1}, {:.1}", s.pos[0], s.pos[1], s.pos[2]));
        ui.end_row();
        ui.label("Distance");
        ui.label(format!("{:.1}", s.dist));
        ui.end_row();
        ui.label("See-through");
        ui.label(if p.translucent { "yes" } else { "no" });
        ui.end_row();
    });
    let cull = mat.map(|m| m.cull).unwrap_or(0);
    let mut back = cull == cubify_formats::check::CULL_BACK;
    let editing = app.shape.session.as_ref().is_some_and(|ss| ss.model == m.name);
    let mut flip = None;
    if !crate::WEB {
    ui.horizontal(|ui| {
        let r = ui.add_enabled(!editing && mat.is_some(), egui::Checkbox::new(&mut back, "Backface Culling"));
        let r = r.on_hover_text("Hide this material's faces when seen from behind, like Blender's Backface Culling. Off draws both sides (Cubify's default)");
        let r = if editing { r.on_disabled_hover_text("Stop editing this model in the Shape tab first") } else { r };
        if r.changed() {
            flip = Some(back);
        }
        if cull == 1 || cull == 3 {
            ui.colored_label(egui::Color32::from_rgb(230, 170, 60), if cull == 1 { "(culls front faces)" } else { "(culls both sides)" });
        }
    });
    }
    if let Some(on) = flip {
        let (mi, material) = (s.mi, p.material);
        if let Err(e) = set_backface(app, mi, material, on) {
            app.say(e);
        }
        return;
    }
    let (mmin, mmax) = (m.min, m.max);
    ui.horizontal_wrapped(|ui| {
        if ui.button("Hide piece").on_hover_text("Hide the piece you clicked (it can't be clicked again until you show it)").clicked() {
            clear_pick(app);
            if let Some(p) = app.view.as_mut().and_then(|v| v.models.get_mut(s.mi)).and_then(|m| m.parts_mut().get_mut(s.pi)) {
                p.hidden = true;
            }
        }
        if ui.button("Show only this model").on_hover_text("Hide every other model (sky stays)").clicked() {
            if let Some(v) = app.view.as_mut() {
                for (i, m) in v.models.iter_mut().enumerate() {
                    if !m.sky {
                        m.visible = i == s.mi;
                    }
                }
            }
        }
        if ui.button("Frame model").on_hover_text("Point the camera at the whole model this piece belongs to").clicked() {
            app.camera.frame(mmin, mmax);
        }
        if ui.button("Show all").on_hover_text("Every model and piece back on").clicked() {
            show_all(app);
        }
        if ui.button("Clear").on_hover_text("Forget the clicked piece (key: Esc)").clicked() {
            clear_pick(app);
        }
    });
}

fn show_all(app: &mut App) {
    if let Some(v) = app.view.as_mut() {
        for m in &mut v.models {
            m.visible = true;
            for p in m.parts_mut() {
                p.hidden = false;
            }
        }
    }
}

fn env_ui(app: &mut App, ui: &mut egui::Ui) {
    if app.env.stage.is_none() {
        ui.label("Open a stage folder (or STG_00.arc) for its lighting, fog, sky and weather.");
        return;
    }
    let mut placements = false;
    let mut msg: Option<String> = None;
    {
        let e = &mut app.env;
        ui.horizontal(|ui| {
            ui.label("Time");
            ui.add(egui::Slider::new(&mut e.hour, 0.0..=24.0).step_by(0.25).show_value(false)).on_hover_text("The time of day: drag for morning, noon, sunset, night");
            ui.strong(fmt_hour(e.hour));
        });
        #[cfg(target_arch = "wasm32")]
        crate::web::time_switch(ui);
        ui.horizontal(|ui| {
            ui.label("Weather");
            let names = ["clear", "cloudy", "rain", "", "", "", "", ""];
            egui::ComboBox::from_id_salt("pat").selected_text(format!("{} {}", e.pat, names[e.pat.min(7)])).show_ui(ui, |ui| {
                for (i, n) in names.iter().enumerate() {
                    ui.selectable_value(&mut e.pat, i, format!("{i} {n}"));
                }
            });
            ui.label("Layer");
            let before = e.layer;
            egui::ComboBox::from_id_salt("layer").width(40.0).selected_text(e.layer.to_string()).show_ui(ui, |ui| {
                for i in 0..15 {
                    ui.selectable_value(&mut e.layer, i, i.to_string());
                }
            });
            placements |= e.layer != before;
        });
        let n_rooms = e.stage.as_ref().and_then(|s| s.chunks.get("EVLY")).map_or(1, |c| c.count.max(1));
        ui.horizontal(|ui| {
            ui.label("Room");
            egui::ComboBox::from_id_salt("room").width(40.0).selected_text(e.room.to_string()).show_ui(ui, |ui| {
                for i in 0..n_rooms {
                    ui.selectable_value(&mut e.room, i, i.to_string());
                }
            });
            ui.label("Stage name");
            let r = ui.add(egui::TextEdit::singleline(&mut e.stage_name).desired_width(70.0)).on_hover_text("e.g. F_SP127: some colours depend on the stage");
            if r.changed() {
                e.stage_name = e.stage_name.trim().to_ascii_uppercase();
            }
        });
        ui.horizontal_wrapped(|ui| {
            ui.checkbox(&mut e.on, "Stage lighting").on_hover_text("Light the models with the stage's own colours for this time and weather");
            ui.checkbox(&mut e.fog, "Fog").on_hover_text("The stage's distance fog");
            ui.checkbox(&mut e.sunmoon, "Sun/moon light").on_hover_text("Light from the sun by day and the moon by night");
            ui.checkbox(&mut e.actor_light, "Actor light").on_hover_text("The lighting the game gives characters and objects");
        });
        if e.stage.is_some() && !crate::WEB {
            let id = egui::Id::new("fog_distance_edit");
            let now = e.state().map(|s| [s.p.fog_start_z, s.p.fog_end_z]).unwrap_or([500.0, 120000.0]);
            let mut v: [f32; 2] = ui.data_mut(|d| *d.get_temp_mut_or(id, now));
            let mut apply = false;
            ui.horizontal_wrapped(|ui| {
                ui.label("Fog distance").on_hover_text("Where the stage's fog starts and where it is fully thick, in game units (Link is 163 tall)");
                ui.add(egui::DragValue::new(&mut v[0]).speed(50.0).range(0.0..=1_000_000.0).prefix("start "));
                ui.add(egui::DragValue::new(&mut v[1]).speed(100.0).range(1.0..=1_000_000.0).prefix("end "));
                apply = ui.button("Set").on_hover_text("Write these into every time of day and weather in the stage file. Saved with the stage archive").clicked();
            });
            if apply && v[1] > v[0] {
                let n = e.set_fog(Some(v[0]), Some(v[1]), None);
                msg = Some(format!("Fog set to {:.0}-{:.0} in {n} palettes of the stage file (save the stage archive to keep it)", v[0], v[1]));
            }
            ui.data_mut(|d| d.insert_temp(id, v));
        }
        let tw = e.twilight;
        ui.horizontal_wrapped(|ui| {
            ui.checkbox(&mut e.twilight, "Twilight").on_hover_text("Show the stage covered in Twilight");
            ui.checkbox(&mut e.senses, "Wolf senses").on_hover_text("The wolf's senses view");
            ui.checkbox(&mut e.lantern, "Lantern").on_hover_text("Link's lantern light");
            ui.checkbox(&mut e.lake_dry, "Lake dry").on_hover_text("Lake Hylia's dried-up state");
        });
        if e.twilight != tw {
            e.layer = if e.twilight { 14 } else { 0 };
            placements = true;
        }
        ui.horizontal(|ui| {
            ui.label("Pond season");
            let s = ["none", "spring", "summer", "autumn", "winter"];
            egui::ComboBox::from_id_salt("season").selected_text(s[(e.season as usize).min(4)]).show_ui(ui, |ui| {
                for (i, n) in s.iter().enumerate() {
                    ui.selectable_value(&mut e.season, i as u32, *n);
                }
            });
            ui.label("Moon day");
            let mut d = e.date % 8;
            egui::ComboBox::from_id_salt("date").width(70.0).selected_text(format!("{d}")).show_ui(ui, |ui| {
                for i in 0..8u32 {
                    let t = match i {
                        0 => " (full)",
                        4 => " (new)",
                        _ => "",
                    };
                    ui.selectable_value(&mut d, i, format!("{i}{t}"));
                }
            });
            e.date = d;
        });
    }
    ui.separator();
    ui.horizontal_wrapped(|ui| {
        let mut sky = !app.hide_sky;
        ui.checkbox(&mut sky, "Sky").on_hover_text("Draw the sky dome");
        app.hide_sky = !sky;
        ui.checkbox(&mut app.env.skyfx, "Sun/moon/stars").on_hover_text("Draw the sun, moon and stars in the sky");
        let mut bloom = !app.no_bloom;
        ui.checkbox(&mut bloom, "Bloom").on_hover_text("The soft glow around bright things");
        app.no_bloom = !bloom;
        ui.checkbox(&mut app.env.lens, "Lens flare").on_hover_text("The sun's lens flare");
    });
    let w = &mut app.env.weather;
    ui.horizontal(|ui| {
        ui.label("Rain");
        ui.add(egui::Slider::new(&mut w.rain, 0..=250)).on_hover_text("How hard it rains (0 = dry)");
    });
    ui.horizontal(|ui| {
        ui.label("Snow");
        ui.add(egui::Slider::new(&mut w.snow, 0..=500)).on_hover_text("How much snow falls (0 = none)");
    });
    ui.horizontal(|ui| {
        ui.checkbox(&mut w.blizzard, "Blizzard").on_hover_text("Blowing, sideways snow");
        let mut splash = !w.no_splash;
        ui.checkbox(&mut splash, "Splashes").on_hover_text("Raindrops splashing on the ground");
        w.no_splash = !splash;
    });
    let need_rain = app.env.weather.rain > 0 && !app.btis.contains_key("ball32_i4");
    let need_snow = app.env.weather.snow > 0 && !app.btis.contains_key("snow_tex");
    if need_rain || need_snow {
        ui.colored_label(egui::Color32::from_rgb(240, 190, 80), "Rain and snow use the game's own textures from Always.arc: open it too to see them.");
    }
    if placements {
        app.env.read_placements();
    }
    if let Some(s) = app.env.state() {
        ui.weak(format!("palette {} to {} ({:.0}%), set {}", s.pids[0], s.pids[1], s.ratio * 100.0, s.psel));
    }
    if let Some(m) = msg {
        app.say(m);
    }
}

fn anim_ui(app: &mut App, ui: &mut egui::Ui) {
    if app.player.list.is_empty() {
        ui.label("No animations loaded. Open an archive with bck/btk/brk/btp files.");
        return;
    }
    ui.horizontal(|ui| {
        if ui.button(if app.player.playing { "⏸ Pause" } else { "▶ Play" }).on_hover_text("Play or pause the animations").clicked() {
            app.player.playing = !app.player.playing;
            if app.player.playing && app.player.speed == 0.0 {
                app.player.speed = 1.0;
            }
        }
        ui.label("Speed");
        ui.add(egui::Slider::new(&mut app.player.speed, 0.0..=4.0)).on_hover_text("How fast animations play (1 = game speed)");
    });
    let max = app.player.list.iter().map(|a| a.len).max().unwrap_or(1).max(1) as f32;
    let mut f = app.player.frame;
    ui.horizontal(|ui| {
        ui.label("Frame");
        if ui.add(egui::Slider::new(&mut f, 0.0..=max)).on_hover_text("Scrub to any frame of the animation").changed() {
            app.set_frame(f);
        }
    });
    // The picked model; with nothing picked, the model already playing something (or the one being replaced).
    let picked = app.gui.sel.as_ref().filter(|s| valid(app, s)).map(|s| (s.mi, s.model.clone()));
    let fallback = || -> Option<(usize, String)> {
        let v = app.view.as_ref()?;
        let rep = app.imports.iter().rev().find(|x| x.replace.is_some()).map(|x| x.name.clone());
        v.models.iter().position(|m| !m.playing.is_empty()).or_else(|| v.models.iter().position(|m| rep.as_deref().is_some_and(|r| m.name == r || m.name.ends_with(r)))).map(|i| (i, v.models[i].name.clone()))
    };
    let target = picked.clone().or_else(fallback);
    ui.weak(match (&picked, &target) {
        (Some((_, n)), _) => format!("▶ on a row plays it on the picked model ({n}), in place of the one playing"),
        (None, Some((_, n))) => format!("▶ on a row plays it on {n}, in place of the one playing (click another model in the view to play on that instead)"),
        _ => "Click a model in the view first, then ▶ on a row plays that animation on it.".to_string(),
    });
    let mut play: Option<usize> = None;
    egui::ScrollArea::vertical().id_salt("anims").max_height(220.0).show(ui, |ui| {
        for (i, a) in app.player.list.iter().enumerate() {
            ui.horizontal(|ui| {
                if ui.add_enabled(target.is_some(), egui::Button::new("▶").small()).clicked() {
                    play = Some(i);
                }
                let on = target.as_ref().and_then(|(mi, _)| app.view.as_ref()?.models.get(*mi)).is_some_and(|m| m.playing.contains(&i));
                let text = format!("{}  ({} frames)", a.name, a.len);
                if on {
                    ui.strong(text);
                } else {
                    ui.label(text);
                }
            });
        }
    });
    if let (Some(ai), Some((mi, _))) = (play, target) {
        let f = app.player.frame;
        if let Some(m) = app.view.as_mut().and_then(|v| v.models.get_mut(mi)) {
            // One skeleton animation at a time (the new one replaces the old); texture and colour ones stack.
            let kind = std::mem::discriminant(&app.player.list[ai].kind);
            let list = &app.player.list;
            m.playing.retain(|&o| std::mem::discriminant(&list[o].kind) != kind);
            m.playing.push(ai);
            crate::anim::apply(&mut m.bmd, &mut m.anim, &app.player.list[ai], f);
        }
        app.player.playing = true;
        if app.player.speed == 0.0 {
            app.player.speed = 1.0;
        }
    }
    if let Some(v) = app.view.as_ref() {
        let bound: Vec<String> = v.models.iter().filter(|m| !m.playing.is_empty()).map(|m| format!("{}: {}", m.name, m.playing.iter().map(|&i| app.player.list[i].name.as_str()).collect::<Vec<_>>().join(", "))).collect();
        if !bound.is_empty() {
            ui.separator();
            ui.label("Playing:");
            for b in bound {
                ui.weak(b);
            }
        }
    }
}

fn place_ui(app: &mut App, ui: &mut egui::Ui) {
    if app.env.stage.is_none() && app.env.rooms.is_empty() {
        ui.label("Open a stage folder to see its placements.");
        return;
    }
    ui.horizontal(|ui| {
        ui.checkbox(&mut app.env.place_show, "Show markers").on_hover_text("Show a box at every placed actor");
        ui.label(format!("{} on layer {}", app.env.place.len(), app.env.layer));
    });
    ui.horizontal(|ui| {
        ui.label("Find");
        ui.text_edit_singleline(&mut app.gui.place_filter);
    });
    let filter = app.gui.place_filter.to_ascii_lowercase();
    let sel = app.env.selected();
    let mut pick: Option<usize> = None;
    {
        let dzs = app.env.all_dz();
        egui::ScrollArea::vertical().id_salt("places").max_height(200.0).show(ui, |ui| {
            for (k, p) in app.env.place.iter().enumerate() {
                let file = dzs.get(p.dz).map(|d| d.name.rsplit('/').next().unwrap_or(&d.name)).unwrap_or("?");
                let text = format!("{k}  {}  {} {}  {file}", p.name, p.tag, p.i);
                if !filter.is_empty() && !text.to_ascii_lowercase().contains(&filter) {
                    continue;
                }
                if ui.selectable_label(sel == Some(k), text).on_hover_text("Select this placement to edit it").clicked() {
                    pick = Some(k);
                }
            }
        });
    }
    crate::dzexport::panel(app, ui);
    if let Some(k) = pick {
        let p = &app.env.place[k];
        app.env.place_sel = Some((p.dz, p.tag.clone(), p.i));
        app.gui.confirm_delete = false;
    }
    let Some(k) = app.env.selected() else {
        ui.weak("Click a row or a marker in the view to select it.");
        return;
    };
    ui.separator();
    let mut p = app.env.place[k].clone();
    let before = p.clone();
    if let Some(a) = crate::place::actor_entry(&p.name) {
        ui.weak(format!("actor {} (proc {}), archives: {}", a.file, a.proc, crate::place::actor_arcs(&p.name).join(", ")));
    }
    egui::Grid::new("place_edit").num_columns(2).show(ui, |ui| {
        ui.label("Name");
        let mut n = p.name.clone();
        if ui.add(egui::TextEdit::singleline(&mut n).char_limit(8).desired_width(90.0)).changed() {
            p.name = n;
        }
        ui.end_row();
        ui.label("Params");
        ui.add(egui::DragValue::new(&mut p.params).hexadecimal(8, false, true).prefix("0x")).on_hover_text("The actor's parameters (hex): what it does depends on the actor");
        ui.end_row();
        ui.label("Position");
        ui.horizontal(|ui| {
            for c in &mut p.pos {
                ui.add(egui::DragValue::new(c).speed(1.0).max_decimals(1)).on_hover_text("Drag or type the position");
            }
        });
        ui.end_row();
        ui.label("Angle (deg)");
        ui.horizontal(|ui| {
            for r in &mut p.rot {
                let mut deg = *r as f32 * 180.0 / 32768.0;
                if ui.add(egui::DragValue::new(&mut deg).speed(1.0).max_decimals(1)).on_hover_text("Drag or type the angle in degrees").changed() {
                    *r = (deg * 32768.0 / 180.0).round() as i32 as i16;
                }
            }
        });
        ui.end_row();
        if let Some(sc) = p.scale.as_mut() {
            ui.label("Scale");
            ui.horizontal(|ui| {
                for c in sc.iter_mut() {
                    ui.add(egui::DragValue::new(c).range(0..=255)).on_hover_text("Drag or type the size");
                }
            });
            ui.end_row();
        }
        ui.label("Set ID");
        ui.add(egui::DragValue::new(&mut p.set_id).hexadecimal(4, false, true).prefix("0x")).on_hover_text("The placement's set ID (hex)");
        ui.end_row();
    });
    let mut moved_here = false;
    let mut action = 0;
    ui.horizontal_wrapped(|ui| {
        if ui.button("Look at it").on_hover_text("Move the camera to this placement").clicked() {
            action = 1;
        }
        if ui.button("Move to orbit point").on_hover_text("Double-click the ground first to set the orbit point").clicked() {
            p.pos = app.camera.target;
            moved_here = true;
        }
        if ui.button("Duplicate").on_hover_text("Make a copy of this placement").clicked() {
            action = 2;
        }
        let del = if app.gui.confirm_delete { "Click again to delete" } else { "Delete" };
        if ui.button(del).on_hover_text("Delete this placement (click twice to be sure)").clicked() {
            if app.gui.confirm_delete {
                action = 3;
            } else {
                app.gui.confirm_delete = true;
            }
        }
    });
    if moved_here || p.name != before.name || p.params != before.params || p.pos != before.pos || p.rot != before.rot || p.scale != before.scale || p.set_id != before.set_id {
        if let Some(dz) = app.env.dz_mut(p.dz) {
            crate::place::write(dz, &p);
        }
        app.env.place[k] = p.clone();
    }
    match action {
        1 => {
            app.camera.target = p.pos;
            app.camera.distance = 600.0;
        }
        2 => {
            if let Some(dz) = app.env.dz_mut(p.dz) {
                crate::place::duplicate(dz, &p);
                let n = dz.chunks[&p.tag].count;
                app.env.read_placements();
                app.env.place_sel = Some((p.dz, p.tag.clone(), n - 1));
            }
        }
        3 => {
            if let Some(dz) = app.env.dz_mut(p.dz) {
                crate::place::delete(dz, &p);
            }
            app.env.place_sel = None;
            app.env.read_placements();
            app.gui.confirm_delete = false;
        }
        _ => {}
    }
}

fn save_ui(app: &mut App, ui: &mut egui::Ui) {
    let mut changed: Vec<String> = app.env.all_dz().iter().filter(|d| d.dirty).map(|d| d.name.clone()).collect();
    changed.extend(app.edited_models.keys().map(|k| format!("{k} (shape edited)")));
    if changed.is_empty() {
        ui.label("Nothing changed yet.");
    } else {
        ui.label("Changed files:");
        for c in &changed {
            ui.weak(c);
        }
    }
    ui.weak("Save writes a NEW archive where you choose; the opened file is only replaced if you pick it.");
    let names: Vec<String> = app.archives.iter().map(|(n, _)| n.clone()).filter(|n| !n.contains(':')).collect();
    let mut save: Option<String> = None;
    for n in &names {
        ui.horizontal(|ui| {
            if ui.button("Save as…").on_hover_text("Save this archive with your changes to a file you choose").clicked() {
                save = Some(n.clone());
            }
            ui.label(n);
        });
    }
    if let Some(n) = save {
        let short = n.rsplit(['/', '\\']).next().unwrap_or(&n).to_string();
        if let Some(out) = rfd::FileDialog::new().set_file_name(&short).add_filter("Archive", &["arc"]).save_file() {
            match app.save_archive(&n, &out) {
                Ok((k, lines)) => {
                    for l in &lines {
                        app.say(l.clone());
                    }
                    app.say(format!("Saved {} ({k} changed files)", out.display()));
                }
                Err(e) => app.say(format!("Save failed: {e}")),
            }
        }
    }
}

pub fn view_tools(app: &mut App, ui: &mut egui::Ui, ctx: &egui::Context) {
    let th = app.themes.theme().clone();
    ui.horizontal(|ui| {
        ui.label("Fly speed").on_hover_text("How fast W A S D and Q / E move the camera, in game units a second (Link is 163 tall). Shift flies 3x faster. You can also scroll while holding the right mouse button");
        let (lo, hi) = crate::camera::FLY_SPEED_RANGE;
        ui.add(egui::Slider::new(&mut app.camera.fly_speed, lo..=hi).logarithmic(true).suffix(" /s"));
        if ui.small_button("Reset").on_hover_text("Back to 3000 a second").clicked() {
            app.camera.fly_speed = crate::camera::DEFAULT_FLY_SPEED;
        }
    });
    if crate::theme::button(ui, &th, "Screenshot…", "Save the view as a PNG picture", false, true).clicked() {
        if let Some(p) = rfd::FileDialog::new().set_file_name("cubify.png").add_filter("PNG", &["png"]).save_file() {
            app.gui.shot = Some(p);
        }
    }
    if crate::theme::button(ui, &th, "Copy view", "Copy where the camera is (eye, look at, field of view) as text", false, true).clicked() {
        let c = &app.camera;
        let (e, t) = (c.eye(), c.target);
        ctx.copy_text(format!(
            "{{\"eye\": [{:.1}, {:.1}, {:.1}], \"look_at\": [{:.1}, {:.1}, {:.1}], \"fov\": {:.1}}}",
            e[0], e[1], e[2], t[0], t[1], t[2], c.fovy.to_degrees()
        ));
        app.say("View copied".into());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hours() {
        assert_eq!(fmt_hour(0.0), "00:00");
        assert_eq!(fmt_hour(13.25), "13:15");
        assert_eq!(fmt_hour(24.0), "00:00");
    }

    #[test]
    fn box_hits() {
        assert_eq!(ray_box([0.0, 0.0, -100.0], [0.0, 0.0, 1.0], [0.0, 0.0, 0.0], 10.0), Some(90.0));
        assert_eq!(ray_box([0.0, 50.0, -100.0], [0.0, 0.0, 1.0], [0.0, 0.0, 0.0], 10.0), None);
        assert_eq!(ray_box([0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 0.0, 0.0], 10.0), Some(0.0));
    }
}

fn collision_ui(app: &mut App, ui: &mut egui::Ui) {
    let th = app.themes.theme().clone();
    let c = &mut app.env.collision;
    ui.checkbox(&mut c.show, "Show collision").on_hover_text("Draw the loaded .kcl and .dzb collision see-through over the scene");
    ui.horizontal(|ui| {
        ui.label("Opacity");
        ui.add(egui::Slider::new(&mut c.alpha, 0.05..=1.0).fixed_decimals(2));
    });
    ui.horizontal(|ui| {
        for (name, col) in [("floor", crate::colview::FLOOR), ("wall", crate::colview::WALL), ("ceiling", crate::colview::CEILING)] {
            let (rect, _) = ui.allocate_exact_size(egui::vec2(12.0, 12.0), egui::Sense::hover());
            ui.painter().rect_filled(rect, 2.0, egui::Color32::from_rgb((col[0] * 255.0) as u8, (col[1] * 255.0) as u8, (col[2] * 255.0) as u8));
            ui.label(name);
        }
    });
    ui.colored_label(th.text_dim, format!("{} collision files, {} triangles. Looking down from above shows the ceilings (red) first: use eye-height cameras.", c.files, c.triangles()));
}

pub fn set_backface(app: &mut App, mi: usize, material: usize, on: bool) -> Result<String, String> {
    let v = app.view.as_ref().ok_or("nothing is open")?;
    let m = v.models.get(mi).ok_or("no such model")?;
    let name = m.name.clone();
    if app.shape.session.as_ref().is_some_and(|s| s.model == name) {
        return Err("Stop editing this model in the Shape tab first".into());
    }
    let mat_name = m.bmd.materials.get(material).map(|x| x.name.clone()).unwrap_or_default();
    let bytes = app.edited_models.get(&name).cloned().unwrap_or_else(|| m.file.as_ref().clone());
    let mode = if on { cubify_formats::check::CULL_BACK } else { cubify_formats::check::CULL_NONE };
    let nb = cubify_formats::check::set_cull(&bytes, material, mode).map_err(|e| e.to_string())?;
    app.edited_models.insert(name.clone(), nb.clone());
    clear_pick(app);
    if let Some(v) = app.view.as_mut() {
        v.models.retain(|x| x.name != name);
    }
    app.read_model(name.clone(), nb);
    let msg = format!("{name}: Backface Culling {} on {mat_name}", if on { "on" } else { "off" });
    app.say(msg.clone());
    Ok(msg)
}
