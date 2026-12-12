Game viewer (2026-12-02). Open viewer.html in Chrome or Edge. Open or drag in game files: .arc archives (stage
STG_00.arc + room R??_00.arc, object archives), .bmd/.bdl models, .bti, .btk/.brk/.btp/.bck animations, or a whole
stage folder. Load a stage's STG_00.arc with its rooms (rooms use the stage's shared textures and its lighting).
All of it follows the zeldaret/tp decomp:
- Materials: TEV stages, textures per texmap with their texgens and texture matrices (all J3D texmtx modes, incl.
  the field's projected cloud shadow), wrap modes, colour channels lit by the GX lights (ambient + masked lights,
  diffuse, distance attenuation), swap tables, indirect textures (tested on Faron Field's river and the fishing pond), alpha compare,
  blend, z mode, culling, GX fog.
- Stage lighting (d_kankyo.cpp): Env/Col/PAL/VRB tables by room (EVLY layer table), weather pattern and time of day
  (the game's light schedule, palette blend); room models get the room ambient BG0-3 (model.bmd..model5),
  other models the actor ambient; sun and moon lights (positions from the time), the room's light vectors (LGT);
  palette fog (perspective linear); sky colours on the vrbox models; cloud shadow density on MA00/01/04/16.
  Screen-copy materials (water refraction, fbtex_dummy) get a copy of the scene drawn so far; MA02/MA10 screen
  projection as dKy_bg_MAxx_proc.
- Room material rules by name (dKy_bg_MAxx_proc, daBg_c::draw): each material's own fog type (MA09 water fogs to
  white, MA03/17/19/20 to black, file type 7 becomes plain), water shine colour, muddy water (MA06), thunder flash
  (MA07), MA11/13/14/16/20 colours, the Rainbow's fade by time, distance and view direction, the fishing pond's
  season (tree lights/ambient on MA05, cliff/grass tints). Needs the stage name (set from the folder when loading a
  stage folder, or type it in the Stage panel), Pond season and Twilight are in the Stage panel too.
- Draw order follows the game's lists (m_Do_graphic.cpp): sky, room opaque, actor opaque, room see-through
  (unsorted, J3D entry order), actor see-through (farthest first), then the late list (MA02/MA10/MA19 room models)
  after the screen copy, so screen-copy water sees everything else.
- Added 2026-12-02 (all from the decomp; Stage panel switches: Actor light, Sun/moon/stars, Bloom, Moon day, Rain,
  Snow; Twilight now switches to layer 14):
  - Actor light 0 (d_kankyo.cpp settingTevStruct_plightcol_plus): outdoors a light 500 in front of the actor along
    the camera's view, +40 up, palette light 0 x 1/6, no falloff; else the nearest point light within 1000 + its
    power: stage/room LGHT (power x 200) and the fire actors' own (dKy_plight_set: Cldst00/01, TCdlst, ktFire,
    fireWd/fireWd2, candlL2, poCandl, tmFire: (188,102,66) pow 500; bonbori, Obj_mak: (175,93,0)). The flame
    height per fire actor is an estimate (the game takes it from the model's joints). Indoors with none: off.
  - Sun model (d_a_vrbox2.cpp): vrbox_sun 8000 toward the sun, facing the eye, the time's colours and sunset layer,
    only with STAG arg0 set, 05:10-19:00, no heavy rain. Moon (dKyr_drawSun): F_moon + F_moon_A + phase mask by
    weekday (Moon day; 4 = new moon), 8000 half-size, + additive ball32_i4 glow x2.3. Stars (dKyr_drawStar): 13
    constellation + the spiral, 500 on F_SP121/122/128 else 1200, by time; hidden near the moon. Needs Always.arc
    loaded (ball32_i4, snow_tex).
  - Bloom (m_Do_graphic.cpp bloom_c::draw2, Dusklight's PC bloom): threshold, 8-tap blur pyramid down to 1/64, added
    back up, blended SOFT (screen-like) or CLEAR (additive); settings per palette bloom_tbl_id (the 44 rows of
    d_kankyo_data.cpp), blended like the colours; the mono (grey) pass for the twilight rows.
  - Rain / snow (d_kankyo_rain.cpp): a still frame of the particles' settled spread around the game's anchor points
    (rain: 4 streaks per drop, ball32_i4, alpha 20, 34 in twilight; snow: snow_tex, additive). Estimates: the ground
    height under each drop (the game line-checks it) and the snow's light tint. Rain blanked where the game blanks
    it: Hena's hut (R_SP127, 1500 round (-228,795)) and V.env.rainHoles [{x,z,r}] (for the inn's own).
  - Twilight (dKy_darkworld_check): layer 14's Env/Col/PAL (d_com_inf_game.cpp), no sun/moon light, no sun, moon or
    stars, twilight bloom rows.
- Added later on 2026-12-02 (switches: Lens flare, Wolf senses, Lantern, Blizzard, Splashes):
  * The sun's lens flare (dKyr_drawLenzflare, PC positions): 16 glare rays, the sun ball, the ring, the lens sprite
    (additive) and five coloured ghosts toward the screen centre; no depth test, after the world. The sun counts as
    visible when its centre is on screen and no world model is under it (one id pass, like the game's z peek).
  * The glare dims the world while it is on screen (dKyr_sun_move): actor ambient x r^2, room ambient and the
    palette lights x r, fog x (1 - pulse p vis), sky and clouds x (1 - 0.8 pulse p vis). MA06 (muddy water) fades
    by 1 - vis (1 - distFalloff^3).
  * Rain fades under roofs: room .kcl and object .dzb collision are read; covered over the eye (800 round) or at
    eye + forward 700 / 1400 (550 round) hides the drops there; the per-stage dry zones (R_SP30, R_SP107, R_SP127,
    F_SP113, D_MN09). The drops' floor is the look-at point - 780 (rain_bg_chk). V._rainDbg shows the checks.
  * Rain splashes (dKyr_drawSibuki): raincnt/2 rings round eye + fwd 7000, z GEQUAL so they sit on surfaces;
    none under a roof, dimmer with one ahead, fading out as the camera looks up.
  * Snow per the decomp (two layers, flake sizes s + s - s^2); the blizzard (kytag00 mode 16): layer 2 round
    eye + fwd 1000 (+-1100) at alpha 220, every flake doubled, bigger flakes.
  * Wolf senses: actor ambient (40,52,49), room ambient 0 by the stage's sense pattern (dKy_sense_pat_get),
    lights, fog and sky black, fog near/far by pattern, cloud shadow 255, bloom row 3. Not drawn: the senses'
    screen particles and scent trails.
  * MA11 (Faron mist): with a KY_mk tag (d_a_kytag08) placed, texture matrix 0 projects the clearing straight down
    (C_MTXLightPerspective(size x 2.8)), at the tag (size 0.25) or, with Lantern on, at the camera target (size 1).
  * MA20: texture matrix 2 projected straight down round the camera target (stand-in for the player),
    C_MTXLightPerspective(170, 1, 1.5, 1.5), eye y -14570 -> -14770. No MA20 material is in the current ROM dump
    folder (and no F_SP108 STG_00), so these two are checked by the maths only, not by a render.
- Weather runs frame by frame (10_wsim.js, same day): the game's own move code for the sun (alpha, visibility from its
  five z check points, glare ratios and their easing), wind (from the room's FILI / LBNK), rain, snow, splash and
  blizzard fades and the lens rays' spin, with the game's random numbers (cM_rnd, seeds 100/100/100) and easing
  (cLib_addCalc), at 30 frames a second. A still picture = 300 frames (10 s) after the camera stops, from a fresh
  start (restarts when the camera, stage or weather changes), so renders repeat exactly. With Play on it keeps
  running. Rain drifts with the wind (F_SP121: 0.3 toward +z). Screen positions use Dusklight's 608 x 448 frame
  widened to the window. dKy_set_eyevect_calc's 200-lower point is used for the lens and splashes.
  Snow tint = dKy_ParticleColor_get_bg (room ambient + nearest sun/moon or room lights, NewAmbColGet).
  What a viewer can't match: the exact random state of a given moment in a real play session, and the player's
  real position (the camera target stands in for Link).
  Depth of field is not drawn: in normal play (no lock-on, no cutscene) the game's blur strength is zero.
- shoot.py waits for V.busy / V.loadedSets (an archive of only animations logs nothing). A placed actor's model is
  also looked for in an archive named like the actor (E_oc -> E_oc.arc).
- Edit colours: the palettes and sky colour sets in use at this hour (writes into the stage file).
- Replace sky models: from another stage archive (same file names are replaced in this stage's archive).
- Placed things: ACTR/ACTn/TGOB/TRES/PLYR/SCOB/SCOn/TGSC/TGDR/Door lists of stage and room files, for the chosen
  layer, as markers (white = selected); click to select, edit name/params/position/angle/scale/set ID, move to the
  next clicked surface, duplicate, delete, add new. Actors whose archive is loaded are drawn with their model.
  Save changed archives writes the edited .arc; Export placements writes a JSON list (for vanilla stages: spawn
  them from the mod's code instead of shipping a replaced stage file).
- Animation: play/pause, speed; animations auto-play on the model of the same name in the same archive; any loaded
  animation can be added to any model. Field cloud shadows drift while playing.
Mouse: drag rotate, right-drag pan, wheel zoom, double-click orbit there, click pick (shift adds), Show only /
Hide / Show all. Fly mode: WASD, Q/E, shift.
Commands box (also how Claude drives it): V.view({eye,at,fov}), V.getView(), V.setEnv({hour,pat,layer,room,fog,
sunmoon,on, twilight, actorLight, skyfx, bloom, date, rain, snow, rainHoles, lens, senses, lantern, blizzard, splash}), V.env.stageName / season / twilight, V.highlight(model, shapes), V.isolateShapes(model, shapes), V.show(model, on), V.setTags([{pos,text}],
title), V.playAnim(model, anim), V.setFrame(f), V.play(on), V.addPlacement(dz, tag, name, pos), V.screenshot().
Files: viewer.html is self-contained (built from shell.html + src/*.js + actors.json by build.py; actors.json =
actor name -> code file -> archive names, from the decomp). shoot.py drives it headless (playwright + Chrome).

Fix (Dec 2): TEV output now wraps like the GameCube. An unclamped stage keeps its value in 11 bits (-1024..1023)
and the last stage's output is cut to its low 8 bits before the alpha test and blend (was clamped to 0..1).
Without this, Trill's potion pots (F_SP108 R06, cc_MA09_Oil_Suimen_meramera_v) and the inn's tub/barrel water
showed no shimmer. Checked: inn scene old vs new viewer, 2 road pixels changed, nothing else.

2026-12-07: viewer.html REPLACED by the newer build from session_1204/viewer/viewer.html (2026-12-04: spot cones, room
light switches / dKy_GXInitLightSpot, lightswitch_check). That build's source files were never saved, so src/*.js here are
OLDER than viewer.html: do NOT run build.py (it would bring back the old viewer) until src/ is updated to match.
This is the viewer every render uses (shoot.py's page: copy viewer.html to /home/claude/viewer/viewer_1204.html or pass
"page" in the job).

2026-12-10 (edited in viewer.html directly - src/ is still older, do NOT run build.py):
- SHIMMER OVERLAY: V.fight = true. Paints red (255,0,64) every pixel where a DIFFERENT depth-writing, non-blended
  material lands within V.fightEps (default 8/2^24) of the front surface's depth = z-fighting. Uses the game's near
  plane (5) while on. One frame, ~0.1-3 s. Verified on the inn windows (CP19 red, fixed clean).
- COLLISION OVERLAY: V.showCol = true. Every loaded .kcl/.dzb (rooms' kcl load with their .arc) drawn see-through over
  the scene, depth-tested: green = floor, blue = wall, red = ceiling. V.colAlpha (default 0.45). Looking down from
  above you see the ceiling collision (red) first - use eye-height cameras.
- PARTICLES: field type 5 (random, JPAFieldRandom::calc) now drawn: a random kick at birth and every `cycle` frames.
  Snowpeak's chimney smoke (item 32) churned in game but hung still in the viewer without it.
- LIGHT CHECK (item 30): stand Link and our own actors in the world and see which light lights the walls.
  V.link = {pos:[x,y,z], yaw}   Link's own models (load the ROM's res/Object/Kmdl.arc) stand there, bind pose.
  V.mods = [{arc:'PsrInn', pos, yaw, scale}]   our actors' models (not in the stage data) at the game's spot.
  V.lights = [{name, pos, power}]   every light of ours that offers itself to mod_lights.
  V.lightCheck = true   a box on each light + its distance to the camera and to Link; the one the mod gives the walls
    (mod_lights::tick: nearest to the camera) in yellow "(ON)", the rest grey; the title bar names it.
  V.gameCam = {eye}   where the game's camera is, when the viewer looks from somewhere else (white box);
    V.linkCamEye(dist, up) = a spot behind Link. V.followLink(dist, up) puts the viewer's own camera there.
  Example script: w/light/lc.py (ranch from the CP21 package + PsrInn + PsrBarn + Kmdl, Link stepping out the door).
- LIGHT VIEWER (2026-12-10, later): the game's own light paths for our flames, from d_kankyo.cpp:
  * room models (ground, room walls): lights 0-1 = bgparts_active_light (~8472-8516): reach = power x 0.01, GX_DA_STEEP,
    the flame's own colour. V.wallSlots = how many of V.lights fill them, nearest the game camera (1 = the game/mod
    now; 2 = both). Lights 2-7 = sun, moon, then the room's light list - their colour is the stage palette's (black at
    night in F_SP121, so lanterns put there show nothing until the palette gets a colour).
  * actor-drawn models (Link, travellers, AND our inn/barn buildings: settingTevStruct + MAJI): light 0 = the nearest
    point light to the model's origin (dKy_light_influence_id). V.lights entries are point lights too (plPow, col).
  V.lights entries: {name, pos, power (wall reach, the mod_lights::offer value), col [r,g,b] 0-255, plPow}.
  FIX (same day): GX light 1 is loaded once per frame for everything (dKy_GlobalLight_set) and actor-drawn models only
  replace lights 0 and 2-7 (setLightTevColorType_MAJI; J3DColorBlockLightOn::load skips unset lights). So the nearest
  flame (slot 1) ALSO lights Link, travellers and the inn/barn buildings - the porch glow. Slot 0 reaches room models
  only. The viewer now does this (onoff.png: camera 361 vs 825 behind Link in front of the inn).
- V.mods[].lightFrom = [x,y,z]: the spot our actor hands settingTevStruct (default its origin = current.pos). The
  actor's own light 0 is the nearest point light to that spot, dimmed by 1 - distance/power (500 for flames), no
  falloff across the model. w/light/own.py: inn from the hook behind its lantern, barn from under its middle lantern.

2026-12-11 (edited in viewer.html directly - src/ is still older, do NOT run build.py):
- glTF / GLB LOADER: open or drag in .glb, or .gltf together with its .bin and images (any order). Drawn unlit:
  base colour texture x base colour factor x vertex colour (COLOR_0); no lighting, no fog, own shader (not TEV).
  Covered: node tree (TRS/matrix, default scene), all accessor types incl. normalized, byteStride, sparse;
  triangles/strips/fans, indexed or not; COLOR_0 vec3/vec4; the material's TEXCOORD_n; samplers; alphaMode
  OPAQUE/MASK/BLEND; doubleSided; KHR_texture_transform, KHR_materials_unlit, KHR_materials_pbrSpecularGlossiness;
  PNG/JPEG/WebP/GIF. Not drawn (logged): points/lines, Draco/meshopt, KTX2/Basis. Skinned models: bind pose.
  V.glbUnit (default 100: glTF metres -> game ~cm units). V.glbVtxCol = false: texture colour only (game-like rule).
  Picking, highlight, Show only / Hide work on glTF parts like on BMD shapes. Backup of the viewer before this:
  viewer_before_glb_2026-12-11.html
2026-12-11 (viewer.html edited directly - src/ still older, do NOT run build.py):
- TEXTURE LOD LIKE DUSKLIGHT: each texture's own LOD settings are now used, as JUTTexture::initTexObj -> GXInitTexObjLOD
  and aurora (3227d76) apply them: LOD bias (TEX1 0x1A / 100, clamped -4..3.99) added to every material texture sample
  (aurora shader.cpp textureSampleBias), min/max LOD clamps (0x16/0x17 / 8) when mips are on, max anisotropy (0x13:
  GX_ANISO_1/2/4) forcing linear filtering (aurora texture.cpp get_descriptor). V.texLod = false (before loading) = old
  behaviour. Headless SwiftShader may not offer anisotropic filtering; the bias and clamps are drawn either way.
2026-12-11 (viewer.html edited directly - src/ still older, do NOT run build.py; backup: viewer_before_colcheck_2026-12-11.html):
- COLLISION CHECK (Hateno H5): V.colCheck = true. The DRAWN ground (models matching V.ccModels, default the rooms'
  model.bmd) against the room collision (.kcl + its .plc surface codes, now read). Every up-facing drawn triangle is
  sampled (centre + corners pulled 15% in) and tinted by its worst finding: magenta = no solid floor under it at all
  (a pit), orange = the floor is more than V.ccTol (25) BELOW the drawn ground (Link sinks), yellow = a solid floor
  more than V.ccTol ABOVE it, cyan = a WATER surface (plc code4 bit 8) above it where no water is drawn (V.ccWater,
  default the rooms' model1.bmd). Solid floor = as dBgWKCol::GroundCross: normal y >= 0.5, not Link-through (code0
  bit 16), not water. V.ccStats = counts, V.ccSpots = clusters (V.ccCell 600) biggest first.
- REACH: V.ccFrom = [x,y,z] (e.g. the arrival point) floods a V.ccStep (100) grid the way Link moves: walk to a
  neighbour whose highest solid floor is at most V.ccClimb (150) above him, any drop allowed, never through a wall
  (collision normal y < 0.5) at knee/head height; swim on water collision whose bed is > 80 below, climb out within 100.
  With V.ccFrom set, findings are only shown within one cell of where Link can get. V.ccVoid = cells where Link
  walks/swims into NO floor and NO water at all (bottomless pits); V.ccSwimDrop = where swimming Link leaves the water
  collision and drops > 80 (an open edge of the swim area); V.ccBox = [x0,z0,x1,z1] keeps the flood inside, every step
  out listed in V.ccExit (leaks). It is a model of Link's movement on a grid, not the game: findings are collision-data
  facts (no floor / no wall there), the game proves what Link does. Use with V.showCol for the walls.
