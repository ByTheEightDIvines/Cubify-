<p align="center"><img src="crates/cubify-app/assets/icon/cubify_256.png" width="128" alt="Cubify"></p>

<h1 align="center">Cubify</h1>

<p align="center">A model viewer and editor for GameCube games, built for Twilight Princess and Dusklight modding.<br>
Windows, macOS and Linux.</p>

---

Cubify opens the game's own files (`.arc`, `.bmd`, `.bdl`, `.bti` and their animations), draws them the way the
game does, and lets you edit them and save them straight back into the game's formats. It also brings models in
from other programs, puts them where the game expects them, and packs everything into a Dusklight mod.

## Features

**View**
- Opens archives, models, textures and whole stage folders (drag them onto the window)
- Draws GameCube materials faithfully: TEV stages, texture matrices, indirect textures, fog, bloom
- Stage lighting with time of day and weather, animations (`.bck` `.btk` `.brk` `.btp` and more) and stage placements
- Stage collision (`.kcl` / `.plc`) with its surface types

**Edit**

| Tab | What it does |
|---|---|
| Shape | Vertex, edge and face editing: extrude, inset, bevel, loop cut, knife, bisect, merge, mirror, smooth and more. Exact selection (box, radius, material, part, facing) and exact move / turn / scale / set height. Fill closes a hole along its own edge |
| Sculpt | Clay-style brushes: draw, clay, inflate, smooth, flatten, scrape, crease, pinch, grab, snake hook, layer, mask |
| UV | Seams, unwrapping and packing, project from view. Match neighbours carries the surrounding texture and vertex colour over new faces |
| Paint | Layered texture painting: brush, erase, smudge, clone, blur, sharpen, dodge, burn, fill |
| Project | Stamp a picture onto the model exactly as the camera sees it |
| Rig | Skeletons, weight painting and posing |

**Collision editing** (View tab)
- Select collision by click, area, box, surface type or facing; delete it, lay floor (flat or following the drawn
  ground), add walls and set surface types
- **Can Link stand?** tests points and spawn points with the game's own ground check
- Collision you didn't touch is written back exactly, and files over the game's 16,384-triangle limit are refused

**Bring models in**
- Imports OBJ, PLY, glTF / GLB and Collada DAE and turns them into `.bmd`, keeping skeletons and weights
- Auto-fit to a height (Link is 163 units tall) or set the size and up axis yourself
- **Match vanilla model**: pick the game model you're replacing and yours is moved, turned and sized to sit exactly where it does. Rigged models also get the vanilla skeleton, so the game's animations fit
- **Replace in archive**: choose which `.arc` from your game dump you're replacing a model in, match, then fine-tune
  (move, turn, per-axis scale, mirror, reset to match). Cubify gives your model the archive's skeleton and automatic
  weights, checks the pose, tries stress poses and plays the animations from whichever `.arc` you pick (only ones
  that fit the skeleton). If you move weighted points afterwards it asks whether to redo their weights; weights you
  painted by hand are kept
- **Find in dump**: find a game archive by name or by your model's shape. Set the dump folder once and it's
  remembered
- Save as `.bmd`, as a copy of the archive with only your model swapped, or send it to a `.dusk` as a single-file
  replacement, with custom animations that take the names of the vanilla files they replace
- **Meshes, materials & textures**: names and assignments as in Blender (a mesh takes its Blender object's name),
  rename them, give each mesh a material and each material a texture, including pictures from your PC. Warns about
  Blender's `.001` names and anything that can't match Blender exactly
- **Lock to vanilla materials** (works like SuperBMD with a materials file in strict order): each mesh keeps its own
  material, a Blender material named like a vanilla one gets that vanilla material exactly, and they go in the
  vanilla order. On by default for Replace in archive and for new archives drawn by a vanilla actor's code; for your
  own actors it's an optional *Borrow vanilla materials*. Anything that doesn't line up with vanilla is flagged
- **Link material flag**: the material numbers Link's code uses on every outfit (Kmdl `al`, Zmdl `zl`, Mmdl `ml`,
  Bmdl `bl`, the hats, hands and wolf), shown in the Link auto-rigger with a warning for anything that would crash
