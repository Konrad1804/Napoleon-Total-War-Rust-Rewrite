# Modding NapoleonRust

A guide for people who make mods. It describes only what the code does today. Where a
feature is planned but not wired yet, the text says so, and the BACKLOG (section 11) tracks it.
Each part names the module that does the work, so the code is the final word.

Mods are read at start-up, never written into the install. The game still needs its own
install (the Steam folder) for every asset you do not replace.

## Your first mod

No Rust is needed for this. You need your install, and a build of the program (see
[BUILDING_AND_RUNNING.md](BUILDING_AND_RUNNING.md)). On Linux, set `NAPOLEON_INSTALL_DIR` to the
install folder first.

1. **Copy an example mod into a folder of your own.** `gentle_morale` changes two morale values.
   PowerShell: `mkdir my_mods; Copy-Item -Recurse example_mods\gentle_morale my_mods\`
   Linux: `mkdir my_mods && cp -r example_mods/gentle_morale my_mods/`
2. **Check that it is seen.** This prints the layers in priority order, `my_mods\gentle_morale`
   among them, then exits:
   `cargo run -p napoleon -- --mods my_mods --list-mods`
3. **Start the game with it.** `cargo run -p napoleon -- --mods my_mods`. A broken mod is skipped
   with a warning and the game still starts. The log is in `logs`: `%APPDATA%\NapoleonRust\logs`
   on Windows, `~/.local/share/NapoleonRust/logs` on Linux.
4. **Change a value.** The table file is binary, and no editor writes it yet (the DB editor is
   BACKLOG section 11). The only writer today is the example test. In
   `crates/ntw_data/tests/mods.rs`, change `("charge_bonus", 7.0)` in `EXAMPLE_MODS` to `9.0`, then:
   PowerShell: `$env:WRITE_EXAMPLE_MODS=1; cargo test -p ntw_data --test mods example_mods`
   Linux: `WRITE_EXAMPLE_MODS=1 cargo test -p ntw_data --test mods example_mods`
   The test rewrites the file in `example_mods`. Delete `my_mods\gentle_morale`, copy the mod
   again (step 1) and start the game (step 3). To undo the example, run
   `git checkout -- example_mods crates/ntw_data/tests/mods.rs`.
5. **Turn it off.** Start with `--no-mods` (the install alone), delete `my_mods\gentle_morale`, or
   leave it out of `my_mods\load_order.txt`. Without that file every folder loads, in name order.
   Without `--mods` the program reads the `mods` folder next to it (`target\debug\mods` after
   `cargo run`).

## 1. Where mods go

There are two ways to activate a mod. Both can be used together.

**The original's mod script.** The original reads `user.script.txt` from the `scripts` folder
under `%APPDATA%\The Creative Assembly\Napoleon\`. The engine reads it and does not write it.
Each `mod` line names a pack that sits in the game's `data` folder:

```text
mod "my_mod.pack";
```

Lines can also set `exclude_pack_file`, `set_pack_file_precedence` and
`set_pack_file_dependency` (see section 2). `--user-script <file>` points the program at another
script. (`crates/ntw_formats/src/pack/mods.rs`)

**Our `mods` folder.** A `mods` folder next to the program (`<exe folder>\mods`) holds
entries that are either a pack file or a loose folder. An optional `mods\load_order.txt` lists
the entries, highest priority first, one name per line:

```text
my_overhaul
texture_pack
```

`--mods <dir>` points the program at another folder, and `--no-mods` turns off both sources.
(`crates/napoleon/src/config.rs`, `crates/ntw_formats/src/pack/mods.rs`)

A mod that is missing or broken is skipped with a warning. It never stops the game.

## 2. Load order

The engine mounts files in this order (CONFIRMED against the original, `analysis/mods/MOD_LOADING.md`
section 2; our `mods` folder is ours):

1. The boot, release, movie and patch packs of the install's `data` folder.
2. The loose files of the install's working folders.
3. The packs named by `mod` lines, in script order (or every mod pack, with `import_all_mods`).
4. Our `mods` folder, first entry of `load_order.txt` first.

Mount order only breaks ties. When two packs hold the same file, the pack precedence graph decides:
`set_pack_file_precedence A B` and `set_pack_file_dependency A B` add an ordered pair, and the pack
later in the resulting node order wins. A pair that would close a cycle is dropped. Without a pair
between two packs, the header type decides, then the order of mounting (`crates/ntw_formats/src/pack/precedence.rs`).

Whether a loose file in `data\` beats a pack file of the same path is **UNKNOWN** (DESIGN.md
section 3.1). Do not rely on it yet. Ship a loose override only where no pack holds the same path.

## 3. Overriding single database rows

The game's tables are read from folders named `db\<table>_tables\`. A mod changes a table by
adding files to that folder:

- Every file in the folder is read, and rows are merged by key. The first file that has a key
  holds that row. A later file's row with the same key replaces it only under the table's
  replacement rule (PROVISIONAL: MOD_LOADING.md section 3). A key that appears twice in one file
  keeps both rows, as before mods.
- An **additive** file (for example `db\units_tables\my_mod`) adds rows. A `bob_` file adds rows the
  same way, and at the same priority (the same layer) its row also replaces the row of a file that is
  not `bob_` (`Vfs::db_row_replaces`, `crates/ntw_formats/src/db_folder.rs`).
- Some tables are keyed on their first two columns together (`COLUMN_0_1_KEYED_TABLES` in the same
  file, 16 tables). A row replaces another only when both columns match.

**A table file has no column names.** The schema, meaning the column order, types and version,
lives in the code (`crates/ntw_data/src/schemas.rs`, the `db_record!` list). A mod's file must
match that schema exactly. A wrong schema gives an error (leftover bytes or a short read), never
silently shifted data. Writing these files needs a tool. The DB editor is still a planned item
(BACKLOG section 11), so today a mod ships files made by another tool.

Code never names a `db\..._tables` path itself. Everything goes through the merged reader
(the `table_path_guard` test enforces this), so a mod's files reach every reader.

## 4. Loose files and material descriptions

A loose file is a file on disk, not in a pack. The engine mounts loose folders through the same
file system, so a mod folder can hold any game file. Two hand-written formats are read this way
today: the **open campaign map text files** (section 5) and the **material description**: one text
file per material, `materials\<key>.toml`
(`crates/ntw_formats/src/material.rs`, DESIGN.md section 3.7.2). A new key adds a material. A
key that matches a game file replaces that whole description.

A description names texture *slots* (for example `diffuse`, `gloss`, `normal`). The mesh supplies
the textures for those slots. Here is a small, original example:

```toml
# materials/wet_stone.toml
[applies]
source = "rigid_model"       # which kind of mesh gets it by default
path = "rigidmodels/buildings/"

