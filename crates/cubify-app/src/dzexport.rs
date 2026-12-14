//! Stage placement files (.dzs / .dzr) as files of their own: export one (with your placement edits), or send it
//! to the .dusk as a single-file replacement inside its stage archive (the same way models are replaced).

use std::path::{Path, PathBuf};
use std::sync::Arc;

use cubify_formats::rarc;
use eframe::egui;
use serde_json::{json, Value};

use crate::App;

type Res = Result<Value, String>;

pub const COMMANDS: [&str; 3] = ["dz_files", "dz_export", "dz_to_dusk"];

/// One placement file that came out of an opened archive.
#[derive(Clone, Debug)]
pub struct DzFile {
    /// "R00_00.arc:room.dzr" style name, as Cubify shows it.
    pub name: String,
    pub archive: String,
    pub member: String,
    pub changed: bool,
    pub bytes: Arc<Vec<u8>>,
}

pub fn files(app: &App) -> Vec<DzFile> {
    let mut out = Vec::new();
    for dz in app.env.all_dz() {
        let Some((archive, member)) = dz.name.split_once(':') else { continue };
        if member.contains(':') || !app.archives.iter().any(|(n, _)| n == archive) {
            continue;
        }
        out.push(DzFile { name: dz.name.clone(), archive: archive.to_string(), member: member.to_string(), changed: dz.dirty, bytes: Arc::new(dz.d.clone()) });
    }
    out
}

fn find(app: &App, file: &str) -> Result<DzFile, String> {
    let all = files(app);
    let low = file.to_ascii_lowercase();
    let hits: Vec<&DzFile> = all.iter().filter(|f| f.name == file || f.name.to_ascii_lowercase().contains(&low)).collect();
    match hits.len() {
        1 => Ok(hits[0].clone()),
        0 => Err(format!("no placement file {file} (open: {})", all.iter().map(|f| f.name.as_str()).collect::<Vec<_>>().join(", "))),
        _ => Err(format!("{file} matches more than one: {}", hits.iter().map(|f| f.name.as_str()).collect::<Vec<_>>().join(", "))),
    }
}

/// The archive on disk the placement file came from.
fn archive_path(app: &App, archive: &str) -> Option<PathBuf> {
    app.files.iter().map(|f| f.path.clone()).find(|p| crate::file_name(p) == archive)
}

pub fn export(app: &App, file: &str, out: &Path) -> Result<String, String> {
    let f = find(app, file)?;
    std::fs::write(out, f.bytes.as_slice()).map_err(|e| format!("{}: {e}", out.display()))?;
    Ok(format!("Saved {} ({} bytes{})", out.display(), f.bytes.len(), if f.changed { ", with your placement edits" } else { ", unchanged" }))
}

pub fn dest_of(app: &App, f: &DzFile) -> Result<String, String> {
    let path = archive_path(app, &f.archive).ok_or_else(|| format!("can't find where {} was opened from", f.archive))?;
    let (_, arc) = app.archives.iter().find(|(n, _)| n == &f.archive).ok_or_else(|| format!("no archive {}", f.archive))?;
    Ok(crate::duskkind::inside_dest(crate::duskkind::Kind::Stages, &path, &rarc::root_name(arc), &f.member))
}

pub fn to_dusk(app: &mut App, file: &str) -> Result<String, String> {
    let f = find(app, file)?;
    let dest = dest_of(app, &f)?;
    app.dusk.project.files.retain(|e| e.dest != dest);
    app.dusk.project.files.push(crate::dusk::Entry::new(dest.clone(), crate::dusk::Source::Bytes(f.bytes.clone())));
    if !app.dusk.project.kinds.contains(&crate::duskkind::Kind::Stages) {
        app.dusk.project.kinds.push(crate::duskkind::Kind::Stages);
    }
    app.dusk.open = true;
    Ok(format!("{dest} added to the .dusk (only that file is swapped in game){}", if f.changed { "" } else { ". Note: it has no placement edits yet" }))
}

pub fn run(app: &mut App, cmd: &str, b: &Value) -> Res {
    let file = || b.get("file").and_then(|v| v.as_str()).ok_or("give \"file\" (part of a placement file's name, e.g. R00_00.arc or stage.dzs)");
    match cmd {
        "dz_files" => {
            let fs = files(app);
            Ok(json!({ "files": fs.iter().map(|f| json!({ "file": f.name, "archive": f.archive, "member": f.member, "changed": f.changed, "bytes": f.bytes.len(), "dusk_path": dest_of(app, f).ok() })).collect::<Vec<_>>() }))
        }
        "dz_export" => {
            let out = b.get("path").and_then(|v| v.as_str()).ok_or("give \"path\" to save the file to")?;
            Ok(json!({ "done": export(app, file()?, Path::new(out))? }))
        }
        "dz_to_dusk" => Ok(json!({ "done": to_dusk(app, file()?)? })),
        _ => Err(format!("unknown command {cmd}")),
    }
}

/// The Placements panel's "Placement files" section.
pub fn panel(app: &mut App, ui: &mut egui::Ui) {
    let fs = files(app);
    if fs.is_empty() {
        return;
    }
    let mut act: Option<(&str, String, String)> = None;
    egui::CollapsingHeader::new("Placement files (.dzs / .dzr)").id_salt("dzfiles").default_open(false).show(ui, |ui| {
        ui.weak("Your placement edits are in these files. Save the archive as usual, export a file on its own, or send it to your .dusk as a single-file replacement.");
        for f in &fs {
            ui.horizontal(|ui| {
                ui.label(&f.name);
                if f.changed {
                    ui.colored_label(egui::Color32::from_rgb(230, 180, 70), "changed");
                }
                if ui.small_button("Export…").on_hover_text("Save this file on its own, with your edits").clicked() {
                    act = Some(("export", f.name.clone(), f.member.rsplit('/').next().unwrap_or(&f.member).to_string()));
                }
                if ui.small_button("Send to .dusk").on_hover_text("Add it to your mod as a single-file replacement inside its stage archive").clicked() {
                    act = Some(("dusk", f.name.clone(), String::new()));
                }
            });
        }
    });
    let msg = match act {
        Some(("export", name, short)) => rfd::FileDialog::new().set_file_name(&short).save_file().map(|p| export(app, &name, &p)),
        Some(("dusk", name, _)) => Some(to_dusk(app, &name)),
        _ => None,
    };
    if let Some(m) = msg {
        app.say(m.unwrap_or_else(|e| e));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stage_files_go_inside_their_stage_archive() {
        let p = Path::new("/d/dump/files/res/Stage/F_SP103/R00_00.arc");
        assert_eq!(crate::duskkind::inside_dest(crate::duskkind::Kind::Stages, p, "room", "room.dzr"), "overlay/res/Stage/F_SP103/R00_00/room/room.dzr");
    }
}
