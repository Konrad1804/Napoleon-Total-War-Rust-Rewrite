# Battle terrain (battleterrain.pack) — structure notes

Tags: **CONFIRMED** = checked in the bytes (on every file where a count is given); **INFERRED** = strong reading; **UNKNOWN**.
Tools (Rust, read-only, nothing extracted to disk): `analysis/worker5/terrain_tools` (`inventory`, `ls`, `hex`, `esf`, new
`l16`, `l16-all`) and `analysis/worker2/data_tools` (`ls`, `hex`, `cat`, `u32s`, `dds-survey`, `db`).
Structure only. No map data is copied here.

## 1. Inventory (CONFIRMED, pack index)
battleterrain.pack: PFH0 type 1 (release), 3,627 files, 2.26 GB.

| extension | files | what it is |
|---|---|---|
| .dds | 773 | heightfields (L16, 623), texture sheets (DXT5 107, DXT1 35, A8R8G8B8 8) |
| .tga | 764 | colour/ground-type/grass/sound maps, radar images |
| .jpg | 729 | per-preset colour maps and blend maps (+ `_alpha` companions) |
| .xml | 697 | preset definitions and small settings (§3) |
| .building_list | 147 | ESF: placed buildings and props (§4) |
| .farm_fields_tile_texture | 131 | custom binary (§6, UNKNOWN) |
| .settings | 109 | ESF `HEIGHTFIELD_SETTINGS` for tiles (§2) |
| .tree_list | 95 | ESF: placed trees/shrubs (§4) |
| .markers | 54 | custom binary marker list (§6) |
| .farm_manager / .farm_template_tile / .prop_list | 33 / 32 / 20 | ESF (§4) |
| .environment | 25 | XML `<SCENE>` lighting/fog/sky |
| .tai | 15 | text: texture-atlas index from "AtlasCreationTool.exe" (grass atlases) |
| .rigid_spline | 1 | `walls\wall01_xs.rigid_spline`, magic "SPLN" (see worker3 CAMPAIGN_MAP_GRAPHICS.md §4) |
| .idx / .cmd | 1 / 1 | `tiles\metadata.idx` (tile catalogue, §5); a leftover `texconv` batch file |

Top folders: `presets\<map>` (≈60 maps: historical `hb_*`, multiplayer `nap_mp_*`, forts `rti_fort_*`, `*_artillery_fort`, …),
`tiles\generic\<kind>\<tile>` and `tiles\lc_desert\…` (tile library), shared texture folders (`blend_maps`, `cliff_maps`,
`colour_maps`, `detail_maps`, `rock_maps`, `tiled_maps`, `grass`, `grass_maps`, `forest_underlays`, `groundcover_*`,
`farm_templates`, `walls\textures`, `radar`, `river`, `decals`, `surfaces`).

data.pack also holds `battleterrain\templates\<type>\<name>\{attribute,deployment,terrain}.tga` (507 tga, 39 thumbs.db)
— INFERRED: small layout masks for generated (non-preset) battlefields — and the DB tables `battle_terrain_sets` (81 rows:
climate/season → colour, blend, grass, cliff, rock, tiled and detail map paths), `battle_terrain_set_climates_jcts`,
`battle_terrain_set_groupings`, `battle_terrain_farms`, `battle_terrain_farm_walls`, and the shaders `fx\terrain*.fx`.

## 2. Heightfields — CONFIRMED format, INFERRED scaling
There is **no "HF" magic file** in battleterrain.pack (first-4-byte histogram over all 3,627 files). Heightfields are plain
DDS files with an uncompressed **16-bit luminance** pixel format (`DDPF_LUMINANCE`, 16 bits, mask 0xFFFF, no mips; file size
exactly 128 + w·h·2), plus a settings file next to them.

Preset maps have **four nested heightfields**, `height_map_0..3.dds`, each 1025×1025 (57 presets × 4 = 228 files), with
`height_map_N_settings.xml`:
```xml
<HEIGHTFIELD_SETTINGS world_width='…' world_height='…' normalize='true' simple_colour_blending='false' scale='…' bias='…' />
```
World sizes in the example preset are 2,048 / 4,096 / 8,192 / 16,384 m: each ring covers twice the area of the previous one at
the same 1025² resolution (INFERRED: the playable area is level 0, the rest is the distant landscape). 1025 = 2¹⁰+1 samples,
so samples sit on the cell corners (INFERRED).

