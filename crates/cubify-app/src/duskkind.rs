use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Kind {
    Models,
    Stages,
    Menus,
    Fonts,
    Text,
    Effects,
    Sound,
    HdTextures,
    Code,
    Scripts,
}

pub const ALL: [Kind; 10] = [Kind::Models, Kind::Stages, Kind::Menus, Kind::Fonts, Kind::Text, Kind::Effects, Kind::Sound, Kind::HdTextures, Kind::Code, Kind::Scripts];

pub const LUAU_RUNTIME: &str = "dev.twilitrealm.luau@1.0";

impl Kind {
    pub fn label(self) -> &'static str {
        match self {
            Kind::Models => "Models, items & characters",
            Kind::Stages => "Maps & stages",
            Kind::Menus => "Menus, HUD & icons",
            Kind::Fonts => "Fonts",
            Kind::Text => "Text & dialogue",
            Kind::Effects => "Particle effects",
            Kind::Sound => "Sound & music",
            Kind::HdTextures => "HD textures",
            Kind::Code => "Code (native mod)",
            Kind::Scripts => "Luau scripts",
        }
    }
    pub fn help(self) -> &'static str {
        match self {
            Kind::Models => "Replaces models and animations: whole archives in res/Object/, or single files inside one (overlay/res/Object/<archive>/…)",
            Kind::Stages => "Replaces map archives: overlay/res/Stage/<stage>/ (R00_00.arc, STG_00.arc…), or files inside them",
            Kind::Menus => "Replaces menu / HUD layouts and their pictures: archives in res/Layout/ or files inside them (timg/, scrn/)",
            Kind::Fonts => "Replaces fonts: res/Fontus/ archives or the .bfn files inside them",
            Kind::Text => "Replaces game text: res/Msgus/bmgres*.arc or the .bmg files inside them",
            Kind::Effects => "Replaces particle files: overlay/res/Particle/*.jpc",
            Kind::Sound => "Replaces music and sounds: overlay/Audiores/Stream/*.ast, Waves/*.aw, Seqs/, Z2Sound.baa",
            Kind::HdTextures => "HD texture replacements (tex1_… .png / .dds names, as Dolphin dumps them): textures/",
            Kind::Code => "A native code mod: lib/<platform>/mod.dll or mod.so",
            Kind::Scripts => "Luau scripts in res/ (adds the Luau runtime to mod.json)",
        }
    }
    pub fn inside_archives(self) -> bool {
        matches!(self, Kind::Models | Kind::Stages | Kind::Menus | Kind::Fonts | Kind::Text | Kind::Sound)
    }
    fn disc_folder(self) -> &'static str {
        match self {
            Kind::Models => "res/Object",
            Kind::Stages => "res/Stage",
            Kind::Menus => "res/Layout",
            Kind::Fonts => "res/Fontus",
            Kind::Text => "res/Msgus",
            Kind::Effects => "res/Particle",
            Kind::Sound => "Audiores",
            _ => "res",
        }
    }
}

pub const PICK_ARCHIVE: &str = "<pick the archive>";

fn ext(name: &str) -> String {
    name.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase()).unwrap_or_default()
}

fn is_archive(name: &str) -> bool {
    matches!(ext(name).as_str(), "arc" | "szs" | "rarc")
}

fn archive_member(name: &str) -> bool {
    matches!(
        ext(name).as_str(),
        "bmd" | "bdl" | "bck" | "btk" | "brk" | "bpk" | "btp" | "bva" | "bla" | "blk" | "bxa" | "bti" | "blo" | "bfn" | "bmg" | "dzs" | "dzr" | "kcl" | "plc" | "pab" | "bas" | "bcks" | "stb" | "bmt"
    )
}

fn member_folder(name: &str) -> &'static str {
    match ext(name).as_str() {
        "bmd" => "bmdr",
        "bdl" => "bdlm",
        "bck" => "bck",
        "btk" => "btk",
        "brk" => "brk",
        "bpk" => "bpk",
        "btp" => "btp",
        "bva" => "bva",
        "bti" => "timg",
        "blo" => "scrn",
        "dzs" | "dzr" => "dzb",
        "kcl" | "plc" => "dzb",
        _ => "",
    }
}

fn is_stage_arc(low: &str) -> bool {
    low == "stg_00.arc" || (low.len() == 10 && low.starts_with('r') && low.ends_with("_00.arc"))
}

pub fn guess(name: &str) -> Option<Kind> {
    let low = name.to_ascii_lowercase();
    Some(match ext(&low).as_str() {
        "dll" | "so" | "dylib" => Kind::Code,
        "luau" | "lua" => Kind::Scripts,
        "png" | "dds" => Kind::HdTextures,
        "ast" | "aw" | "baa" => Kind::Sound,
        "jpc" => Kind::Effects,
        "bfn" => Kind::Fonts,
        "bmg" => Kind::Text,
        "blo" => Kind::Menus,
        "dzs" | "dzr" | "kcl" | "plc" => Kind::Stages,
        "arc" | "szs" | "rarc" if is_stage_arc(&low) => Kind::Stages,
        "arc" | "szs" | "rarc" if low.starts_with("bmgres") => Kind::Text,
        "arc" | "szs" | "rarc" if low.contains("seq") || low.starts_with("z2") => Kind::Sound,
        _ if is_archive(&low) || archive_member(&low) => Kind::Models,
        _ => return None,
    })
}

