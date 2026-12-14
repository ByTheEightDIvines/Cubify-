use eframe::egui;

use crate::guide::{self, Block};
use crate::icons::{self, Icon};
use crate::theme;
use crate::{App, Tab};

#[derive(Default, Clone, Copy, PartialEq, Eq)]
pub enum Page {
    #[default]
    Guide,
    Hotkeys,
    Icons,
    /// Every picker option, flag and warning of the import / new archive / Replace / .dusk checks.
    Checks,
}

#[derive(Default)]
pub struct HelpState {
    pub open: bool,
    pub page: Page,
    pub guide: usize,
    pub contents: bool,
}

pub fn keys(app: &mut App, ctx: &egui::Context) {
    if ctx.input(|i| i.key_pressed(egui::Key::F1)) {
        app.help.open = !app.help.open;
    }
}

pub fn button(app: &mut App, ui: &mut egui::Ui, th: &theme::Theme) {
    if theme::button_icon(ui, th, Some(Icon::Help), "Help", "A guide for new users, every hotkey and what the icons mean (F1)", app.help.open, true).clicked() {
        app.help.open = !app.help.open;
    }
}

type Rows = &'static [(&'static str, &'static str)];

const HOTKEYS: &[(&str, Option<Tab>, Rows)] = &[
    (
        "Everywhere",
        None,
        &[
            ("F1", "Open or close this help"),
            ("Ctrl+Space", "Big view: hide the side panels"),
            ("Ctrl+Z", "Undo (in the editing tabs)"),
            ("Ctrl+Shift+Z  /  Ctrl+Y", "Redo"),
        ],
    ),
    (
        "Numpad view keys (like Blender)",
        None,
        &[
            ("Numpad 1  /  Ctrl+1", "Look from the front / the back"),
            ("Numpad 3  /  Ctrl+3", "Look from the right / the left"),
            ("Numpad 7  /  Ctrl+7", "Look from the top / the bottom"),
            ("Numpad 9", "Look from the other side"),
            ("Numpad 5", "Perspective <-> orthographic (flat, no perspective)"),
            ("Numpad 2 4 6 8", "Turn the view 15 degrees down / left / right / up"),
            ("Ctrl + Numpad 2 4 6 8", "Slide the view down / left / right / up"),
            ("Numpad +  /  -", "Zoom in / out"),
            ("Numpad .", "Frame the selection (everything if nothing is picked)"),
            ("", "1, 3 and 7 switch to orthographic by themselves; turning the view goes back to perspective."),
            ("", "On Windows, Num Lock must be on."),
        ],
    ),
    (
        "Moving the view: View tab",
        Some(Tab::View),
        &[
            ("Left-drag", "Orbit round the target"),
            ("Right- or middle-drag", "Pan"),
            ("Wheel", "Zoom"),
            ("Click", "Pick a piece or a placement"),
            ("Double-click", "Orbit round the point clicked"),
            ("W A S D", "Fly forward / left / back / right"),
            ("Q  /  E", "Fly down / up"),
            ("Shift (while flying)", "Fly 3x faster"),
            ("Right-button + wheel", "Fly faster / slower (Fly speed in the View tab)"),
            ("F", "Frame everything"),
            ("Esc", "Forget the picked piece"),
        ],
    ),
    (
        "Moving the view: editing tabs",
        None,
        &[
            ("Right-drag", "Orbit (Shape, Sculpt, UV, Paint, Project, Rig)"),
            ("Middle-drag", "Pan"),
            ("Wheel", "Zoom"),
            ("Flat views (UV, Paint)", "Middle- or right-drag pans, the wheel zooms at the mouse, Home resets"),
        ],
    ),
    (
        "Shape",
        Some(Tab::Shape),
        &[
            ("1  /  2  /  3", "Select vertices / edges / faces"),
            ("Click", "Pick (Shift+click adds or removes)"),
            ("Drag on empty space", "Box select (Shift adds, Ctrl removes)"),
            ("A  /  Alt+A", "Select all / nothing"),
            ("Ctrl+I", "Invert the selection"),
            ("L", "Add everything connected"),
            ("Ctrl + +  /  Ctrl + -", "Grow / shrink the selection"),
            ("G  /  R  /  S", "Move / rotate / scale"),
            ("X  Y  Z (while moving)", "Lock to that axis"),
            ("Click or Enter", "Keep the move"),
            ("Esc or right-click", "Cancel the move"),
            ("Ctrl (while moving)", "Snap onto a point"),
            ("Wheel (while moving)", "Proportional editing size"),
            ("E", "Extrude: faces, open edges (a new strip) or points (copies to Fill)"),
            ("I", "Inset"),
            ("F", "Fill: a face from the picked points (new points face the camera)"),
            ("Shift+A", "Add Mesh menu: plane, cube, circle, UV sphere, cylinder, cone, torus (at the 3D cursor)"),
            ("Ctrl+right-click", "Add a point under the mouse (added to the selection)"),
            ("M", "Merge at centre"),
            ("Shift+D", "Duplicate"),
            ("X  or  Delete", "Delete…"),
            ("Ctrl+R", "Loop cut"),
            ("Ctrl+B  /  Ctrl+Shift+B", "Bevel edges / bevel corners"),
            ("O", "Proportional editing on / off"),
            ("Ctrl+wheel (Brush select)", "Brush size; Ctrl while brushing removes"),
            ("Home", "Frame the selection"),
        ],
    ),
    (
        "Grid, 3D cursor & gizmo (every tab)",
        None,
        &[
            ("Shift+right-click", "Place the 3D cursor on the surface (or the floor); new meshes and points go there"),
            ("Click an axis of the corner gizmo", "Look from that side (X, Y, Z or the faded -X, -Y, -Z)"),
            ("Drag the corner gizmo", "Orbit"),
        ],
    ),
    (
        "Sculpt",
        Some(Tab::Sculpt),
        &[
            ("Left-drag", "Sculpt"),
            ("Ctrl (while sculpting)", "The opposite (dig in, shrink, take away)"),
            ("Shift (while sculpting)", "Smooth"),
            ("[  /  ]  or  Ctrl+wheel", "Brush size"),
            ("X", "Draw"),
            ("C", "Clay"),
            ("S", "Smooth"),
            ("G", "Grab"),
            ("I", "Inflate"),
            ("P", "Pinch"),
            ("L", "Layer"),
            ("M", "Mask"),
            ("K", "Snake hook"),
            ("T  /  Shift+T", "Scrape / flatten"),
        ],
    ),
    (
        "UV",
        Some(Tab::Uv),
        &[
            ("1  /  2  /  3", "Select vertices / edges / faces (3D view)"),
            ("Click (flat view)", "Pick a piece or a face (Shift adds, Ctrl removes)"),
            ("G  /  R  /  S", "Move / rotate / scale the picked (flat view)"),
            ("X  /  Y (while moving)", "Lock to that axis"),
            ("Enter or click  /  Esc", "Keep / cancel"),
            ("U", "Unwrap"),
            ("A  /  Alt+A  /  Ctrl+I  /  L", "All / nothing / invert / connected"),
            ("Home", "Reset the flat view"),
        ],
    ),
    (
        "Paint",
        Some(Tab::Paint),
        &[
            ("Left-drag", "Paint"),
            ("B", "Paint brush"),
            ("E", "Erase"),
            ("R", "Smudge"),
            ("S", "Clone"),
            ("G", "Fill"),
            ("I", "Eyedropper"),
            ("Alt+click", "Pick a colour (Clone: where to copy from)"),
            ("X", "Mirror left / right on or off"),
            ("[  /  ]  or  Ctrl+wheel", "Brush size"),
            ("Move picture: drag", "Move the picture layer (Shift+drag turns it, the wheel scales it)"),
            ("Home", "Reset the flat view"),
        ],
    ),
    (
        "Project",
        Some(Tab::Project),
        &[
            ("Enter", "Stamp the picture onto the model"),
            ("Shift+wheel", "Picture size"),
            ("Ctrl+wheel", "Turn the picture"),
        ],
    ),
    (
        "Rig",
        Some(Tab::Rig),
        &[
            ("Left-drag (Paint weights)", "Paint weights for the yellow bone"),
            ("Ctrl (while painting)", "Take away"),
            ("Alt+click", "Pick the bone under the mouse (any click in Pose bones)"),
            ("[  /  ]  or  Ctrl+wheel", "Brush size"),
        ],
    ),
];

