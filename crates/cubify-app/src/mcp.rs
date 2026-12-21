use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use serde_json::{json, Value};

const PROTOCOL: &str = "2025-06-18";
const KEY: &str = "cubify";

pub const TOOLS: &[(&str, &str)] = &[
    ("cubify", "Run any Cubify command: arguments = the command object, e.g. {\"cmd\": \"camera\", \"yaw\": 30}"),
    ("hello", "Check Cubify is running; its version and link folder"),
    ("open", "Open files or stage folders: {paths: [...]}"),
    ("close_all", "Close everything"),
    ("camera", "Set the camera: {target, yaw, pitch (degrees), distance} or {eye, look_at}; fly_speed? (W A S D speed, units a second)"),
    ("frame", "Point the camera at everything shown, or {model}"),
    ("set", "View settings: {ambient, shade, background}"),
    ("visible", "Show or hide models: {model, on}"),
    ("highlight", "Glow a model / material / shape: {model, material | shape, color}"),
    ("highlight_clear", "Remove every highlight"),
    ("snapshot", "One picture of the view {width, height, tags: [{pos, text}]} + a text report; the picture is returned as an image"),
    ("sheet", "One contact sheet of several views {views: [camera + label], cols, width, height}; returned as an image"),
    ("pick", "What is under pixel {x, y} of the last snapshot: model, shape, material, triangle, world position"),
    ("report", "The scene: models, bounds, triangles, materials {materials?}"),
    ("measure", "Distance between two points {a, b}"),
    ("tab", "Switch the editing tab: {name: View | Shape | Sculpt | UV | Paint | Project | Rig}"),
    ("edit", "Start editing a model (every editing tab shares it): {model}, or {stop: true}"),
    ("shape", "Shape tab: {select: All|None|Invert|Linked|Grow|Shrink, or select: {box [[x,y,z],[x,y,z]] | sphere {at, r} | area [[x,z]..] + y [lo,hi] | material | shape | triangles [..] | facing up/down/wall (min_dot) | facing_dir [x,y,z] | faces: true | all | none, mode: replace|add|remove}; move [dx,dy,dz]; rotate {axis, degrees, about?}; scale n | [x,y,z] | {by, about?}; set {x?, y?, z?}; tool: Extrude (faces, open edges or points)|Inset|Subdivide|Fill|Delete faces|Assign material (+ material: name in the model, from?: only faces now in these materials; moves faces, adds nothing)|..., undo, redo}. Answers with what is selected (points, faces, bounds, faces by shape)"),
    ("new_model", "Start building from nothing: a new empty model {name?} being edited in the Shape tab (one plain material). Then add_mesh / add_point, and shape {select, move, tool} to shape it"),
    ("add_mesh", "Add a mesh like Blender's Shift+A into the model being edited: {kind: plane | cube | circle | uv_sphere | cylinder | cone | torus, size? (width, game units; Link is 163 tall), segments?, at? [x,y,z] (default: the 3D cursor), shape? (which part / material)}. The new mesh is selected"),
    ("add_point", "Add a point {at [x,y,z] (default: the 3D cursor), add_to_selection? (true)}. Pick 3 or more and shape {tool: Fill} makes a face facing the camera. A point no face uses is dropped on save"),
    ("cursor", "The 3D cursor (where new meshes and points go): {set [x,y,z] | to_selection | selection_to_cursor | reset}. Answers with the cursor, the selection's centre and the model's counts"),
    ("view_axis", "Look straight from an axis, like the corner gizmo / numpad: {axis: x | -x | y (top) | -y | z (front) | -z}"),
    ("grid", "The floor grid and corner coordinates: {on?, coordinates?}; answers with the grid's spacing"),
    ("uv", "UV tab: {op: Unwrap | Project from view | Match neighbours (carry on the texture + vertex colour of the faces round the picked ones) | Mark seam | Clear seam | Seams from texture | Fit to square | ...}"),
    ("screen", "A picture of the WHOLE Cubify window, as the user sees it (panels, buttons, the view). Positions for mouse are in this picture's pixels. Answers with the 3D view's place in it"),
    ("mouse", "The mouse, exactly like the user's: {x, y (window pixels, from screen), action: click|double|down|up|move|drag (+ to [x,y], steps)|scroll (+ amount), button: left|right|middle, shift, ctrl, alt, screen: true for a picture afterwards}"),
    ("key", "Press a key like the user: {key (A, Z, F1, Escape, Enter, Delete, Tab, Space, ArrowUp, Num1 ...), ctrl, shift, alt, times, screen: true for a picture afterwards}"),
    ("type", "Type text into the focused box: {text, enter?: true, screen?: true}"),
    ("locate", "Where a world point is in the window: {world [x,y,z]} -> window pixel (for mouse)"),
    ("dump_folder", "The user's game dump folder (remembered): {path?} sets it (the folder with files/res, or res itself)"),
    ("find_in_dump", "Search the game dump in the background: {name? (part of an archive or model name), shape_of? (an imported model: closest proportions/size/joints)}; then {results: true} for the hits"),
    ("replace", "Replace in archive, for an imported model {model?}: arc (the game archive from the dump) + member? (the model in it) -> match; member alone switches to another model in the same archive (weights and animations are then redone); tune {move [x,y,z], turn [x,y,z] deg, scale n|[x,y,z], mirror, reset}; weights: true (the archive's skeleton + automatic weights); weights_answer: redo|keep (after moving weighted points); stress: bend|twist|spread|rest; pose_check: true; anims_from (an archive: animations that fit the skeleton); save_copy (path: the archive with only that model swapped); to_dusk: true (single-file replacement in the .dusk)"),
    ("col_files", "The collision files (.kcl) of the opened archives: triangle counts against the game's limit, and their surface types"),
    ("col_select", "Select collision triangles: {file?, box [[x,y,z],[x,y,z]] | sphere {at, r} | area [[x,z]..] + y [lo,hi] | at [x,y,z] (the one under/over it) | pixel {x,y} of the last snapshot | triangles [..] | type n|[..] | facing up|down|wall | all | none, touch: centre|all|any, mode: replace|add|remove}. Shown yellow with collision on"),
    ("col_delete", "Delete the selected collision triangles"),
    ("col_floor", "Lay new collision floor: {file, area [[x,z]..] or box [[x,z],[x,z]] (or the drawn area), type (surface type), y (flat) or follow: true | model name(s) (follow the drawn ground; cell (200), lift (0))}. The new floor is selected"),
    ("col_wall", "Collision walls along a path: {file, path [[x,z]..], bottom, top, type, closed?, face_away_from? [x,z]}"),
    ("col_type", "Set the selected collision triangles' surface type: {type}"),
    ("col_stand", "Can Link stand here? The game's own ground check at {points [[x,y,z]..]} and at every start/exit point of the stage (spawns: false to skip them)"),
    ("paint", "Paint tab: {texture?, tool, color [r,g,b,a], opacity, radius + uv [[u,v]...] on the flat texture, or radius_3d + world [[x,y,z]...] on the surface, new_layer, picture}"),
    ("sculpt", "Sculpt tab: {brush, world [[x,y,z]...] on the surface, radius, strength, invert, symmetry_x}"),
    ("import", "Open a model from another program as a .bmd: {path (.obj .ply .gltf .glb .dae), scale? (game units per file unit), up_z?, fit? (height in game units), vanilla? (a game .bmd or archive: match position / angle / size to it; rigged models get its skeleton), vanilla_model? (which model in that archive)}. Keeps the skeleton and weights; the TP checklist runs on it"),
    ("cull", "Backface Culling per material, like Blender's: {model, material? (number or name), backface?: true / false}; without backface it lists each material's setting. Off (both sides drawn) is Cubify's default"),
    ("collision", "The loaded collision (.kcl / .dzb) drawn see-through over the scene, like the web viewer's V.showCol: green = floor, blue = wall, red = ceiling. {show?: bool, alpha? (0..1, default 0.45)}"),
    ("check", "The TP Modding Checklist on a shown model: {model}. Lists problems that break the game (DRW1 order, materials twice under a joint, indirect table, unbound textures, cut-outs without alpha test, flat shading, textures stored twice) and what saving would fix"),
    ("help", "The Help drop-down for new users: {open: bool, page: guide | hotkeys | icons, guide_page: 1..}"),
    ("stand", "Stand an actor in the scene and lock it for editing: {model, at [x,y,z], yaw (deg), actor_camera: bool, big_view: bool, off: true}"),
    ("rig", "Rig tab: {auto, picked_only, import_skeleton: path, pose {joint, rot [deg]}, clear_pose, link_whole, link_autorig, joint}"),
    ("project", "Lay a picture onto the model as the camera sees it: {model?, picture (path), center [x,y] 0..1 of the view, size (part of view height), angle, aspect, opacity, flip_x, flip_y, max_angle, fade, padding, only_picked, protect_picked, stamp: true to stamp, width/height = the snapshot size used to line it up}. Each stamp becomes its own paint layer"),
    ("env", "Time, weather, room and lighting switches"),
    ("anim", "Animations: list, play, pause, frame"),
    ("place", "Stage placements: list, edit, add, delete"),
    ("dz_files", "The stage placement files (.dzs / .dzr) of the opened archives: which have edits, and where each goes in a .dusk"),
    ("dz_export", "Save one placement file on its own, with your placement edits: {file (part of its name, e.g. R00_00.arc or stage.dzs), path}"),
    ("dz_to_dusk", "Send one placement file to the .dusk as a single-file replacement inside its stage archive: {file}"),
    ("export", "Export models {path, model?} as OBJ / glTF / GLB / DAE / PLY / STL"),
    ("save", "Save edited archives"),
    ("log", "Cubify's recent messages"),
    ("build_help", "The model builder's commands"),
    ("material_import", "Copy a material, exactly as the game set it up, with its textures, from another model into a shown one: {model, from (shown model, .bmd, .arc or .arc:inner path), material, name?}"),
    ("piece_cut", "Cut a tree / bush / fern bunch out of a model as a reusable piece: {model (shown or file), at [x,y,z] on it, name, materials?, link? (30), whole_tree? (true: its loose leaves too), save? (.json path)}"),
    ("piece_save", "Save a piece to a file: {name, path (.json)}"),
    ("piece_load", "Load a piece from a file: {path}"),
    ("piece_list", "The pieces you have"),
    ("backdrop", "Layered hillside grown out from the edge of the shown ground (never reachable, no collision): {model, from (where the materials come from), flat (grass material), cliff (rock material), area [[x,z]..] (where to build; leave the sea out), cell? (1200), tiers? (3), tier_height? (1800), tier_width? (3500), wander? (0.45: how much tier lines wander), ridge? (4000: extra height behind the last tier), depth? (18000), sink? (60: tucked under the existing ground), uv? (1500), slope? (0.6), seed?, ground? [models], dry_run?}"),
    ("quads", "Flat cards by their corners, with a material copied from a game model (fog walls, far cards, silhouette strips): {model, from (shown model, .bmd, .arc or .arc:inner path), material, quads [[bottom-left, bottom-right, top-right, top-left] each [x,y,z]], repeat? [u, v] (texture repeats across / up, default [1,1]), color? [r,g,b,a] 0..1 (vertex colour, default white)}. The top of the picture is at the top edge"),
    ("scatter", "Place copies of a piece on the ground, every base corner on the ground, spots that would hang skipped: {model (copies go in), piece, points [[x,z]..] or area [[x,z]..] + spacing, count?, clump? [min,max,spread], yaw? [a,b], scale? [a,b], sink? (10), max_drop? (120), min_height?, max_height?, avoid? [[x,z,r]..], seed?, ground? [models], dry_run?}"),
    ("edge", "Along a ledge edge: a standing strip {model, path [[x,z]..], from, material, height? (1300), repeat? (3200), v? [top,bottom], sink? (60)} or pieces facing out over the drop {model, path, piece, spacing? (420), out? (60), scale?}"),
    ("float_check", "The no-floating check: lists and marks in red everything not touching the ground (trees judged by their trunk, ivy by its top): {models?, tolerance? (60), mark? (true), limit?}"),
    ("shadow_bake", "Bake soft shadow into a model's vertex colours (nooks, wall feet, under overhangs): {model, distance? (800), rays? (16), strength? (0.45), materials?, blockers? [other shown models that cast shade]}"),
];

