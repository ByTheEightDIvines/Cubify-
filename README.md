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

**Edit**

| Tab | What it does |
|---|---|
| Shape | Vertex, edge and face editing: extrude, inset, bevel, loop cut, knife, bisect, merge, mirror, smooth and more |
| Sculpt | Clay-style brushes: draw, clay, inflate, smooth, flatten, scrape, crease, pinch, grab, snake hook, layer, mask |
| UV | Seams, unwrapping and packing, project from view |
| Paint | Layered texture painting: brush, erase, smudge, clone, blur, sharpen, dodge, burn, fill |
| Project | Stamp a picture onto the model exactly as the camera sees it |
| Rig | Skeletons, weight painting and posing |

**Bring models in**
- Imports OBJ, PLY, glTF / GLB and Collada DAE and turns them into `.bmd`, keeping skeletons and weights
- Auto-fit to a height (Link is 163 units tall) or set the size and up axis yourself
- **Match vanilla model**: pick the game model you're replacing and yours is moved, turned and sized to sit exactly where it does. Rigged models also get the vanilla skeleton, so the game's animations fit
- Save as `.bmd`, as a ready-made `.arc`, or add straight to a `.dusk`

**Ship it**
- **Model checklist**: every `.bmd` Cubify saves is checked for problems that crash, freeze or break the game (draw matrix order, repeated materials, indirect textures, unbound texture slots, missing alpha tests, flat shading, backfaced normals, duplicate textures, bounding boxes) and fixed before it's written
- **Dusklight mod builder**: tick what kind of mod you're making and each file goes to the right place in the `.dusk`. Replace whole archives, or just one file inside one
- Export to OBJ, glTF / GLB, DAE, PLY and STL

**Work with an AI assistant (optional)**
- `cubify --mcp` is an MCP server, so AI apps can look at the view, pick things, edit, sculpt, paint and save
- Open the console with Ctrl+Shift+F12 and type `mcp install` to connect Codex or the Claude apps on your computer. If it can't find the Claude app's settings file, click Edit config under Local MCP servers in the Claude app's settings and type `mcp install "<that file's path>"`

## Controls

Press **F1** in the app for the built-in guide (a page-by-page walkthrough for new users), every hotkey and an icon guide.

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

Every push to `main` is built for all three systems. Open the **Actions** tab, pick the latest successful
**build** run and download the file for your system from its **Artifacts**.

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