const ICONS: &[(&str, Option<Tab>, &[(Icon, &str, &str)])] = &[
    (
        "Tabs",
        None,
        &[
            (Icon::TabView, "View", "Look around: open files, time and weather, animations, placements"),
            (Icon::TabShape, "Shape", "Edit the mesh: points, edges and faces"),
            (Icon::TabSculpt, "Sculpt", "Push and pull the surface like clay"),
            (Icon::TabUv, "UV", "Lay the surface flat to decide where the texture goes"),
            (Icon::TabPaint, "Paint", "Paint onto the model in layers"),
            (Icon::TabProject, "Project", "Stamp a picture onto the model from the view"),
            (Icon::TabRig, "Rig", "Skeleton, weights and posing"),
            (Icon::Undo, "Undo", "Take back the last change (Ctrl+Z)"),
            (Icon::Redo, "Redo", "Put it back (Ctrl+Shift+Z)"),
            (Icon::Help, "Help", "This guide (F1)"),
        ],
    ),
    (
        "Shape: selecting",
        Some(Tab::Shape),
        &[
            (Icon::SelVertex, "Vertex", "Clicks pick single points (1)"),
            (Icon::SelEdge, "Edge", "Clicks pick edges (2)"),
            (Icon::SelFace, "Face", "Clicks pick faces (3)"),
            (Icon::PickBox, "Click / box", "Click to pick, drag on empty space for a box"),
            (Icon::PickBrush, "Brush", "Paint over points to select them"),
            (Icon::Knife, "Knife", "Drag a line across the model to cut it"),
            (Icon::SelAll, "All", "Select everything (A)"),
            (Icon::SelNone, "None", "Select nothing (Alt+A)"),
            (Icon::SelInvert, "Invert", "Swap selected and unselected (Ctrl+I)"),
            (Icon::SelLinked, "Linked", "Add everything connected (L)"),
            (Icon::SelGrow, "Grow", "Add the points next to the selection (Ctrl +)"),
            (Icon::SelShrink, "Shrink", "Drop the selection's outer points (Ctrl -)"),
        ],
    ),
    (
        "Shape: tools",
        Some(Tab::Shape),
        &[
            (Icon::Move, "Move", "Move the selection (G)"),
            (Icon::Rotate, "Rotate", "Turn the selection (R)"),
            (Icon::Scale, "Scale", "Grow or shrink the selection (S)"),
            (Icon::Extrude, "Extrude", "Pull the faces out as a new part (E)"),
            (Icon::Duplicate, "Duplicate", "Copy the faces and move the copy (Shift+D)"),
            (Icon::Inset, "Inset", "A smaller copy of the faces inside them (I)"),
            (Icon::Subdivide, "Subdivide", "Split each face into 4"),
            (Icon::MergeCentre, "Merge at centre", "Weld the points into one (M)"),
            (Icon::MergeDistance, "Merge by distance", "Weld points that sit very close"),
            (Icon::Fill, "Fill", "Make faces between the points (F)"),
            (Icon::Dissolve, "Dissolve", "Remove points and close the hole neatly"),
            (Icon::BevelEdges, "Bevel edges", "Round off edges (Ctrl+B)"),
            (Icon::BevelCorners, "Bevel corners", "Cut off corners (Ctrl+Shift+B)"),
            (Icon::LoopCut, "Loop cut", "A new edge loop round the model (Ctrl+R)"),
            (Icon::Bisect, "Bisect", "Cut the faces in a straight line"),
            (Icon::Flip, "Flip", "Turn faces inside out / outside out"),
            (Icon::Smooth, "Smooth", "Relax the points towards their neighbours"),
            (Icon::Flatten, "Flatten", "Press the points onto one flat plane"),
            (Icon::MirrorX, "Mirror X", "Mirror left <-> right"),
            (Icon::MirrorY, "Mirror Y", "Mirror up <-> down"),
            (Icon::MirrorZ, "Mirror Z", "Mirror front <-> back"),
            (Icon::Delete, "Delete…", "Delete points or faces (X)"),
        ],
    ),
    (
        "Sculpt brushes",
        Some(Tab::Sculpt),
        &[
            (Icon::SculptDraw, "Draw", "Raise the surface (X)"),
            (Icon::SculptClay, "Clay", "Build up like clay, filling dips first (C)"),
            (Icon::SculptClayStrips, "Clay strips", "Flat strips of clay for blocking out"),
            (Icon::SculptInflate, "Inflate", "Puff the surface out (I)"),
            (Icon::SculptSmooth, "Smooth", "Even out bumps (S)"),
            (Icon::SculptFlatten, "Flatten", "Press to one level (Shift+T)"),
            (Icon::SculptScrape, "Scrape", "Shave the bumps down (T)"),
            (Icon::SculptFill, "Fill", "Fill the dips up"),
            (Icon::SculptCrease, "Crease", "Cut a sharp groove"),
            (Icon::SculptPinch, "Pinch", "Pull the surface together into a ridge (P)"),
            (Icon::SculptGrab, "Grab", "Drag a part along (G)"),
            (Icon::SculptSnakeHook, "Snake hook", "Pull long shapes out (K)"),
            (Icon::SculptLayer, "Layer", "Raise an even layer (L)"),
            (Icon::SculptMask, "Mask", "Protect parts from sculpting (M)"),
        ],
    ),
    (
        "UV",
        Some(Tab::Uv),
        &[
            (Icon::UvPiece, "Whole piece", "A click picks the whole piece, up to the seams"),
            (Icon::UvFace, "One face", "A click picks one face"),
            (Icon::UvUnwrap, "Unwrap", "Lay the pieces flat and pack them (U)"),
            (Icon::UvProjectView, "Project from view", "Lay the faces out as the camera sees them"),
        ],
    ),
    (
        "Paint tools",
        Some(Tab::Paint),
        &[
            (Icon::PaintBrush, "Paint", "Paint with the colour (B)"),
            (Icon::PaintErase, "Erase", "Rub the layer out (E)"),
            (Icon::PaintSmudge, "Smudge", "Push the colours along (R)"),
            (Icon::PaintClone, "Clone", "Copy one part onto another (S)"),
            (Icon::PaintBlur, "Blur", "Soften"),
            (Icon::PaintSharpen, "Sharpen", "Crisp up"),
            (Icon::PaintDodge, "Dodge", "Lighten"),
            (Icon::PaintBurn, "Burn", "Darken"),
            (Icon::PaintReplace, "Replace", "Change the colour, keep the light and dark"),
            (Icon::PaintFill, "Fill", "Fill an area of one colour (G)"),
            (Icon::PaintPick, "Eyedropper", "Pick a colour (I)"),
            (Icon::PaintMovePicture, "Move picture", "Move, turn and scale a picture layer"),
        ],
    ),
    ("Project", Some(Tab::Project), &[(Icon::Stamp, "STAMP", "Lay the picture onto the model as you see it (Enter)")]),
    (
        "Rig",
        Some(Tab::Rig),
        &[
            (Icon::RigWeights, "Paint weights", "Brush how much the yellow bone moves each part"),
            (Icon::WeightAdd, "Add", "More of this bone"),
            (Icon::WeightSubtract, "Take away", "Less of this bone"),
            (Icon::WeightSet, "Set to", "Paint towards a set value"),
            (Icon::WeightSmooth, "Smooth", "Even the weights out"),
            (Icon::RigPose, "Pose bones", "Click a bone, then turn it"),
        ],
    ),
];