[alpha]
mode = "opaque"              # "opaque", "mask" or "blend"

[roughness]
value = 0.6                  # used when the mesh has no roughness texture
texture = "gloss.a"          # one channel of the "gloss" slot
convert = "one_minus"        # "none", "one_minus" or "specular_power"
```

Keys not shown here (`[base_colour]`, `[normal]`, `[faction_colour]`, `[baked]` and so on) are
listed in the header of `material.rs`. A description may also name a WGSL `shader` file, which
is an advanced option.

## 5. Open campaign map text files

A campaign of our own format lives in `campaigns\<name>\`. Two of its files are read today, both
in one line format, with `#` comments and blank lines skipped (`crates/ntw_formats/src/open_map.rs`):

- `black_shroud.txt`: one outline per line. A name, then at least 3 points, each `x z` in map units.
  `unveil_black_shroud(name)` in a campaign script lifts every outline of that name. A map with
  any outline starts the human player under the black shroud.
- `settlement_areas.txt`: the same form, where the name is a region key. Each outline must enclose
  an area, and its coordinates stay within ±2048. A region the file leaves out gets an outline
  built around its settlement.

Example (a made-up two-region map):

```text
# campaigns\japan_test\black_shroud.txt
shroud_kanto  10 12   14 12   14 16   10 16

# campaigns\japan_test\settlement_areas.txt
japan_kanto  10 12   14 12   14 16   10 16
```

Only these two files are read so far. The rest of a custom map (the region colour image, the
heightmap, `campaign.toml`, the settlements, factions and armies) is planned (BACKLOG section 11,
"Open campaign format"). Nothing in the model depends on the original's `.esf` map files, and the
original's importer and our own format feed the same model.