- **Add to .dusk as a new archive**: say whose code loads it (your own actor or a vanilla actor's), where its
  animations come from (none, your own files, or a vanilla archive's) and which folder (`bmdr` or the warp-in
  `bmwr`); each choice has its checks. Save a **material map** (material, texture and file numbers) for your actor
  code. Every check only warns: Help → **Checks & flags** lists them all

**Build from nothing**
- **New model** and Blender's **Add Mesh** menu (Shift+A): plane, cube, circle, UV sphere, cylinder, cone, torus,
  added at the **3D cursor** (Shift+right-click places it)
- **Points** (Ctrl+right-click) and **Fill** (F) to make faces; **Extrude** (E) works on faces, open edges (a new
  strip) and points
- A **floor grid**, a **navigation gizmo** (click an axis to look from that side), **world coordinates** in the
  corner and an **Item** panel for exact positions
- All of it from an AI assistant too: `new_model`, `add_mesh`, `add_point`, `cursor`, `view_axis`, `grid`

**Ship it**
- **Model checklist**: every `.bmd` Cubify saves is checked for problems that crash, freeze or break the game (draw matrix order, repeated materials, indirect textures, unbound texture slots, missing alpha tests, flat shading, backfaced normals, duplicate textures, bounding boxes) and fixed before it's written
- **Dusklight mod builder**: what kind of mod you're making suggests a path for each file in the `.dusk`; change or
  clear it as you like. Add anything from your PC or open in Cubify (**Add from Cubify…**). Game files are replaced
  one file at a time, inside the game's own archive, and every file's place is checked against your dump before
  building. Whole archives are meant for adding **new** archives: one with a game archive's name gets a warning
- **Stage placements in a mod**: edit a stage's actors, objects, chests, spawn points and doors, then export the
  changed `.dzs` / `.dzr` on its own or send it to the `.dusk` as a single-file replacement
- **Game dump**: set your extracted game files once (top bar → **Game dump…**, or in the mod builder) and every
  file's place is checked against it
- Export to OBJ, glTF / GLB, DAE, PLY and STL

**Work with an AI assistant (optional)**
- `cubify --mcp` is an MCP server, so AI apps can look at the view, pick things, edit, sculpt, paint, edit collision,
  replace models in archives and save
- AI apps get the same control you have: pictures of the whole window plus the mouse and keyboard
- Open the console with Ctrl+Shift+F12 and type `mcp install` to connect Codex or the Claude apps on your computer. If it can't find the Claude app's settings file, click Edit config under Local MCP servers in the Claude app's settings and type `mcp install "<that file's path>"`

## Controls

Press **F1** in the app for the built-in guide (27 pages, a walkthrough for new users), every hotkey and an icon guide.

| | |
|---|---|
| Left-drag / right-drag / wheel | Orbit / pan / zoom |
| Numpad 1, 3, 7 (Ctrl for the opposite side) | Front, side and top views |
| Numpad 5 | Perspective / orthographic |
| Numpad 2 4 6 8 | Turn the view |
| Numpad . | Frame the selection |
| 1 / 2 / 3 | Select vertices / edges / faces |
| G / R / S | Move / rotate / scale |
| Ctrl+Z / Ctrl+Shift+Z | Undo / redo |

## Download

Get the latest version from the [**Releases**](https://github.com/ByTheEightDIvines/Cubify-/releases) page:

| System | File |
|---|---|
| Windows | `cubify.exe` |
| macOS | `Cubify-mac.zip` (unzip, then open **Cubify.app**) |
| Linux (x86_64) | `cubify-linux` (run `chmod +x cubify-linux` first) |

`SHA256SUMS.txt` lets you check the download. Every push to `main` is also built for all three systems: for the
newest build, open the **Actions** tab, pick the latest successful **build** run and download from its **Artifacts**.

On macOS the app isn't signed yet: right-click **Cubify.app** and choose **Open** the first time.

## Building from source

You need [Rust](https://rustup.rs) (stable).

```sh
cargo run --release -p cubify
```

On Linux, install the windowing and dialog libraries first (Debian / Ubuntu):

```sh
sudo apt-get install libxkbcommon-dev libwayland-dev libx11-dev libxrandr-dev libxi-dev \
  libxcursor-dev libgtk-3-dev libdbus-1-dev pkg-config
```

Run the tests with `cargo test --workspace`.

## Project layout

| Folder | |
|---|---|
| `crates/cubify-app` | The app |
| `crates/cubify-formats` | Readers and writers for the game's formats, the importers and the model checklist (no GUI, no GPU) |
| `crates/cubify-gx` | The GameCube graphics pipeline: materials to shaders |
| `crates/cubify-mesh` | Mesh editing |
| `crates/cubify-paint` | Texture painting |
| `tools` | Icon, app bundle and test scripts |

## License

Cubify is free software under the [GNU General Public License v3.0 or later](LICENSE). You can use, share and
change it; versions you share must stay under the same license, with their source code.

Cubify doesn't include any game files. You need your own copy of the game's files to open. Cubify isn't
affiliated with or endorsed by Nintendo.

## Credits and sources

Cubify was built by reading these projects and documents. No code was copied from them unless noted; where
Cubify follows how one of them works, the behaviour was rewritten from scratch in Rust.

**Reference**
- [zeldaret/tp](https://github.com/zeldaret/tp), the Twilight Princess decompilation: how the game draws its
  materials, lighting, fog, bloom, sky, weather, particles and stage placements, and the game's own tables
  (lighting, bloom) that Cubify reproduces
- [Dusklight](https://github.com/TwilitRealm/dusklight) by Twilit Realm (CC0): the `.dusk` mod format, how mod files
  replace game files and single files inside archives, and its renderer's texture filtering
- [SuperBMD](https://github.com/RenolY2/SuperBMD) (originally by [Sage-of-Mirrors](https://github.com/Sage-of-Mirrors/SuperBMD),
  continued by RenolY2 and others): the import workflow (rotating Blender's Z-up, bind-pose skins, skeleton roots,
  texture formats) and the file layouts the model checklist repairs
- [Dolphin](https://github.com/dolphin-emu/dolphin): GameCube graphics behaviour that Cubify matches (spot light
  attenuation, TEV output wrapping)
- [Blender](https://www.blender.org): the numpad view keys and many editing tool names follow Blender's, so
  they feel familiar
- The Model Shipping Checklist from the Dynamic Travelers / Hero of Legend mod projects: the rules behind the model
  checklist

**Libraries** (each under its own license; see `Cargo.lock` for the full list they bring in)

| Library | License |
|---|---|
| [egui / eframe](https://github.com/emilk/egui) | MIT or Apache-2.0 |
| [wgpu](https://github.com/gfx-rs/wgpu) | MIT or Apache-2.0 |
| [rfd](https://github.com/PolyMeilex/rfd) | MIT |
| [png](https://github.com/image-rs/image-png) | MIT or Apache-2.0 |
| [jpeg-decoder](https://github.com/image-rs/jpeg-decoder) | MIT or Apache-2.0 |
| [zip](https://github.com/zip-rs/zip2) | MIT |
| [serde_json](https://github.com/serde-rs/json) | MIT or Apache-2.0 |
| [x11-dl](https://github.com/AltF02/x11-rs) (Linux) | MIT |
| [winresource](https://github.com/BenjaminRi/winresource) (Windows icon, build time) | MIT |

**Fonts** (SIL Open Font License 1.1, license files in `crates/cubify-app/assets/fonts`)
- [DotGothic16](https://fonts.google.com/specimen/DotGothic16) by The DotGothic16 Project Authors (Fontworks)
- [Press Start 2P](https://fonts.google.com/specimen/Press+Start+2P) by The Press Start 2P Project Authors (CodeMan38)