pub fn window(app: &mut App, ctx: &egui::Context) {
    if !app.help.open {
        return;
    }
    let th = app.themes.theme().clone();
    let tab = app.tab;
    let mut open = true;
    let top = ctx.available_rect().top();
    egui::Window::new("Help")
        .open(&mut open)
        .collapsible(false)
        .resizable(true)
        .default_size([520.0, 560.0])
        .pivot(egui::Align2::RIGHT_TOP)
        .default_pos(egui::pos2(ctx.screen_rect().right() - 12.0, top + 4.0))
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                for (p, label, help) in [(Page::Guide, "Guide", "A page-by-page guide to Cubify for new users"), (Page::Hotkeys, "Hotkeys", "Every key and mouse action"), (Page::Icons, "Icons", "What each button icon means"), (Page::Checks, "Checks & flags", "Every option, flag and warning for imported models, new archives, Replace in archive and the .dusk builder")] {
                    if theme::button(ui, &th, label, help, app.help.page == p, true).clicked() {
                        app.help.page = p;
                    }
                }
            });
            ui.add_space(4.0);
            if app.help.page == Page::Guide {
                guide_book(app, ui, &th);
                return;
            }
            egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| match app.help.page {
                Page::Hotkeys => {
                    for (title, only, rows) in HOTKEYS {
                        let open_now = only.is_none_or(|t| t == tab) || (*title == "Moving the view: editing tabs" && tab != Tab::View);
                        theme::section(ui, &th, title, "", open_now, |ui| {
                            egui::Grid::new(("help_keys", *title)).num_columns(2).spacing([14.0, 4.0]).striped(true).show(ui, |ui| {
                                for (k, what) in rows.iter() {
                                    if k.is_empty() {
                                        ui.label("");
                                        ui.colored_label(th.text_dim, *what);
                                    } else {
                                        ui.label(egui::RichText::new(*k).strong().color(th.accent));
                                        ui.label(*what);
                                    }
                                    ui.end_row();
                                }
                            });
                        });
                    }
                }
                Page::Guide => {}
                Page::Checks => {
                    ui.colored_label(th.text_dim, "What each option is for, and what each warning means and how to fix it.");
                    for (title, rows) in crate::newarc::HELP {
                        theme::section(ui, &th, title, "", true, |ui| {
                            egui::Grid::new(("help_checks", *title)).num_columns(2).spacing([14.0, 6.0]).striped(true).show(ui, |ui| {
                                for (what, means) in rows.iter() {
                                    ui.add(egui::Label::new(egui::RichText::new(*what).strong().color(th.accent)).wrap());
                                    ui.add(egui::Label::new(*means).wrap());
                                    ui.end_row();
                                }
                            });
                        });
                    }
                }
                Page::Icons => {
                    let side = icons::size(ui);
                    for (title, only, rows) in ICONS {
                        let open_now = only.is_none_or(|t| t == tab);
                        theme::section(ui, &th, title, "", open_now, |ui| {
                            egui::Grid::new(("help_icons", *title)).num_columns(3).spacing([10.0, 4.0]).striped(true).show(ui, |ui| {
                                for (ic, name, what) in rows.iter() {
                                    let (rect, _) = ui.allocate_exact_size(egui::vec2(side, side), egui::Sense::hover());
                                    icons::paint(ui, rect.min, side, *ic, true);
                                    ui.label(egui::RichText::new(*name).strong());
                                    ui.label(*what);
                                    ui.end_row();
                                }
                            });
                        });
                    }
                }
            });
        });
    if !open {
        app.help.open = false;
    }
}