pub fn base64(data: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for c in data.chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        out.push(T[(n >> 18) as usize & 63] as char);
        out.push(T[(n >> 12) as usize & 63] as char);
        out.push(if c.len() > 1 { T[(n >> 6) as usize & 63] as char } else { '=' });
        out.push(if c.len() > 2 { T[n as usize & 63] as char } else { '=' });
    }
    out
}

pub fn serve() {
    let link_dir = crate::link::folder();
    let stdin = std::io::stdin();
    let mut out = std::io::stdout();
    let mut n = 0u64;
    for line in stdin.lock().lines() {
        let Ok(line) = line else { break };
        if line.trim().is_empty() {
            continue;
        }
        let reply = match serde_json::from_str::<Value>(&line) {
            Ok(msg) => handle(&msg, &mut |cmd| {
                n += 1;
                call_cubify(&link_dir, &format!("mcp_{}_{:06}", std::process::id(), n), cmd)
            }),
            Err(e) => Some(json!({ "jsonrpc": "2.0", "id": null, "error": { "code": -32700, "message": format!("parse error: {e}") } })),
        };
        if let Some(r) = reply {
            let _ = writeln!(out, "{}", r);
            let _ = out.flush();
        }
    }
}

pub fn handle(msg: &Value, run: &mut dyn FnMut(&Value) -> Result<(Value, Vec<PathBuf>), String>) -> Option<Value> {
    let id = msg.get("id").cloned();
    let method = msg.get("method").and_then(|m| m.as_str()).unwrap_or("");
    let id = id?;
    let ok = |result: Value| Some(json!({ "jsonrpc": "2.0", "id": id, "result": result }));
    let fail = |code: i64, message: String| Some(json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message } }));
    match method {
        "initialize" => {
            let asked = msg.pointer("/params/protocolVersion").and_then(|v| v.as_str()).unwrap_or(PROTOCOL);
            ok(json!({
                "protocolVersion": asked,
                "capabilities": { "tools": { "listChanged": false } },
                "serverInfo": { "name": KEY, "title": "Cubify", "version": env!("CARGO_PKG_VERSION") },
                "instructions": "Cubify is a 3D viewer and modeller for game models. Start with `hello`, then `report`. `snapshot` returns a picture of the view; `pick` tells you what is under a pixel of it."
            }))
        }
        "ping" => ok(json!({})),
        "tools/list" => ok(json!({ "tools": TOOLS.iter().map(|(name, desc)| json!({
            "name": name,
            "description": desc,
            "inputSchema": { "type": "object", "additionalProperties": true }
        })).collect::<Vec<_>>() })),
        "tools/call" => {
            let name = msg.pointer("/params/name").and_then(|v| v.as_str()).unwrap_or("");
            let mut args = msg.pointer("/params/arguments").cloned().unwrap_or_else(|| json!({}));
            if !args.is_object() {
                args = json!({});
            }
            if let Some(o) = args.as_object_mut() {
                for v in o.values_mut() {
                    if let Value::String(t) = v {
                        let t = t.trim();
                        if t.starts_with(['[', '{']) || t == "true" || t == "false" || t.parse::<f64>().is_ok() {
                            if let Ok(p) = serde_json::from_str::<Value>(t) {
                                *v = p;
                            }
                        }
                    }
                }
            }
            if name != "cubify" {
                if !TOOLS.iter().any(|(t, _)| *t == name) && !name.starts_with("build_") {
                    return fail(-32602, format!("unknown tool: {name}"));
                }
                args["cmd"] = json!(name);
            }
            match run(&args) {
                Ok((answer, images)) => {
                    let mut content = vec![json!({ "type": "text", "text": serde_json::to_string_pretty(&answer).unwrap_or_default() })];
                    for p in images {
                        if let Ok(bytes) = std::fs::read(&p) {
                            content.push(json!({ "type": "image", "data": base64(&bytes), "mimeType": "image/png" }));
                        }
                    }
                    let is_error = answer.get("ok").and_then(|v| v.as_bool()) == Some(false);
                    ok(json!({ "content": content, "isError": is_error }))
                }
                Err(e) => ok(json!({ "content": [{ "type": "text", "text": e }], "isError": true })),
            }
        }
        _ => fail(-32601, format!("method not found: {method}")),
    }
}