## 6. Scripts

Campaign scripts are Lua 5.1, the same version the original uses (`crates/ntw_script/src/lib.rs`).

- `require "x.y"` loads a script from the packs and loose files, the way the original's VFS does.
- At the start of a campaign the engine runs `data/all_scripted.lua`, then
  `data/campaigns/<campaign>/scripting.lua`. Those scripts register their handlers with
  `scripting.AddEventCallBack(event, function)`.
- Every registered function is called with a `context` argument when its event fires.

A small example that lifts part of the black shroud at the start of the first turn of a faction
(`FactionTurnStart` is an original event name; the `unveil_black_shroud` call is one the engine
provides and is checked against the original):

```lua
scripting.AddEventCallBack("FactionTurnStart", function(context)
  -- Lift the outline named "shroud_kanto" from black_shroud.txt when a turn starts.
  unveil_black_shroud("shroud_kanto")
end)
```

Changing a rule of the game, rather than reacting to events, is a job for the rule seams (section 7).
A Lua rule script for a seam is planned, not wired (the design is in DESIGN.md section 3.3.1).

## 7. Named rule seams

A rule the campaign model runs (how a region's population grows, for example) is called through
a named **seam**. The key of the population growth seam is `population.grow`
(`crates/ntw_sim/src/campaign/seams.rs`). An implementation is a `Maker`: it receives the rule
that comes before it in the chain and returns the rule to use. It either replaces that rule (ignores
the argument) or extends it (calls it and changes the result). Mods chain in load order.

Makers are registered by key in Rust, at start-up, by a fork of the engine. Each `(seam key,
implementation key)` pair then selects one, through `CampaignRuleRegistry::seams`. An unknown seam or
implementation is skipped with a warning and the rule before it stays in use.

A minimal Rust example for a fork (the key `my_mod.grow` is a placeholder). The rule takes the
model, the region, the population, its state, its classes and the mod writes, and returns the new
population and state (`PopulationGrow` in `seams.rs`). This maker calls the rule before it and adds
one person:

```rust
use std::sync::Arc;
use ntw_sim::campaign::mod_state::ModWrites;
use ntw_sim::campaign::population::PopulationState;
use ntw_sim::campaign::seams::PopulationGrow;
use ntw_sim::campaign::world::{CampaignModel, PopulationClassState, Region};
use ntw_sim::seam::Maker;

// Extend the original growth rule: call the rule before this one, then change its result.
let extend: Maker<PopulationGrow> = Arc::new(|prev: Arc<PopulationGrow>| {
    Arc::new(move |m: &CampaignModel, r: &Region, pop: u32, s: &PopulationState,
                   c: &[PopulationClassState], w: &mut ModWrites| {
        let (grown, next) = prev(m, r, pop, s, c, w);
        (grown + 1, next)
    }) as Arc<PopulationGrow>
});
// Registered once, at start-up; `false` if the key is already taken.
registry.population_grow.register("my_mod.grow", extend);
```

The data then selects it with a row `"population.grow", "my_mod.grow"` in a `_rule_seams` table
(`db\_rule_seams_tables\my_mod`, two strings per row). Every mod's rows are kept; the mod with the highest
priority is applied last, so it wins. The engine itself registers no implementation yet, so without a
fork a row only logs a warning.

Notes:
- Selecting seams in a `[rules]` table of `campaign.toml` is designed but not wired yet (BACKLOG section 11,
  "Replaceable systems").
- A seam must not change the model directly. It returns its changes in `ModWrites`, and state that a
  mod keeps lives in `ModState` (DESIGN.md section 3.3.1).
- Vanilla runs the original's rule in every seam, so a mod's test should check that the default
  gives the original's results.

### The seam keys

Every seam the campaign has, in the order `CampaignSeams::chains` lists them
(`crates/ntw_sim/src/campaign/seams.rs`). The "asked" column says when the model calls the rule.

| Key | What the rule decides | When it is asked |
|---|---|---|
| `population.grow` | A region's growth for one round | At the round end, per region |
| `population.class_round` | A region's population classes, before the growth | At the round end, before `population.grow` |
| `population.class_war` | A class's war factor | After a war declaration or a battle |
| `population.unrest_outcome` | What a region's classes' unrest does | At its owner's turn start |
| `director.region_transfer` | The director's region-transfer step | At a handover from a human to an AI faction |
| `director.desires` | The director's other desires | After the region-transfer step |
| `diplomacy.proposed_payment` | The cap on a payment a deal proposes | When a deal proposes a payment |
| `construction.step` | One round of a region's construction item | Each round, per construction item |
| `region.expulsion` | Which of a faction's forces leaves a region next, and where | When a faction's forces must leave a region |
| `trade.route_check` | Whether one faction can send a trade route to another | When a trade route is checked |
| `trade.raid_take` | What a commerce raid takes from one trade route | When a commerce raid takes from a route |
| `events.historical` | The round start's historical events | At the round start |
| `campaign.outcome_movie` | The movie a faction's campaign outcome plays | When a faction's campaign outcome is shown |
| `siege.attrition` | A besieged settlement's attrition | At the round start, per besieged settlement |
| `siege.fall` | Whether a besieged settlement falls to a besieging army | At its faction's turn |
| `siege.wall_damage` | The wall damage a besieging army does | At its commander's turn start |
| `siege.assault_allowed` | Whether a besieging army can assault the settlement now | When a besieging army asks to assault |
| `character.rank` | A character's rank (command stars) | When a character's rank is read |
| `capture.ai_choice` | An AI faction's loot, occupy or liberate choice | After an AI faction takes a settlement |
| `port.arrival` | Whether a navy arriving at a hostile port docks or blockades | When a navy arrives at a hostile port |
| `ambush.spring` | Whether a hidden force springs an ambush | When an enemy walks into its zone |
| `campaign.victory_state` | Whether a human faction has won or lost | When a human faction's victory conditions are checked |
| `residence.entry` | Who may go into a settlement or another force | When a character or army asks to enter a settlement or join a force |

## 8. Game limits

The original's gameplay caps are data a mod can change. Put the rows in the `_kv_rules` table
(`db\_kv_rules_tables\`, read through the merged reader). The exe never reads these keys, so they
change nothing in the original. `ntw_sim/src/limits.rs` holds the defaults, and
`ntw_data/src/kv.rs` (`game_limits`) reads the rows.

| Key | Meaning | Default |
|---|---|---|
| `unit_scale_<i>` (list) | Unit-size steps: the scale of each step, a number above 0 | 0.25, 0.5, 0.75, 1.0 |
| `max_land_units` | Land units per army, at any unit scale | 20 |
| `max_naval_units_<i>` (list) | Ships per fleet, by unit-size index | 6, 8, 10, 20 |
| `custom_battle_funds_land_<i>` (list) | Custom battle funds by army size | 5000, 10000, 14000 |
| `custom_battle_funds_naval_<i>` (list) | Custom battle funds by fleet size | 5000, 14000, 24000 |
| `max_reinforcement_units` | Reinforcement units an army brings onto the field | 20 |
| `max_residence_characters` | Characters without a force one settlement holds | 20 |
| `max_recruitment_queue` | Items one recruitment queue holds | 10 |
| `max_road_level` | The highest road level (level `n` costs `road_level_<n>_action_point_cost`) | 3 |
| `max_children` | Children a family member has | 4 |

**List keys.** A list is written as `<key>_0`, `<key>_1`, `<key>_2`, and so on, one row per index.
The reader goes up to the highest index present:

- A missing entry below the highest index keeps the original's value at that index. A mod ships
  only the entries it changes or appends.
- An entry past the original's list is appended. A run of missing entries past the original's end
  repeats the entry before it (with a warning).
- An unusable value (a number out of range, for example a unit scale of 0 or below) keeps the
  original's value, with a warning.
- Indices above 1023 are ignored, with one warning per list.
- A naval index past the list takes the list's last entry.

A single-value key with an unusable value (below 1, for a count) keeps its default, with a warning.

## 9. What is not supported yet

- A DB editor, a pack editor and a campaign map editor (planned, BACKLOG section 11).
- Lua rule scripts (planned).
- The full open campaign format (only the two text files in section 5 are read).
- Loose-file precedence against packs (UNKNOWN, section 2).

When a feature here changes, update this page in the same commit.