Tiles (`tiles\…\height_map_0.dds`, 384×384, 512×384, 768×768, 1280×1280, …; tile height + alpha maps together are the other 395 L16 files) use an **ESF** settings file
`height_map_0.settings`, root record `HEIGHTFIELD_SETTINGS` v2 with 6 values (CONFIRMED order): f32, f32, bool, f32, f32, bool
— INFERRED to be world_width, world_height, normalize, scale, bias, simple_colour_blending (the XML attributes, with the
same values pattern: e.g. 256, 256, false, 100, -40, false). Tiles also carry `alpha_map_0.dds` (L16, same size as the height map;
INFERRED blend weight when the tile is stamped into a map).

`normalize='true'` and `l16-all`: 322 of 623 L16 files use the full 0..65535 range exactly (CONFIRMED). INFERRED height formula:
`height_m = sample / 65535 * scale + bias`. The exact formula (and whether it is `/65535` or `/65536`) is UNKNOWN until the
exe's heightfield loader is read.

## 3. A preset folder (CONFIRMED file set; example `presets\hb_austerlitz`, 38 files)
| file | format | content (structure) |
|---|---|---|
| definition.xml | XML `BATTLE_MAP_DEFINITION` | bmd_type, additive_type, terrain_type, climate (e.g. lc_tundra), season, base_terrain_width/height (2048), shrub/tree density, subculture |
| textures.xml | XML `BMD_TEXTURES` | grass_type, tiled_detail_map, cliff_map, rock_map, forest_underlay, 4× `DETAIL_MAP id name` — all paths into the shared folders |
| weather.xml | XML `WEATHER` | has_ambient_fog, heat/cold fatigue, max_weather_type_key, environment_key → `*.environment` |
| *.environment | XML `SCENE` → `LIGHTING` … | light direction (euler), colours, fog, sky |
| deployment_areas.xml | XML `BATTLE_DEPLOYMENT_AREA_HASH_TABLE` | per player-count setup: `ALLIANCE id` → `deployment_area` with centre x/y, width, height (metres), orientation (radians) |
| zones.xml, capture_location_list.xml, ef_lines.xml, non_terrain_outlines.xml, sound_emitter_list.xml | XML | zone templates, capture points, lines, outlines, sound emitters (often empty) |
| height_map_0..3.dds + _settings.xml | §2 | terrain height |
| colour_map_0..3.jpg + `_alpha.jpg` | JPEG | ground colour per heightfield level (RGB + separate alpha JPEG) |
| blendmap.jpg + blendmap_alpha.jpg | JPEG | texture blend weights |
| ground_type_map_0.tga | TGA | ground type per cell (INFERRED: feeds `unit_movement_modifiers` ground types: road, grass, mud, forest…) |
| grassmap.tga | TGA 4 MB | grass density |
| loading_screen_radar.tga, screenshot_small.tga | TGA | UI images |
| bmd.tree_list, bmd_near_buildings.building_list, bmd_far_buildings.building_list, farms.farm_manager, bmd.markers | ESF / binary | §4, §6 |

## 4. Object lists are ESF (CONFIRMED: magic 0xABCE, parsed by `ntw_formats::esf`)
- `.tree_list`: root `TREE_LOD_LIST` v1 → U32 (3) + several `TREE_LIST` v3 records. A TREE_LIST is a *flat* child list:
  `Bool`, `U32`, then repeated groups { `Utf16String` species key (e.g. "lc_tundra-lowbrush_shrub"), `U32` count,
  count × (`Coord2d` x,y, `U8`, `I32`) } (INFERRED grouping: U8 = scale/variation, I32 = flags). One list has 354,904 children.
- `.building_list`: root `BATTLEFIELD_BUILDING_LIST` v2 → record array `BATTLEFIELD_BUILDING_LIST_BLOCK` v0, each item
  { `Utf16String` model key ("reeds_1"), `Coord2d` position, `Angle` (u16 angle), `F32` scale }.
- `.farm_manager`: root `ROOT_FARM_MANAGER` v0 → `FARM_MANAGER` v4 (2 Coord2d + 7 U32 in the example; empty farms).
- `.farm_template_tile`, `.prop_list`, tile `height_map_0.settings`: ESF too (roots not all walked yet).
Object keys are INFERRED to resolve to models via `battlefield_buildings` (DB) and the rigid_model files in buildings.pack /
rigidmodels.pack (graphics worker).