fn guide_book(app: &mut App, ui: &mut egui::Ui, th: &theme::Theme) {
    let pages = guide::PAGES;
    let n = pages.len();
    let mut at = app.help.guide.min(n - 1);
    if ui.ui_contains_pointer() && !ui.ctx().wants_keyboard_input() {
        ui.input(|i| {
            if i.key_pressed(egui::Key::ArrowRight) || i.key_pressed(egui::Key::PageDown) {
                at = (at + 1).min(n - 1);
            }
            if i.key_pressed(egui::Key::ArrowLeft) || i.key_pressed(egui::Key::PageUp) {
                at = at.saturating_sub(1);
            }
            if i.key_pressed(egui::Key::Home) {
                at = 0;
            }
            if i.key_pressed(egui::Key::End) {
                at = n - 1;
            }
        });
    }
    let page = &pages[at];
    let mut go_tab = None;

    ui.horizontal(|ui| {
        if theme::button(ui, th, "Contents", "Every chapter and page of the guide", app.help.contents, true).clicked() {
            app.help.contents = !app.help.contents;
        }
        ui.colored_label(th.text_dim, page.chapter);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.colored_label(th.text_dim, format!("Page {} of {n}", at + 1));
        });
    });
    ui.add_space(4.0);

    let footer = 34.0;
    let body_h = (ui.available_height() - footer).max(120.0);
    if app.help.contents {
        egui::ScrollArea::vertical().id_salt("guide_contents").max_height(body_h).auto_shrink([false, false]).show(ui, |ui| {
            let mut chapter = "";
            for (k, p) in pages.iter().enumerate() {
                if p.chapter != chapter {
                    chapter = p.chapter;
                    ui.add_space(6.0);
                    ui.label(egui::RichText::new(chapter).strong().color(th.accent));
                }
                if ui.selectable_label(k == at, format!("   {}.  {}", k + 1, p.title)).clicked() {
                    at = k;
                    app.help.contents = false;
                }
            }
        });
    } else {
        let flip = ui.ctx().animate_value_with_time(ui.id().with("guide_flip"), at as f32, 0.2);
        let away = (flip - at as f32).abs().min(1.0);
        egui::ScrollArea::vertical().id_salt(("guide_page", at)).max_height(body_h).auto_shrink([false, false]).show(ui, |ui| {
            ui.horizontal_top(|ui| {
                ui.add_space(away * 40.0);
                ui.vertical(|ui| {
                    ui.set_opacity(1.0 - 0.85 * away);
                    egui::Frame::group(ui.style()).fill(th.field).inner_margin(egui::Margin::same(12)).show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        let side = icons::size(ui) * 2.0;
                        ui.horizontal(|ui| {
                            for ic in page.icons {
                                let (rect, _) = ui.allocate_exact_size(egui::vec2(side, side), egui::Sense::hover());
                                icons::paint(ui, rect.min, side, *ic, true);
                            }
                        });
                        ui.add_space(6.0);
                        ui.label(egui::RichText::new(page.title).heading().strong().color(th.field_text));
                    });
                    ui.add_space(8.0);
                    for block in page.body {
                        match block {
                            Block::Text(t) => {
                                ui.label(*t);
                            }
                            Block::Steps(steps) => {
                                for (k, st) in steps.iter().enumerate() {
                                    ui.label(format!("{}.  {}", k + 1, st));
                                    ui.add_space(2.0);
                                }
                            }
                            Block::Keys(rows) => {
                                egui::Grid::new(("guide_keys", at, rows.as_ptr() as usize)).num_columns(2).spacing([14.0, 4.0]).striped(true).show(ui, |ui| {
                                    for (k, what) in rows.iter() {
                                        ui.label(egui::RichText::new(*k).strong().color(th.accent));
                                        ui.label(*what);
                                        ui.end_row();
                                    }
                                });
                            }
                            Block::Tip(t) => {
                                egui::Frame::group(ui.style()).fill(th.tip).inner_margin(egui::Margin::same(8)).show(ui, |ui| {
                                    ui.set_width(ui.available_width());
                                    ui.colored_label(th.tip_text, format!("Tip: {t}"));
                                });
                            }
                        }
                        ui.add_space(8.0);
                    }
                    if let Some(t) = page.tab {
                        if theme::button(ui, th, &format!("Go to the {} tab", t.label()), "Switch to the tab this page is about", false, true).clicked() {
                            go_tab = Some(t);
                        }
                    }
                });
            });
        });
    }

    ui.separator();
    ui.horizontal(|ui| {
        if theme::button(ui, th, "◀ Back", "The page before (Left arrow)", false, at > 0).clicked() {
            at = at.saturating_sub(1);
        }
        let dot = 7.0;
        let gap = 4.0;
        let dots_w = n as f32 * (dot + gap);
        let spare = (ui.available_width() - dots_w - 90.0).max(0.0);
        ui.add_space(spare / 2.0);
        for k in 0..n {
            let (rect, resp) = ui.allocate_exact_size(egui::vec2(dot + gap, dot + 6.0), egui::Sense::click());
            let c = if k == at { th.accent } else if resp.hovered() { th.text } else { th.shadow };
            ui.painter().circle_filled(rect.center(), if k == at { dot / 2.0 + 1.0 } else { dot / 2.0 }, c);
            if resp.on_hover_text(pages[k].title).clicked() {
                at = k;
                app.help.contents = false;
            }
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if theme::button(ui, th, "Next ▶", "The next page (Right arrow)", false, at + 1 < n).clicked() {
                at = (at + 1).min(n - 1);
            }
        });
    });
    app.help.guide = at;
    if let Some(t) = go_tab {
        app.tab = t;
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_guide_is_a_full_book() {
        let pages = crate::guide::PAGES;
        assert!(pages.len() >= 15);
        for p in pages {
            assert!(!p.title.is_empty() && !p.chapter.is_empty() && !p.body.is_empty(), "{}", p.title);
        }
        let mut seen = std::collections::HashSet::new();
        for p in pages {
            assert!(seen.insert(p.title), "two pages called {}", p.title);
        }
    }

    #[test]
    fn every_tool_icon_is_explained() {
        let listed: Vec<super::Icon> = super::ICONS.iter().flat_map(|(_, _, r)| r.iter().map(|(i, _, _)| *i)).collect();
        for i in 0..crate::icons_list::COUNT {
            assert!(listed.iter().any(|l| *l as usize == i), "icon {i} has no line in the Help guide");
        }
    }
}