pub fn pick(name: &str, ticked: &[Kind]) -> Option<Kind> {
    let g = guess(name);
    if let Some(g) = g.filter(|g| ticked.contains(g)) {
        return Some(g);
    }
    let fits = |k: Kind| match k {
        Kind::Code => matches!(ext(name).as_str(), "dll" | "so" | "dylib"),
        Kind::Scripts => true,
        Kind::HdTextures => matches!(ext(name).as_str(), "png" | "dds"),
        Kind::Effects => ext(name) == "jpc",
        k => is_archive(name) || (k.inside_archives() && archive_member(name)) || (k == Kind::Sound && matches!(ext(name).as_str(), "ast" | "aw" | "baa")),
    };
    ticked.iter().copied().find(|&k| fits(k)).or(g)
}

pub fn dest(kind: Kind, path: &Path) -> String {
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let low = name.to_ascii_lowercase();
    if is_archive(&low) || matches!(kind, Kind::Effects | Kind::Sound) {
        if let Some(d) = disc_path(path) {
            return format!("overlay/{d}");
        }
    }
    match kind {
        Kind::Code => match ext(&low).as_str() {
            "dll" => "lib/windows-amd64/mod.dll".into(),
            "dylib" => "lib/macos-arm64/mod.so".into(),
            _ => "lib/linux-x86_64/mod.so".into(),
        },
        Kind::Scripts => format!("res/{name}"),
        Kind::HdTextures => format!("textures/{name}"),
        Kind::Effects => format!("overlay/res/Particle/{name}"),
        Kind::Sound => match ext(&low).as_str() {
            "ast" => format!("overlay/Audiores/Stream/{name}"),
            "aw" => format!("overlay/Audiores/Waves/{name}"),
            "baa" => format!("overlay/Audiores/{name}"),
            _ if is_archive(&low) && low.contains("seq") => format!("overlay/Audiores/Seqs/{name}"),
            _ if is_archive(&low) => format!("overlay/Audiores/{name}"),
            _ => inside(kind, &name),
        },
        Kind::Stages if is_archive(&low) => {
            let stage = path.parent().and_then(|d| d.file_name()).map(|d| d.to_string_lossy().into_owned()).filter(|d| {
                let b = d.as_bytes();
                b.len() > 2 && b[0].is_ascii_alphabetic() && b[1] == b'_'
            });
            format!("overlay/res/Stage/{}/{name}", stage.unwrap_or_else(|| "<stage folder>".into()))
        }
        k if is_archive(&low) => format!("overlay/{}/{name}", k.disc_folder()),
        k => inside(k, &name),
    }
}

fn inside(kind: Kind, name: &str) -> String {
    let folder = member_folder(name);
    let folder = if folder.is_empty() { String::new() } else { format!("{folder}/") };
    format!("overlay/{}/{PICK_ARCHIVE}/{folder}{name}", kind.disc_folder())
}

pub fn disc_path(path: &Path) -> Option<String> {
    let parts: Vec<String> = path.iter().map(|p| p.to_string_lossy().into_owned()).collect();
    let i = parts.iter().rposition(|p| p.eq_ignore_ascii_case("res") || p.eq_ignore_ascii_case("audiores"))?;
    if i + 1 >= parts.len() {
        return None;
    }
    let top = i == 0 || parts[i - 1].eq_ignore_ascii_case("files") || parts[i].eq_ignore_ascii_case("audiores");
    if !top && !parts.get(i + 1).is_some_and(|n| ["object", "stage", "layout", "fontus", "msgus", "particle"].contains(&n.to_ascii_lowercase().as_str())) {
        return None;
    }
    Some(parts[i..].join("/"))
}

pub fn inside_dest(kind: Kind, arc_path: &Path, root: &str, member: &str) -> String {
    let name = arc_path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let disc = disc_path(arc_path).unwrap_or_else(|| match kind {
        Kind::Stages => {
            let stage = arc_path.parent().and_then(|d| d.file_name()).map(|d| d.to_string_lossy().into_owned()).unwrap_or_else(|| "<stage folder>".into());
            format!("res/Stage/{stage}/{name}")
        }
        k => format!("{}/{name}", k.disc_folder()),
    });
    let stem = disc.rsplit_once('.').map(|(s, _)| s.to_string()).unwrap_or(disc);
    format!("overlay/{stem}/{root}/{member}")
}

