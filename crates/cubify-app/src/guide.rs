use crate::icons::Icon;
use crate::Tab;

pub enum Block {
    Text(&'static str),
    Steps(&'static [&'static str]),
    Keys(&'static [(&'static str, &'static str)]),
    Tip(&'static str),
}

pub struct Page {
    pub chapter: &'static str,
    pub title: &'static str,
    pub icons: &'static [Icon],
    pub tab: Option<Tab>,
    pub body: &'static [Block],
}

use Block::*;

pub const PAGES: &[Page] = &[
    Page {
        chapter: "Start here",
        title: "Welcome to Cubify",
        icons: &[Icon::TabView, Icon::TabShape, Icon::TabPaint, Icon::TabRig],
        tab: None,
        body: &[
            Text("Cubify opens the models, textures and stages of GameCube games (made for Twilight Princess and Dusklight), shows them the way the game draws them, and lets you change them and put them back in the game."),
            Text("This guide is a little book. Flip through it with the arrows at the bottom, the Left and Right keys, or jump to a chapter from Contents."),
            Steps(&["Open a file (next page).", "Look around in the View tab.", "Pick an editing tab along the top: Shape, Sculpt, UV, Paint, Project or Rig.", "Save it back for the game, or build a Dusklight mod."]),
            Tip("Press F1 any time to open or close Help. The Hotkeys and Icons pages list every key and button."),
        ],
    },
    Page {
        chapter: "Start here",
        title: "Opening files",
        icons: &[Icon::TabView],
        tab: Some(Tab::View),
        body: &[
            Text("Cubify reads the game's own files: archives (.arc, .szs), models (.bmd, .bdl), textures (.bti) and animations (.bck, .btk, .brk, .btp and more). It also opens models from other programs: OBJ, PLY, glTF / GLB and DAE."),
            Steps(&[
                "Click Open… at the top and pick one or more files, or drag them onto the window.",
                "For a whole map, use Open folder… on a stage folder (for example F_SP103): the stage and all its rooms load together with the stage's lighting.",
                "Close all clears everything when you want a fresh start.",
            ]),
            Tip("Open a model's animation archive too and its animations show up in the View tab, ready to play."),
        ],
    },
    Page {
        chapter: "Start here",
        title: "Moving around",
        icons: &[Icon::Rotate, Icon::Move],
        tab: None,
        body: &[
            Text("The mouse moves the camera in every tab."),
            Keys(&[
                ("Left-drag", "Orbit (in the View tab; right-drag in the editing tabs)"),
                ("Right- or middle-drag", "Pan"),
                ("Wheel", "Zoom"),
                ("Double-click", "Orbit round the point you clicked"),
                ("W A S D, Q / E", "Fly around a map (Shift = faster)"),
                ("F", "Frame everything"),
            ]),
            Text("The number pad works like Blender's:"),
            Keys(&[
                ("Numpad 1 / 3 / 7", "Front / side / top view (Ctrl = the opposite side)"),
                ("Numpad 5", "Perspective or flat (orthographic)"),
                ("Numpad 2 4 6 8", "Turn the view in steps"),
                ("Numpad .", "Frame what's selected"),
            ]),
            Tip("Ctrl+Space hides the side panels for a big view. On Windows, Num Lock must be on for the number pad."),
        ],
    },
    Page {
        chapter: "Start here",
        title: "The View tab",
        icons: &[Icon::TabView],
        tab: Some(Tab::View),
        body: &[
            Text("The right-hand panel of the View tab is where you look things over."),
            Keys(&[
                ("Picked", "Click any piece in the view to see its model, material and texture. Hide it, show only it, or frame it. Its Backface Culling box (like Blender's, per material) hides the material's back sides; off, both sides draw."),
                ("Time and weather", "Change the hour, the weather and the room's lighting, just like in the game."),
                ("Animations", "Play, pause and scrub through animations."),
                ("Placements", "The actors and objects a stage places: look at them, move them, copy or add new ones."),
                ("Save", "Write your changes back into the archives they came from."),
            ]),
            Tip("Screenshot… at the top saves the view as a PNG."),
        ],
    },
    Page {
        chapter: "Editing",
        title: "Starting to edit",
        icons: &[Icon::TabShape, Icon::Undo, Icon::Redo],
        tab: Some(Tab::Shape),
        body: &[
            Text("All the editing tabs work on the same model, so you can shape it, unwrap it, paint it and rig it without saving in between."),
            Steps(&[
                "Go to an editing tab (Shape, Sculpt, UV, Paint, Project or Rig).",
                "Click the model in the view, or pick its name in the right-hand panel.",
                "Edit away. Ctrl+Z undoes, Ctrl+Shift+Z (or Ctrl+Y) redoes.",
                "When you're done, Stop editing. Your changes stay in the view and wait in the View tab's Save section.",
            ]),
            Tip("In the editing tabs, right-drag orbits so that left-click is free for picking and painting."),
        ],
    },
    Page {
        chapter: "Editing",
        title: "Shape: selecting",
        icons: &[Icon::SelVertex, Icon::SelEdge, Icon::SelFace, Icon::PickBox, Icon::PickBrush],
        tab: Some(Tab::Shape),
        body: &[
            Text("Shape is for editing the mesh itself, point by point, like Blender's Edit Mode. First, pick what you want to change."),
            Keys(&[
                ("1 / 2 / 3", "Pick vertices / edges / faces"),
                ("Click", "Pick one (Shift adds, Ctrl removes)"),
                ("Drag on empty space", "Box select"),
                ("Brush", "Paint over points to pick them"),
                ("A / Alt+A / Ctrl+I", "All / nothing / invert"),
                ("L", "Add everything connected"),
                ("Ctrl + / Ctrl -", "Grow / shrink the selection"),
            ]),
            Tip("The Knife tool cuts the model along a line you drag across it."),
        ],
    },
    Page {
        chapter: "Editing",
        title: "Shape: tools",
        icons: &[Icon::Move, Icon::Rotate, Icon::Scale, Icon::Extrude, Icon::BevelEdges, Icon::LoopCut],
        tab: Some(Tab::Shape),
        body: &[
            Text("With something picked, change it:"),
            Keys(&[
                ("G / R / S", "Move / rotate / scale. Type X, Y or Z to lock to an axis; click or Enter keeps it, Esc cancels."),
                ("E", "Extrude: pull the faces out as a new part"),
                ("I", "Inset: a smaller copy of the faces inside them"),
                ("Ctrl+B", "Bevel edges (Ctrl+Shift+B for corners)"),
                ("Ctrl+R", "Loop cut"),
                ("M", "Merge points into one"),
                ("F", "Fill: make faces between points"),
                ("X", "Delete"),
            ]),
            Text("The panel has the rest: subdivide, dissolve, bisect, flip, smooth, flatten and mirror."),
            Tip("Proportional editing moves the points around the selection too, fading out with distance, for smooth changes."),
        ],
    },
    Page {
        chapter: "Editing",
        title: "Sculpt",
        icons: &[Icon::SculptDraw, Icon::SculptClay, Icon::SculptSmooth, Icon::SculptGrab, Icon::SculptMask],
        tab: Some(Tab::Sculpt),
        body: &[
            Text("Sculpt pushes and pulls the surface like clay. Pick a brush and drag over the model."),
            Keys(&[
                ("Left-drag", "Sculpt"),
                ("Ctrl (while sculpting)", "Do the opposite: dig in, shrink, take away"),
                ("Shift (while sculpting)", "Smooth"),
                ("[ / ] or Ctrl+wheel", "Brush size"),
                ("X C S G I P L K", "Draw, Clay, Smooth, Grab, Inflate, Pinch, Layer, Snake hook"),
                ("M", "Mask: protect parts from the other brushes"),
            ]),
            Tip("Turn on symmetry to sculpt both sides of a character at once."),
        ],
    },
    Page {
        chapter: "Editing",
        title: "UV",
        icons: &[Icon::UvUnwrap, Icon::UvPiece, Icon::UvFace, Icon::UvProjectView],
        tab: Some(Tab::Uv),
        body: &[
            Text("UVs decide which part of the texture lands on which part of the model. The UV tab shows the texture flat with the model's faces laid over it."),
            Steps(&[
                "Mark seams where the surface should be cut open (like the seams of a shirt).",
                "Unwrap (U) lays every piece flat and packs them onto the texture.",
                "Pick pieces or faces and move (G), rotate (R) or scale (S) them on the texture.",
            ]),
            Text("Project from view lays the faces out exactly as the camera sees them, handy for flat parts like signs and faces."),
            Tip("The stretch colours show where the texture would look squashed or pulled."),
        ],
    },
    Page {
        chapter: "Editing",
        title: "Paint",
        icons: &[Icon::PaintBrush, Icon::PaintErase, Icon::PaintSmudge, Icon::PaintClone, Icon::PaintFill],
        tab: Some(Tab::Paint),
        body: &[
            Text("Paint straight onto the model or onto the flat texture, in layers like an image editor."),
            Keys(&[
                ("Paint, Erase, Smudge", "The basics"),
                ("Clone", "Copy one part of the texture onto another"),
                ("Blur, Sharpen, Dodge, Burn", "Soften, crisp up, lighten, darken"),
                ("Fill", "Fill an area with a colour"),
                ("Layers", "Add, hide, reorder and blend layers; image layers hold pictures"),
            ]),
            Text("Save layers… keeps every layer in a .cubpaint file to carry on later. Export PNG… saves the flattened texture."),
            Tip("Textures in Twilight Princess must be powers of two in size (64, 128, 256 …). Smaller ½ and Bigger ×2 resize them safely."),
        ],
    },
    Page {
        chapter: "Editing",
        title: "Project",
        icons: &[Icon::Stamp, Icon::TabProject],
        tab: Some(Tab::Project),
        body: &[
            Text("Project lays a picture onto the model exactly as the camera sees it, like a sticker or a decal."),
            Steps(&[
                "Click the model, then Choose picture… (a PNG or JPG).",
                "Turn the camera to look at the spot, then drag the picture into place. Shift+wheel sizes it, Ctrl+wheel turns it.",
                "Press STAMP (or Enter). Each stamp becomes its own paint layer, so a bad one is easy to hide or delete.",
            ]),
            Tip("Faces that point away from the camera or are hidden don't get painted: turn the camera and stamp again."),
        ],
    },
    Page {
        chapter: "Editing",
        title: "Rig",
        icons: &[Icon::TabRig, Icon::RigWeights, Icon::RigPose],
        tab: Some(Tab::Rig),
        body: &[
            Text("Rigging is what makes a model bend with its skeleton when the game animates it."),
            Keys(&[
                ("Skeleton", "Import skeleton… takes the bones of another .bmd (for example Link's) so its animations fit your model."),
                ("Weights", "Automatic weights works out how much each bone moves each part, the way Blender does. Paint weights fixes them by hand."),
                ("Pose", "Pose bones lets you click a bone and turn it, to test the weights."),
            ]),
            Keys(&[
                ("Left-drag (Paint weights)", "Add weight for the yellow bone (Ctrl takes away)"),
                ("Alt+click", "Pick the bone under the mouse"),
            ]),
            Tip("Pose the arms and legs before you save: bad weights show up right away as stretched or folded parts."),
        ],
    },
    Page {
        chapter: "Bringing models in",
        title: "Importing from other programs",
        icons: &[Icon::TabView, Icon::Scale],
        tab: Some(Tab::View),
        body: &[
            Text("Made something in Blender or another program? Open the OBJ, PLY, glTF / GLB or DAE file like any other. Cubify turns it into a .bmd, keeps its skeleton and weights, and brings its textures along (resized to powers of two, 1024 at most)."),
            Text("The View tab gets an Imported models section for it:"),
            Keys(&[
                ("Size ×", "How many game units one unit of your file is (100 for a file made in metres)"),
                ("Auto-fit", "Scale it to a height. Link is 163 units tall; the Link button sets that."),
                ("Y up / Z up", "If it comes in lying down, switch this"),
            ]),
            Tip("The size controls lock once you edit the model in another tab. Size it first."),
        ],
    },
    Page {
        chapter: "Bringing models in",
        title: "Match a vanilla model",
        icons: &[Icon::Move, Icon::Rotate, Icon::RigPose],
        tab: Some(Tab::View),
        body: &[
            Text("A sword has to sit exactly in Link's hand, and a body has to fit Link's skeleton. Match vanilla model does that for you."),
            Steps(&[
                "In Imported models, click Match vanilla model…",
                "Pick the game model you're replacing: the .bmd, or the archive it's in from your game files (choose the model from the list if it holds several).",
                "Your model is moved, turned and sized to sit where the original does.",
                "Tick Show vanilla to see the original in the same place and compare.",
            ]),
            Text("Rigged models are matched by their bones and get the game's own skeleton (Use vanilla skeleton), so the game's animations fit. Static models are matched by their shape."),
            Tip("A shape that fits more than one way round (a flat blade) may land backwards: Try another angle flips through the next best fits. Undo match puts it back."),
        ],
    },
    Page {
        chapter: "Saving",
        title: "Saving for the game",
        icons: &[Icon::TabView],
        tab: Some(Tab::View),
        body: &[
            Keys(&[
                ("Save (View tab)", "Writes your edits back into the archives you opened, or Save as… to a new file"),
                ("Save .bmd… / Save .arc…", "For imported models: the model alone, or in a new archive ready for the game"),
                ("Export…", "Copies of the models as OBJ, glTF / GLB, DAE, PLY or STL for other programs"),
            ]),
            Text("Every .bmd Cubify saves goes through the model checklist first (next page)."),
            Tip("Keep a copy of the original game files somewhere safe before you overwrite anything."),
        ],
    },
    Page {
        chapter: "Saving",
        title: "The model checklist",
        icons: &[Icon::SelAll],
        tab: None,
        body: &[
            Text("A model can load fine in every viewer and still crash, freeze or look wrong in the game, because the game expects its tables laid out exactly the way Nintendo's tools wrote them. Cubify checks every .bmd it saves and fixes these before writing:"),
            Keys(&[
                ("Draw matrix order", "Wrong order gives stretched or wrong-bone skinning"),
                ("Repeated materials", "The same material listed twice freezes the game"),
                ("Indirect textures", "A short table makes the game read garbage"),
                ("Unbound texture slots", "Stages reading a texture that isn't there"),
                ("Alpha tests", "See-through textures that need one to draw right"),
                ("Flat shading", "Faces get smooth normals"),
                ("Backfaced normals", "Normals pointing away from their face light it from behind: turned to the front, or the triangles turned round"),
                ("Duplicate textures", "The same picture stored twice"),
                ("Bounding box", "Too small a box makes the model vanish from view"),
            ]),
            Text("The status line says what was fixed. Choices the original model made on purpose (hard edges on a game prop, for example) are left as they were."),
        ],
    },
    Page {
        chapter: "Sharing your mod",
        title: "Building a Dusklight mod",
        icons: &[Icon::TabView],
        tab: None,
        body: &[
            Text("Build .dusk… at the top opens the mod builder. A .dusk file is a Dusklight mod: drop it in Dusklight's mods folder and it's installed."),
            Steps(&[
                "Fill in the mod's ID (like com.yourname.my_mod), name, version, author and description, and add an icon if you like.",
                "Tick what kind of mod it is: models, maps, menus, fonts, text, particles, sound, HD textures, code or scripts.",
                "Add files…: each file gets a kind and goes to the right place in the mod by itself.",
                "Save .dusk… once nothing in red is left.",
            ]),
            Tip("Imported models have an Add to .dusk button that drops their archive straight in."),
        ],
    },
    Page {
        chapter: "Sharing your mod",
        title: "Replacing one file in an archive",
        icons: &[Icon::Stamp],
        tab: None,
        body: &[
            Text("You don't have to ship a whole archive to change one model in it. Dusklight can replace a single file inside a game archive, which keeps mods small and lets several mods change the same archive."),
            Steps(&[
                "Add the loose file (for example your al_pend.bmd) to the mod.",
                "Click Inside archive… next to it and pick the game archive it belongs to from your game files.",
                "Cubify finds the file of the same name inside and fills in the exact path.",
            ]),
            Tip("Only files the archive already has can be replaced. If the names don't match, Cubify lists the ones it has so you can rename yours."),
        ],
    },
    Page {
        chapter: "Extras",
        title: "Working with an AI assistant",
        icons: &[Icon::Help],
        tab: None,
        body: &[
            Text("Cubify can be driven by an AI assistant: it can look at the view, click things, edit, sculpt, paint and save, while you watch."),
            Steps(&[
                "Press Ctrl+Shift+F12 to open the console.",
                "Type mcp install to connect Codex or the Claude apps on your computer, then restart them once.",
                "Ask the assistant to work in Cubify.",
            ]),
            Text("If it says it can't find the Claude app's settings, open the Claude app's settings, find Local MCP servers and click Edit config. Copy that file's path and type mcp install followed by the path in quotes."),
            Text("Type help in the console for every command. mcp status shows what's connected and mcp remove takes it out again."),
        ],
    },
    Page {
        chapter: "Extras",
        title: "Handy to know",
        icons: &[Icon::Undo, Icon::Redo, Icon::Help],
        tab: None,
        body: &[
            Keys(&[
                ("F1", "Help, with this guide, every hotkey and every icon"),
                ("Ctrl+Space", "Big view"),
                ("Ctrl+Z / Ctrl+Shift+Z", "Undo / redo"),
                ("Esc", "Forget the picked piece, or cancel a move"),
            ]),
            Text("Hover over any button for a short note on what it does."),
            Tip("Cubify doesn't come with any game files: you need your own copy of the game's files to open."),
            Text("Have fun, and happy modding!"),
        ],
    },
];