## 5. Tile library
`tiles\generic\<kind>\<NxM_xx>\` with kinds beach, coast, hills_1..3, lakes_ponds, mountains, plains, rivers_* (bend, bridge, ford,
kink, mouth, start, straight, tjunction), road_* (bend, bridge, crossroads, straight, tjunction), sea; plus `tiles\lc_desert\…`.
A tile has height_map_0.dds (L16) + .settings (ESF), often alpha_map_0.dds, colour_map_0.tga, and sometimes its own
tree/building lists and markers. `tiles\metadata.idx` starts with length-prefixed UTF-16 strings "RESERVED"/"UNOCCUPIED" and
0xFFFF runs (INFERRED: a tile-slot catalogue; layout UNKNOWN). INFERRED: generated battlefields are assembled from these tiles
following the `battleterrain\templates` masks in data.pack, while historical/MP maps use the fixed `presets`.

## 6. Not decoded
- `.markers` (54): starts with u16 length + UTF-16 "BASE_MARKER_REPOSITORY", then entries with names like "TREE_…" (custom
  binary, UNKNOWN).
- `.farm_fields_tile_texture` (131): first byte 0/1 then a table of u32 offsets (INFERRED: offset table of an RLE/chunked
  image). UNKNOWN.
- `.tai` grass atlas index: plain text with a header comment describing the columns
  (`<filename> <atlas filename>, <atlas idx>, <atlas type>, <woffset>, <hoffset>, <depth offset>, <width>, <height>`). CONFIRMED as text.

## 7. What a Bevy battlefield needs (plan)
1. Read `definition.xml` + `height_map_0.dds` + settings → a 1025² height grid → a Bevy mesh (2,048 m). Levels 1..3 as a cheap
   far ring later.
2. Colour from `colour_map_0.jpg` (+alpha) as the first material; detail/tiled maps later.
3. Deployment areas from `deployment_areas.xml`.
4. Sim side: ground type map → movement modifiers; heights → slope (fatigue gradient multipliers). The battle sim stays
   flat until the height formula is confirmed from the exe.
Note: JPEG and TGA decoding would need a crate or a small decoder; DDS L16 is trivial (raw u16).

## 8. Reader + renderer (battle-terrain worker, 2026-10-03)
Code: `ntw_formats::battle_terrain` (+ `tga`, `xml`), `napoleon::terrain` (`--battle --battle-map <name>`,
`--battle-map list`). Install tests: `cargo test -p ntw_formats --test battle_terrain_install -- --ignored`
(57/57 presets, 1,271 terrain TGAs, 109 tile `.settings`).

- **Grid layout — CONFIRMED statistically** (`examples/terrain_orient.rs`, 4 maps, all 8 orientations): column ↔ +x,
  **row 0 = the +y edge** (north up). Only this orientation puts buildings on the flattest ground (e.g. Waterloo
  slope 0.024 vs 0.10 map mean) and makes ground types under trees stand out (KL 0.83–1.10 bits vs ≤0.46).
  `ground_type_map_0.tga` (stored bottom-up) has the same layout once rows are put top-down, and `colour_map_0.jpg`
  too (napoleon test `colour_map_layout_matches_ground_types`: lowest within-ground-type colour variance unflipped).
- Map `(x, y)` = `ntw_sim` battle position (metres from the centre). Bevy: `(x, height_at(x, y), -y)`.
  How map y relates to the D3D world z used by the shaders (`uv = 0.5 + world.xz/2048`) is UNKNOWN (z = y with
  textures flipped on load, or z = −y).
- Heights: `sample/span·scale + bias`, span = the level's own sample range (fidelity 0-D: the exe rescales a
  `normalize` level by its min/max; every shipped level is normalised, starts at 0 and ends at 65534 or 65535;
  `analysis/fidelity/UNITS_TERRAIN_FIDELITY.md` §5.1), bilinear (PROVISIONAL: the game may triangulate). Levels nest: level N+1 world size = 2× level N (CONFIRMED on all presets); level 0 =
  `base_terrain_width`. Sea maps (hb_naval, trafalgar, nile, caribbean) are flat at −100 m on 8,192 m.
- `TREE_LIST`: v3 = Bool, U32 groups, …; v2 (some MP maps) has no Bool; the per-instance U8 exists exactly when
  the Bool is true (CONFIRMED). Building list trailing F32 is NOT a scale (0.0 on Waterloo houses) — UNKNOWN.
- Building `Angle` u16 → radians `a/65536·2π`; rendered as −θ about Bevy Y; houses sit exactly on the footprints
  baked into the colour map (visual check, 180° ambiguity remains). Key → model by pack path
  `rigidmodels\buildings\<key>\<key>_pieceNN_destruct01_lod01` (INFERRED; 3 Waterloo keys have no such folder).
- Deployment `orientation`: 0 = +y, π/2 = +x (INFERRED from opposing armies); `sim_facing = π/2 − θ`.
- Terrain colour: `colour_map_near` from `fx\terrain_shared.fx_fragment` (shipped HLSL text). The real battle
  terrain technique is not in `fx\` (probably inside the exe) — renderer is PROVISIONAL.
- Maps are found by scanning the VFS for `battleterrain\presets\*\definition.xml`, so a mod pack adding a preset
  folder appears automatically. How the original picks the map of a campaign battle: §11.

Open questions for Ghidra: heightfield loader formula and sample→world orientation; ground-type index names;
meaning of `bmd_type`/`additive_type`/`terrain_type`, the building F32, tree I32/U8; euler order of
`light_direction`; the battle terrain shader (detail/blend/cliff/rock maps). (How a battle picks its preset: §11.)

## 9. Trees (battlefield worker, 2026-10-03)
Code: `ntw_formats::vegetation`, `napoleon::terrain::trees` (+ `trees.wgsl`). Probe: `cargo run -p ntw_formats --example
tree_probe -- model <climate> | ratio | ground <map> | palette <map>`. Install tests (`--ignored`):
`battle_terrain_install::every_tree_model_parses`, `every_tree_species_resolves`.

- Files (rigidmodels.pack, `rigidmodels\vegetation\battle\<climate>\`, 11 climates): 229 `.spt`, 11 `data.tree_model`,
  29 `*_compositemap.txt`, textures `textures\<map>_diffuse[_billboards].dds` (+ normal maps, bark maps).
- `.spt` = SpeedTree 4 tree descriptions (header token 1000 + `"__IdvSpt_02_"`, tagged tokens, Bezier-spline branch
  parameters as text) — CONFIRMED. The branch/frond/leaf geometry is generated at run time by the SpeedTree library: UNKNOWN
  to us, so the near-LOD trees are not reproduced.
- `data.tree_model`: f32 (UNKNOWN), u32 version 1, u32 count, records `{u16 n, UTF-16 .spt path, 14 × f32}` — CONFIRMED
  to EOF on all 11. Floats `[8..14]` INFERRED bounding box min/max (Y up; the vertical extent is symmetric on 311 of 345
  records, all trees but a few dead/odd ones), `[5]` grows with the height; the rest UNKNOWN.
- `*_compositemap.txt`: per `.spt` the UV rectangles of its `Leaves` and `Fronds` cards (in `_diffuse.dds`) and of its
  `Billboards` (in `_diffuse_billboards.dds`, 1024², DXT5): **8 pictures per tree, none for shrubs** (CONFIRMED). The
  pictures have a fixed height (165 px) and per-tree width (the tree's aspect).
- Species → file: tree lists use either the `warscape_trees` key or the lower-case `.spt` stem (the DB keys contain typos,
  e.g. `Chrsitmas_Scotch_Pine`), and `lc_sand_desert-Low_Brush_shrub` points at the fan palm in the DB. Our route: DB row by
  key or stem → else `<climate>\<species>[_<season>].spt` directly (which route the exe takes: UNKNOWN). The `lc_am_*`
  climates (Empire leftovers on 2 MP maps) have no files at all.
- `TREE_LOD_LIST` (CONFIRMED on the maps checked): list 0 = trees inside the 2 km playable area, with the U8
  (63..253); list 1 = trees outside it (out to ~4.8 km), no U8; list 2 empty. INFERRED: U8 = scale, 128 = 1.0 (PROVISIONAL).
- Drawing (PROVISIONAL): all trees as cylindrical billboards showing the picture nearest the view direction (which
  direction picture 0 shows is UNKNOWN), height = box vertical extent × scale, width = height × picture aspect,
  alpha test 0.33, flat lighting. One static mesh per billboard texture (180k trees on Austerlitz = 1 draw call).
  Shrubs are not drawn.

## 10. Ground types, slope and deployment in the sim (battlefield worker)
Code: `ntw_sim::battle::ground`, `napoleon::battle::setup`.
- **Ground-type names** — the TGA index is the position in a 25-entry name table in `Napoleon.exe` (pointer array at file
  offset 0x1050720, read as data): `field_ploughed, field_ploughed_wet, field_forest, grassland, mud, mud_wet, road,
  road_frozen, rock, sand, sand_wet, scree, snow, stone_masonry, vegetation_dense_forest, vegetation_light_scrub,
  vegetation_medium_woodland, water_deep, water_frozen, water_medium_ford, water_shallow, wood, stone, glass, none`,
  then `end_marker`, `invalid_ground_type`. Table order CONFIRMED (bytes); index = TGA palette index INFERRED (the palette
  has exactly 25 entries, identical on every map, and its editor colours match: grassland (0,255,0), road black, snow
  white, waters blue/cyan, vegetation greens).
- **Speed**: `unit_movement_modifiers` (28 rows, `s f f f f`) by name; the column for a unit is UNKNOWN — PROVISIONAL
  col 0 artillery, col 1 cavalry, col 2 infantry, col 3 unused. The modifier at the unit's position scales its step.
- **Slope**: the move's gradient (height gained / distance, level-0 heightfield, bilinear) feeds the existing `kv_fatigue`
  gradient ladder (>0.05 / >0.1 / >0.2 → 133 / 166 / 200 %); "moving on a slope" = moved this tick (PROVISIONAL); downhill
  never reaches the thresholds. No slope speed rule was found in the data, so slope does not change speed.
- **Deployment**: the 1v1 block (first) of `deployment_areas.xml`; alliance 0 = player (PROVISIONAL). Two area forms:
  `centre/width/height/orientation`, and an outline of 5 `position` corners (hb_waterloo and others) read as a rectangle
  whose 2nd edge points to the rear (INFERRED). Install test `deployment_areas_face_each_other`: in all 56 1v1 setups both
  armies face the other's area (cos > 0.5). Units are laid out by the original's default deployment from `groupformations.bin` (fidelity 0-D, `analysis/fidelity/UNITS_TERRAIN_FIDELITY.md` §5.2); side by side 10 m apart only as a fallback.
- Formation depth `unit_stats_land` #43 (INFERRED ranks), speeds from `battle_entities`.

Open questions for Ghidra: the `unit_movement_modifiers` column per unit class; whether the ground type is sampled per man
or per unit; the exact gradient and "moving on a slope" test; default deployment layout in an area and which alliance is
the player's; the tree-list U8 and the near/far tree LOD; billboard picture order; the battle terrain shader with its
detail/blend/cliff/rock maps (not in `fx\`: `battlefieldterrain.fx` is an empty stub returning black).

## Where I am / what's next (battlefield worker, updated with each push)
- Done and pushed on `work/battlefield`: trees (billboards), deployment zones + DB ranks/speeds, ground types and
  slope in `ntw_sim` (+ tests), GPU skinning with per-man phase (FPS in `analysis/units/ANIM_FORMAT.md` §4), unit labels
  in the game's `.cuf` font, hidden over the HUD. Main merged at 62915fc (runtime map loading kept working).
- Next (not started): detail/cliff texture maps and grass (task 6); shrubs (no billboards, need SpeedTree geometry);
  per-man clip alternatives; tree normal maps / lighting from the `.environment`.
- Audio hook spots: shots are `Battle::volleys` (copied into `VolleyFx` in `battle::tick_battle`); impacts = a volley's
  `kills` at its target. A sound system can read `VolleyFx` there without touching the model.

## 11. How a campaign land battle gets its battlefield (static trace, 2026-12-27)
Evidence: decompiled exe plus the shipped files, no debugger. CONFIRMED = read directly in the code or the data. The decompiler
drops some `this` pointers and stack arguments; what rests on filling those gaps is INFERRED. Float constants marked "not read" have
no known value yet.

**Short answer.** Vanilla uses no preset for a campaign battle: the only code found that fills the two preset lists is a campaign
script call (scanned: `0x00860000..0x00AC0000`; that nothing else fills them is INFERRED), and the shipped scripts pass nothing (CONFIRMED). Every campaign battle is assembled from tiles, chosen by position, battle type, attack
direction, climate and season. The preset maps serve historical, multiplayer and custom battles.

### 11.1 Callers of the map builder `0x008C33F0` (CONFIRMED)
Found by a scan of `0x00860000..0x00AC0000`; callers outside that range were not searched.
- `0x008C4E50`: starts the real battle of the battle sequence. Passes the battle position (sequence `+0x40/+0x44`, fixed point ×
  2^-20), a unit vector between two map positions (INFERRED: from one army to the other), the battle type (`+0x60`), a sea flag, and
  a 0..3 roll. It skips the builder when the sequence byte `+0x5C` is set (meaning UNKNOWN).
- `0x0094EF50` and `0x0094F750`: developer tools at a given point with a constant direction. The second saves the result as
  `BattleTerrain/Presets/Campaign_Battle_at_<x>_<y>`.

### 11.2 The two preset lists
- `0x009D52E0` searches one list and returns the first entry whose squared distance to the battle is ≤ its stored squared radius.
  Entry (0x18 bytes): x, y, radius², map name. List `+0x30/+0x34` for ordinary battles, `+0x40/+0x44` for types 3..9. CONFIRMED.
- Filled by `0x009C8FA0` (append, a flag picks the list), called from the script binding `0x009775E0`, which squares the radius.
  The call chain is CONFIRMED. A scan of `0x00860000..0x00AC0000` finds no other caller of it or of its append helper `0x00A1AC50`;
  that there is none in the rest of the exe is INFERRED.
  Emptied by name through `0x00977690` → `0x00A1D060` (CONFIRMED).
- These are `game_interface:add_custom_battlefield` / `remove_custom_battlefield` (both names sit in the exe's binding table at
  `0x01458068` / `0x01458070`; which handler belongs to which name is INFERRED from what the handlers do). Script arguments in
  order: x, y, radius, map name, fort/settlement flag (INFERRED from the read order; the shipped call passes five).
- The only shipped caller is `episodicscripting.lua` in data.pack: it loops over the campaign's `Battlefield` table, and that table
  is `{ }` for all 8 campaigns (CONFIRMED). The four DarthMod campaign packs of this install are empty too. The loop is outside the
  `is_new_game()` branch but inside `if not m_saved_state`: it runs for new and loaded games, and not when the script restores the
  UI state it saved on leaving the campaign. That the lists are not in the save game is INFERRED.
- Not the source: `famous_battle_pools` (49 rows: id, x, y, radius, title). `0x008E0180` reads it for another list; it has titles,
  no map names. `campaign_map_famous_battles` has 0 rows, and `FAMOUS_BATTLE_BLOCK` (`MARKER_MANAGER`) has 0 items in every
  startpos.
- On a hit, `0x008C3290` makes a generator input that only names the preset, with climate, season and seeds (§11.6).

### 11.3 Climate and season (`0x008C45C0`)
- Climate: the byte at the battle position in one of two `climate_map` grids, land or sea by the sea flag (`0x00A8BEA0` /
  `0x00AA91C0`); no hit falls back to the theatre centre, then to the first `climates` row. CONFIRMED. The grids are `regions.esf`
  `theatres/climate_map` (first land, second sea) with names from `climate_indices` (INFERRED: two u8 grids of climate codes per
  theatre). Row 0 is the **south** edge (CONFIRMED on the europe land grid, read at the region label points: Finland and Moscow come
  out boreal, Spain and Greece mediterranean, Bavaria and Bohemia central humid; read the other way round Greece is boreal). Trap:
  the sea and some coasts carry `lc_am_desert` as filler (label points of Portugal, Sicily, Corsica, Holland, East Prussia).
- Season: the campaign's season, codes 0 summer, 1 winter, 2 spring, 3 autumn (`0x00F55970`). Then the snow mask `<map
  folder>\snow\<Season>.dds` is read at the position (2 × 2 texels, mean of one byte channel). Mean above 0.5 → winter battlefield.
  Winter without that snow → **autumn** battlefield. CONFIRMED (0.5 = `0x01318038`). Shipped: `display\snow\winter.dds` for europe,
  italy, spain and tut; egypt has none, so no snow there (INFERRED: "map folder" is the `display` folder).
- The 0..3 roll of `0x008C4E50` (one campaign-RNG step, high 16 bits × 4 / 65535, capped at 3) goes along as a variation number
  (input `+0x24`). Use UNKNOWN.

### 11.4 Template type and template
Type folder by battle type, `0x008C7520` (CONFIRMED; the names match `ntw_sim` `BattleType`):

| type | folder under `BattleTerrain/templates/` |
|---|---|
| 0 land normal | `normal`; near a settlement `unfortified_settlement_normal`; near a region slot `region_slot_normal` |
| 1 / 2 | `ambush` / `bridge` |
| 3 / 4 / 5 | `fort_standard` / `fort_sally_out` / `fort_siege_relief` |
| 6 / 7 / 8 | `fortified_settlement_standard` / `_sally_out` / `_siege_relief` |
| 9 | `unfortified_settlement_normal`, or `unfortified_settlement_sally_out` when the caller's flag is set |
| 10 | `region_slot_normal` |
| 11 / 12 / 13 | `naval_normal` / `naval_blockade_breakout` / `naval_blockade_relief` |

- The flag for type 9: `0x008C4E50` sets it when a count reached through the attacked settlement (`0x00B3F7C0`) is below 1. Meaning
  UNKNOWN.
- "Near" for type 0: the builder takes the closest object of each of two kinds in a box of ± 4 × the battlefield's campaign size,
  and the closer of the two decides, if it is within a radius kept at `+0x5C` of a settings object (not read). Kind A gives code 3
  (settlement). Kind B gives 1, 2 or 4 by flag bytes `+0x3C..+0x3F` of its building row (region slot). Code 0 or 5 = `normal`. That
  A is settlements and B region slots is INFERRED from the folders they lead to. So type 0 close to a town does not use the plain
  templates.
- Inside the folder one sub-folder is picked at random with a seed made only of the map cell: `row × 0x2000 + column` of the window
  corner (battle cell − 32 on both axes, §11.5), one MS LCG step, high 16 bits modulo the count. A draw ≤ 65535 mod count is thrown
  away and redrawn. Same place and type → same template. An empty folder means `default`. CONFIRMED. Shipped counts: normal 17,
  ambush 7, bridge 7, region_slot_normal 16, unfortified normal 12 and sally 12.
- The direction vector becomes a quarter turn: |x| > |y| gives 1 for positive x, else 3; otherwise (ties too) 0 for positive y, else
  2. "Positive" is above `0x0131A7A4` (not read, INFERRED 0). The three masks are turned by it. CONFIRMED.
- Built-up density 0..1: half the sum of 15 / d² (`0x01325D44`; d² at least 0.1) over the nearby kind A objects, cut at 1, 0 for
  types 3..8. INFERRED: drives farms.
- `climate_to_tilesets` (2 rows, `lc_desert` and `lc_sand_desert` → `desert`) replaces a default string for the climate. Where the
  word ends up is UNKNOWN: the shipped tile folders are `generic` and `lc_desert`, none is called `desert`.

### 11.5 From campaign map to tiles (`0x00FDD5C0`)
- `campaign_maps\<map>\metadata.dat` (`MTGI`, u32 width, u32 height, one byte per cell; row 0 = north) holds a **terrain kind** per
  cell. Codes from `0x00FDEEE0` (CONFIRMED): 0 plains, 1 hills_1, 2 hills_2, 3 hills_3, 4 mountains, 5 valleys, 6 sea, 7 cliffs, 8
  roads, 9 rivers, 10 dunes, 11 coast, 12 beach, 13 wildcard, 14 custom, 15 ford, 16 bridge. This answers the open question in
  `analysis/worker3/WORKER3_REPORT.md`.
- Shipped content (CONFIRMED): europe has only 0 and 6 (plus 5 cells of 1), spain nearly the same. Italy and egypt have hills,
  mountains and (egypt) dunes. So relief on European battlefields comes from the template, not from the map. `nap_tut` has no file;
  the builder then takes `BattleTerrain/tiles/` instead.
- A 64 × 64 window centred on the battle is cut out. Template `terrain.tga` (64 × 64, colour = kind) overrides it; the wildcard
  colour lets the map kind through (INFERRED: white). A pixel colour that is not one of the 18 table colours, or has alpha 0, counts
  as plains (`0x00FDEFC0`, CONFIRMED). Kind 9 in the map counts as plains. A map road stays only if the template has no road colour.
- `attribute.tga` (64 × 64, 5 classes) and `deployment.tga` (128 × 128, 4 classes) go with it. Classes 1 and 2 of the latter become
  the two sides' areas (red and blue; which is which is UNKNOWN). If it is missing, the areas start as two points next to the
  centre.
- Tile catalogue `tiles\metadata.idx` (CONFIRMED, reads to EOF): 295 records of three UTF-16 strings (tileset, kind, name) and two
  i32 (size in cells, 1..8; −1 for the 3 reserved ones). Tilesets: `generic` 176 tiles, `lc_desert` 116.
- Tiles are laid greedily: for each free cell take the tiles of its kind that fit the free run of equal cells, weight each (up to
  its longer side squared), draw one, mark its cells; at most 10 passes. Then rivers and roads get straight / bend / T / ford /
  bridge pieces. The far part is thinned: more than 8 cells from the centre plains and hills_1 get no tile, small tiles stop at 6.
  Weights and river / road rules need their own trace (`0x00FDFFE0`, `0x00FDB460`, `0x00FDFBA0`, `0x00FDF980`). INFERRED in detail,
  structure CONFIRMED.
- One cell = 256 m (INFERRED: a 1-cell tile's settings say 256 m, and 64 cells give the 16,384 m of a preset's outer level). The
  playable 2,048 m is then the central 8 × 8 cells. Land size 2,048 m is CONFIRMED; the sea size `0x013466C8` was not read.
- The input also carries four 65 × 65 grids of a per-point campaign value (`0x00A88D20`). Their declared ground size is 1, 2, 4, 8 ×
  the battlefield size, but the campaign area sampled is the battlefield box widened by 1, 2, 4, 8 × its campaign size on each side,
  so 3, 5, 9, 17 × as wide (as decompiled in `0x008C33F0`; why the two differ is UNKNOWN). They index the
  ground under the point (INFERRED: `campaign_ground_types`); 0x14 means outside.

### 11.6 Seeds
- Seed A (`+0xF4`): a hash of the rounded position: each axis × a scale, rounded, × 0.1, then the bit patterns of the two floats are
  mixed. CONFIRMED in `0x008C33F0` (generated) and `0x008C3290` (preset). Generated map: map units × `0x01318060` = 10 (value from
  UNITS_TERRAIN_FIDELITY.md), so battles that round to the same 0.1 map unit on both axes share the seed. Preset: raw fixed-point
  position × `0x0135AF7C` (not read; INFERRED 10 × 2^-20, the same rounding). `0x00EAF550` reads seed A right before it calls the
  layout `0x00FDD5C0`, so it seeds the tile layout (INFERRED: the decompiler drops the arguments).
- Seed B (`+0xF8`): the high 16 bits of one step of the campaign RNG (world `+0xFB8`). CONFIRMED for a preset (`0x008C3290` →
  `0x00E82B10`). For the generated map the RNG step is CONFIRMED, but that seeds A and B are the last two arguments of `0x00E82CA0`
  (→ `+0xF4`, `+0xF8`) is INFERRED.
- So a place gives the same template and layout every time, and seed B varies the rest per battle (INFERRED).
- RNG steps seen: `0x008C4E50` takes one for the 0..3 roll, then the map builder one for seed B (none for seed B when `+0x5C` skips
  the builder). CONFIRMED for these functions; that none of the other functions they call takes a step is INFERRED. The generator input is stored in the battle setup as the ESF
  record `AUTO_GENERATOR_INPUT` (reader `0x00E81E40`), so a replay can rebuild the map.

### 11.7 What to use until maps can be generated (our recommendation, PROVISIONAL, not original behaviour)
- **bl-4, first version:** always `nap_mp_grassy_flatlands`. It is neutral ground, `lc_eu_central_humid`, summer, 2,048 m, with a
  1v1 setup: two areas of 800 × 200 m, 800 m apart (CONFIRMED in its files). The function should already take position, battle type
  and season, so callers do not change later. Climate is not readable in our code yet, so nothing better can be chosen honestly.
- **As soon as `climate_map` is read (card gm-1):** pick by the climate at the battle position. All maps below are 2,048 m; climate
  and season are from their `definition.xml` (CONFIRMED). Which map stands for which climate is our choice.

| climate | preset | its own climate / season |
|---|---|---|
| `lc_eu_central_humid`, anything not listed | `nap_mp_grassy_flatlands` | same / summer |
| `lc_eu_north_humid` | `nap_mp_prussian_hills` | same / autumn |
| `lc_eu_north_s_arid` | `nap_mp_homestead` | same / summer |
| `lc_eu_south_humid` | `nap_mp_twin_hills_[sa]` | same / summer |
| `lc_eu_south_s_arid` | `nap_mp_five_hills_[sa]` | same / summer |
| `lc_mediterranean`, `lc_am_desert` (coast filler) | `nap_mp_italian_grassland` | mediterranean / summer |
| `lc_steppe` | `nap_mp_siberian_plateau` | same / summer |
| `lc_desert`, `lc_sand_desert` | `nap_mp_syrian_ridge` | desert / summer |
| `lc_tundra`, or a winter battlefield by the snow rule of §11.3 | `hb_austerlitz` | tundra / winter |

- `lc_boreal` has only `nap_mp_coastal_[sa]` and `nap_mp_mountain`; both names promise awkward ground (not looked at), so use the
  default. The brackets are part of the folder names. Do not use `hb_*` maps elsewhere: they are named places.
- Before use, start each map once: that both sides deploy and the AI reaches the enemy was not tested here.

### 11.8 Open
The unread constants (settlement radius, campaign size `0x0135AF90`, sea size); the template colour table; tile weights;
the `desert` string; seed B's and the variation's exact use; whether the preset sally flag (`+0xF0`, types 4 and 7) swaps the sides;
how height tiles are blended (`alpha_map_0`), and the generated colour, trees and farms (`0x00EB4B10`).