pub fn find_member<'a>(names: &'a [String], file: &str) -> Option<&'a String> {
    let low = file.to_ascii_lowercase();
    names.iter().find(|n| n.rsplit('/').next().unwrap_or(n).eq_ignore_ascii_case(&low))
}

pub fn of_dest(dest: &str) -> Option<Kind> {
    let low = dest.to_ascii_lowercase();
    let parts: Vec<&str> = low.split('/').collect();
    Some(match parts.as_slice() {
        ["lib", ..] => Kind::Code,
        ["textures", ..] => Kind::HdTextures,
        ["res", ..] if low.ends_with(".luau") || low.ends_with(".lua") => Kind::Scripts,
        ["overlay", "audiores", ..] => Kind::Sound,
        ["overlay", "res", "object", ..] => Kind::Models,
        ["overlay", "res", "stage", ..] => Kind::Stages,
        ["overlay", "res", "layout", ..] => Kind::Menus,
        ["overlay", "res", "fontus", ..] => Kind::Fonts,
        ["overlay", "res", "msgus", ..] => Kind::Text,
        ["overlay", "res", "particle", ..] => Kind::Effects,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn destinations_match_the_users_working_mods() {
        let dump = Path::new("/d/New Modding/Rom Dump/files/res/Object/AlAnm.arc");
        assert_eq!(inside_dest(Kind::Models, dump, "archive", "bmdr/al_pend.bmd"), "overlay/res/Object/AlAnm/archive/bmdr/al_pend.bmd");
        let title = Path::new("/x/Title.arc");
        assert_eq!(inside_dest(Kind::Models, title, "title", "bmdr/titlelogo_r.bmd"), "overlay/res/Object/Title/title/bmdr/titlelogo_r.bmd");
        assert_eq!(inside_dest(Kind::Menus, Path::new("/x/main2D.arc"), "main2d", "timg/a.bti"), "overlay/res/Layout/main2D/main2d/timg/a.bti");
        assert_eq!(inside_dest(Kind::Fonts, Path::new("/x/fontres.arc"), "fontres", "rodan_b_24_22.bfn"), "overlay/res/Fontus/fontres/fontres/rodan_b_24_22.bfn");
        assert_eq!(dest(Kind::Sound, Path::new("/m/horse_ocarina.ast")), "overlay/Audiores/Stream/horse_ocarina.ast");
        assert_eq!(dest(Kind::Stages, Path::new("/m/F_SP102/R00_00.arc")), "overlay/res/Stage/F_SP102/R00_00.arc");
        assert_eq!(dest(Kind::HdTextures, Path::new("/m/tex1_128x32_0827d34ec0568cb8_14.png")), "textures/tex1_128x32_0827d34ec0568cb8_14.png");
        assert_eq!(dest(Kind::Code, Path::new("/m/mod.dll")), "lib/windows-amd64/mod.dll");
        assert_eq!(dest(Kind::Scripts, Path::new("/m/main.luau")), "res/main.luau");
        assert_eq!(dest(Kind::Models, Path::new("/m/PsrTent.arc")), "overlay/res/Object/PsrTent.arc");
        assert_eq!(dest(Kind::Menus, Path::new("/m/main2D.arc")), "overlay/res/Layout/main2D.arc");
        assert_eq!(dest(Kind::Text, Path::new("/m/bmgres.arc")), "overlay/res/Msgus/bmgres.arc");
        assert_eq!(dest(Kind::Models, Path::new("C:/u/New Modding/Rom Dump/files/res/Layout/main2D.arc")), "overlay/res/Layout/main2D.arc");
        assert_eq!(dest(Kind::Models, Path::new("/m/al.bmd")), format!("overlay/res/Object/{PICK_ARCHIVE}/bmdr/al.bmd"));
        assert_eq!(disc_path(Path::new("/proj/res/main.luau")), None);
    }

    #[test]
    fn kinds() {
        assert_eq!(guess("R00_00.arc"), Some(Kind::Stages));
        assert_eq!(guess("Kmdl.arc"), Some(Kind::Models));
        assert_eq!(guess("x.ast"), Some(Kind::Sound));
        assert_eq!(guess("readme.txt"), None);
        assert_eq!(pick("Kmdl.arc", &[Kind::Menus]), Some(Kind::Menus));
        assert_eq!(pick("a.png", &[Kind::Models, Kind::HdTextures]), Some(Kind::HdTextures));
        for d in ["overlay/res/Object/AlAnm/archive/bmdr/al_pend.bmd", "overlay/Audiores/Stream/a.ast", "textures/t.png", "lib/windows-amd64/mod.dll"] {
            assert!(of_dest(d).is_some(), "{d}");
        }
        assert_eq!(of_dest("res/main.luau"), Some(Kind::Scripts));
        let names = vec!["bmdr/al.bmd".to_string(), "bck/wait.bck".to_string()];
        assert_eq!(find_member(&names, "AL.bmd").map(|s| s.as_str()), Some("bmdr/al.bmd"));
    }
}