fn call_cubify(dir: &Path, id: &str, cmd: &Value) -> Result<(Value, Vec<PathBuf>), String> {
    let (inbox, outbox) = (dir.join("in"), dir.join("out"));
    std::fs::create_dir_all(&inbox).map_err(|e| e.to_string())?;
    let answer = outbox.join(format!("{id}.json"));
    let tmp = inbox.join(format!("{id}.tmp"));
    let body = serde_json::to_string(cmd).unwrap_or_default();
    // (2026-12-20) the rename used to fail now and then with "used by another process" (os error 32): the call was
    // then never sent, came back as an error and had to be sent again by hand. Now it waits and tries again.
    crate::link::retry(|| std::fs::write(&tmp, &body)).map_err(|e| e.to_string())?;
    if let Err(e) = crate::link::retry(|| std::fs::rename(&tmp, inbox.join(format!("{id}.json")))) {
        let _ = std::fs::remove_file(&tmp);
        return Err(format!("couldn't send the request to Cubify (nothing was done, safe to send again): {e}"));
    }
    let start = Instant::now();
    let mut launched = false;
    let limit = Duration::from_secs(cmd.get("timeout").and_then(|t| t.as_u64()).unwrap_or(120).clamp(5, 900));
    loop {
        if let Ok(text) = std::fs::read_to_string(&answer) {
            if let Ok(v) = serde_json::from_str::<Value>(&text) {
                let _ = std::fs::remove_file(&answer);
                let images = v
                    .get("images")
                    .and_then(|i| i.as_array())
                    .map(|a| a.iter().filter_map(|x| x.as_str()).map(|n| outbox.join(n)).collect())
                    .unwrap_or_default();
                return Ok((v, images));
            }
        }
        if !launched && start.elapsed() > Duration::from_secs(3) && inbox.join(format!("{id}.json")).exists() {
            launched = true;
            if let Ok(exe) = std::env::current_exe() {
                let _ = std::process::Command::new(exe).spawn();
            }
        }
        if start.elapsed() > limit {
            let _ = std::fs::remove_file(inbox.join(format!("{id}.json")));
            return Err("Cubify didn't answer in time (is it open? it should start by itself)".into());
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

fn home() -> PathBuf {
    std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")).map(PathBuf::from).unwrap_or_default()
}

fn targets() -> Vec<(&'static str, PathBuf, Kind)> {
    let mut v = Vec::new();
    let codex_home = std::env::var_os("CODEX_HOME").map(PathBuf::from).unwrap_or_else(|| home().join(".codex"));
    if codex_home.is_dir() {
        v.push(("Codex", codex_home.join("config.toml"), Kind::CodexToml));
    }
    let claude_dir = if cfg!(target_os = "windows") {
        std::env::var_os("APPDATA").map(PathBuf::from).unwrap_or_else(|| home().join("AppData").join("Roaming")).join("Claude")
    } else if cfg!(target_os = "macos") {
        home().join("Library").join("Application Support").join("Claude")
    } else {
        home().join(".config").join("Claude")
    };
    if claude_dir.is_dir() {
        v.push(("Claude desktop app", claude_dir.join("claude_desktop_config.json"), Kind::ClaudeJson));
    }
    if cfg!(target_os = "windows") {
        let local = std::env::var_os("LOCALAPPDATA").map(PathBuf::from).unwrap_or_else(|| home().join("AppData").join("Local"));
        if let Ok(rd) = std::fs::read_dir(local.join("Claude-Data")) {
            let mut dirs: Vec<PathBuf> = rd
                .flatten()
                .filter(|e| e.file_name().to_string_lossy().to_lowercase().starts_with("claude_") && e.path().is_dir())
                .map(|e| e.path())
                .collect();
            dirs.sort();
            for d in dirs {
                v.push(("Claude desktop app", d.join("claude_desktop_config.json"), Kind::ClaudeJson));
            }
        }
    }
    let claude_code = home().join(".claude.json");
    if claude_code.is_file() {
        v.push(("Claude Code", claude_code, Kind::ClaudeJson));
    }
    v
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind {
    CodexToml,
    ClaudeJson,
}

pub fn codex_add(text: &str, exe: &str) -> Result<String, String> {
    if exe.contains('\'') {
        return Err("Cubify's path contains a ' which Codex's settings file can't hold here".into());
    }
    let mut out = codex_remove(text);
    if !out.is_empty() && !out.ends_with('\n') {
        out.push('\n');
    }
    if !out.is_empty() {
        out.push('\n');
    }
    out.push_str(&format!("[mcp_servers.{KEY}]\ncommand = '{exe}'\nargs = ['--mcp']\n"));
    Ok(out)
}

pub fn codex_remove(text: &str) -> String {
    let mut out = Vec::new();
    let mut skipping = false;
    for line in text.lines() {
        let t = line.trim();
        if t.starts_with('[') {
            let name = t.trim_start_matches('[').trim_end_matches(']').trim();
            skipping = name == format!("mcp_servers.{KEY}") || name.starts_with(&format!("mcp_servers.{KEY}."));
        }
        if !skipping {
            out.push(line);
        }
    }
    let mut s = out.join("\n");
    while s.ends_with("\n\n") {
        s.pop();
    }
    if !s.is_empty() && !s.ends_with('\n') {
        s.push('\n');
    }
    s
}

pub fn codex_has(text: &str) -> bool {
    text.lines().any(|l| l.trim().trim_start_matches('[').trim_end_matches(']').trim() == format!("mcp_servers.{KEY}"))
}

pub fn claude_add(text: &str, exe: &str) -> Result<String, String> {
    let mut v: Value = if text.trim().is_empty() { json!({}) } else { serde_json::from_str(text).map_err(|e| format!("its settings file isn't valid JSON ({e}); left alone"))? };
    let o = v.as_object_mut().ok_or("its settings file isn't a JSON object; left alone")?;
    let servers = o.entry("mcpServers").or_insert_with(|| json!({}));
    let s = servers.as_object_mut().ok_or("its mcpServers isn't a JSON object; left alone")?;
    s.insert(KEY.into(), json!({ "command": exe, "args": ["--mcp"] }));
    serde_json::to_string_pretty(&v).map_err(|e| e.to_string())
}

pub fn claude_remove(text: &str) -> Result<String, String> {
    let mut v: Value = serde_json::from_str(text).map_err(|e| format!("its settings file isn't valid JSON ({e}); left alone"))?;
    if let Some(s) = v.get_mut("mcpServers").and_then(|s| s.as_object_mut()) {
        s.remove(KEY);
    }
    serde_json::to_string_pretty(&v).map_err(|e| e.to_string())
}

pub fn claude_has(text: &str) -> bool {
    serde_json::from_str::<Value>(text).ok().and_then(|v| v.get("mcpServers").and_then(|s| s.get(KEY)).cloned()).is_some()
}

pub const ASK: &str = "Couldn't find the Claude desktop app's settings file on this PC. In the Claude app's settings, find Local MCP servers and click Edit config. Copy the path of the file it opens, then type: mcp install \"<that path>\"";

pub fn setup(action: &str, path: Option<&str>) -> Value {
    let exe = std::env::current_exe().map(|p| p.display().to_string()).unwrap_or_default();
    let found = match path {
        Some(p) => {
            let f = PathBuf::from(p.trim());
            if f.is_dir() || !f.parent().map(|d| d.is_dir()).unwrap_or(false) {
                return json!({ "ok": false, "apps": [], "note": format!("{} isn't a settings file in a folder that exists. {}", f.display(), ASK) });
            }
            let kind = if f.extension().map(|e| e.eq_ignore_ascii_case("toml")).unwrap_or(false) { Kind::CodexToml } else { Kind::ClaudeJson };
            vec![(if kind == Kind::CodexToml { "Codex" } else { "Claude desktop app" }, f, kind)]
        }
        None => targets(),
    };
    let desktop_found = found.iter().any(|(n, _, _)| *n == "Claude desktop app");
    if found.is_empty() {
        return json!({ "ok": false, "apps": [], "note": ASK });
    }
    let mut apps = Vec::new();
    for (name, file, kind) in found {
        let text = std::fs::read_to_string(&file).unwrap_or_default();
        let has = match kind {
            Kind::CodexToml => codex_has(&text),
            Kind::ClaudeJson => claude_has(&text),
        };
        let result: Result<&str, String> = match action {
            "status" => Ok(if has { "connected" } else { "not connected" }),
            "install" | "remove" => {
                let new = match (action, kind) {
                    ("install", Kind::CodexToml) => codex_add(&text, &exe),
                    ("install", Kind::ClaudeJson) => claude_add(&text, &exe),
                    (_, Kind::CodexToml) => Ok(codex_remove(&text)),
                    (_, Kind::ClaudeJson) => {
                        if text.trim().is_empty() {
                            Ok(String::new())
                        } else {
                            claude_remove(&text)
                        }
                    }
                };
                new.and_then(|new| {
                    if new == text {
                        return Ok(if action == "install" { "already connected" } else { "wasn't connected" });
                    }
                    if file.exists() {
                        let bak = file.with_extension(format!("{}.cubify-backup", file.extension().map(|e| e.to_string_lossy().into_owned()).unwrap_or_default()));
                        std::fs::copy(&file, &bak).map_err(|e| format!("couldn't back up its settings: {e}"))?;
                    }
                    if let Some(d) = file.parent() {
                        let _ = std::fs::create_dir_all(d);
                    }
                    std::fs::write(&file, new).map_err(|e| format!("couldn't write its settings: {e}"))?;
                    Ok(if action == "install" { "connected - restart it once" } else { "removed - restart it once" })
                })
            }
            _ => Err("use: mcp install | mcp remove | mcp status".into()),
        };
        apps.push(match result {
            Ok(s) => json!({ "app": name, "file": file.display().to_string(), "result": s }),
            Err(e) => json!({ "app": name, "file": file.display().to_string(), "error": e }),
        });
    }
    if desktop_found {
        json!({ "ok": true, "exe": exe, "apps": apps })
    } else {
        json!({ "ok": true, "exe": exe, "apps": apps, "note": ASK })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_matches_known_values() {
        assert_eq!(base64(b""), "");
        assert_eq!(base64(b"f"), "Zg==");
        assert_eq!(base64(b"fo"), "Zm8=");
        assert_eq!(base64(b"foo"), "Zm9v");
        assert_eq!(base64(b"foobar"), "Zm9vYmFy");
    }

    #[test]
    fn codex_toml_add_replace_remove() {
        let start = "model = \"gpt-5\"\n\n[mcp_servers.other]\ncommand = \"x\"\n";
        let a = codex_add(start, "C:\\Cubify\\cubify.exe").unwrap();
        assert!(codex_has(&a));
        assert!(a.contains("[mcp_servers.other]") && a.contains("model = \"gpt-5\""));
        assert!(a.contains("command = 'C:\\Cubify\\cubify.exe'"));
        let b = codex_add(&a, "/new/cubify").unwrap();
        assert_eq!(b.matches("[mcp_servers.cubify]").count(), 1);
        assert!(b.contains("/new/cubify") && !b.contains("C:\\Cubify"));
        let c = codex_remove(&b);
        assert!(!codex_has(&c));
        assert!(c.contains("[mcp_servers.other]") && c.contains("model = \"gpt-5\""));
        assert!(codex_add("", "x'y").is_err());
    }

    #[test]
    fn claude_json_add_remove_keeps_the_rest() {
        let start = r#"{"theme": "dark", "mcpServers": {"other": {"command": "x"}}}"#;
        let a = claude_add(start, "C:\\c\\cubify.exe").unwrap();
        assert!(claude_has(&a));
        let v: Value = serde_json::from_str(&a).unwrap();
        assert_eq!(v["theme"], "dark");
        assert_eq!(v["mcpServers"]["other"]["command"], "x");
        assert_eq!(v["mcpServers"]["cubify"]["args"][0], "--mcp");
        let b = claude_remove(&a).unwrap();
        assert!(!claude_has(&b));
        assert!(claude_add("not json", "x").is_err());
        assert!(claude_has(&claude_add("", "x").unwrap()));
    }

    #[test]
    fn json_rpc_flow() {
        let mut calls = Vec::new();
        let mut run = |cmd: &Value| {
            calls.push(cmd.clone());
            Ok((json!({ "ok": true, "result": { "app": "cubify" }, "images": [] }), Vec::new()))
        };
        let init = handle(&json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {"protocolVersion": "2025-06-18"}}), &mut run).unwrap();
        assert_eq!(init["result"]["serverInfo"]["name"], "cubify");
        assert!(handle(&json!({"jsonrpc": "2.0", "method": "notifications/initialized"}), &mut run).is_none());
        let list = handle(&json!({"jsonrpc": "2.0", "id": 2, "method": "tools/list"}), &mut run).unwrap();
        assert!(list["result"]["tools"].as_array().unwrap().iter().any(|t| t["name"] == "snapshot"));
        let call = handle(&json!({"jsonrpc": "2.0", "id": 3, "method": "tools/call", "params": {"name": "camera", "arguments": {"yaw": 30}}}), &mut run).unwrap();
        assert_eq!(call["result"]["isError"], false);
        let bad = handle(&json!({"jsonrpc": "2.0", "id": 4, "method": "tools/call", "params": {"name": "nope"}}), &mut run).unwrap();
        assert!(bad.get("error").is_some());
        let unknown = handle(&json!({"jsonrpc": "2.0", "id": 5, "method": "x/y"}), &mut run).unwrap();
        assert_eq!(unknown["error"]["code"], -32601);
        handle(&json!({"jsonrpc": "2.0", "id": 6, "method": "tools/call", "params": {"name": "camera", "arguments": {"yaw": "30", "eye": "[1, 2, 3]", "model": "al.bmd", "paths": "C:\\a b\\c"}}}), &mut run).unwrap();
        assert_eq!(calls.len(), 2);
        assert_eq!(calls[0]["cmd"], "camera");
        assert_eq!(calls[0]["yaw"], 30);
        assert_eq!(calls[1]["yaw"], 30);
        assert_eq!(calls[1]["eye"], json!([1, 2, 3]));
        assert_eq!(calls[1]["model"], "al.bmd");
        assert_eq!(calls[1]["paths"], "C:\\a b\\c");
    }
}
