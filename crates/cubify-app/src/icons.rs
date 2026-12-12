use eframe::egui;

pub use crate::icons_list::Icon;
use crate::icons_list::COUNT;

const ATLAS: &[u8] = include_bytes!("../assets/icons/icons.png");

fn atlas(ctx: &egui::Context) -> Option<egui::TextureHandle> {
    let id = egui::Id::new("cubify_icon_atlas");
    if let Some(t) = ctx.data(|d| d.get_temp::<egui::TextureHandle>(id)) {
        return Some(t);
    }
    let img = crate::themewin::decode_png(ATLAS).ok()?;
    let tex = ctx.load_texture("cubify_icons", img, egui::TextureOptions::NEAREST);
    ctx.data_mut(|d| d.insert_temp(id, tex.clone()));
    Some(tex)
}

pub fn size(ui: &egui::Ui) -> f32 {
    let ppp = ui.ctx().pixels_per_point();
    let h = ui.text_style_height(&egui::TextStyle::Button);
    let scale = (h * ppp / 16.0).round().max(1.0);
    16.0 * scale / ppp
}

pub fn paint(ui: &egui::Ui, at: egui::Pos2, side: f32, icon: Icon, enabled: bool) {
    let Some(tex) = atlas(ui.ctx()) else { return };
    let ppp = ui.ctx().pixels_per_point();
    let snap = |v: f32| (v * ppp).round() / ppp;
    let rect = egui::Rect::from_min_size(egui::pos2(snap(at.x), snap(at.y)), egui::vec2(side, side));
    let i = icon as usize as f32;
    let n = COUNT as f32;
    let uv = egui::Rect::from_min_max(egui::pos2(i / n, 0.0), egui::pos2((i + 1.0) / n, 1.0));
    let tint = if enabled { egui::Color32::WHITE } else { egui::Color32::from_white_alpha(110) };
    ui.painter().image(tex.id(), rect, uv, tint);
}

#[cfg(test)]
mod tests {
    #[test]
    fn atlas_matches_the_list() {
        let img = crate::themewin::decode_png(super::ATLAS).unwrap();
        assert_eq!(img.size, [16 * super::COUNT, 16], "run tools/icons.py again: icons.png and icons_list.rs differ");
    }
}
