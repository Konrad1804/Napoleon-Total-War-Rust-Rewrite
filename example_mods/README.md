# Example mods

Small mods that show how to change the game with data. Each folder here is one mod: its files sit
at the same paths as in the game's packs. The numbers are our own.

| mod | what it changes |
|---|---|
| `gentle_morale` | two rows of `_kv_morale`: `charge_bonus`, `waver_base_timeout` |
| `long_battles` | six rows of `_kv_fatigue`: the `threshold_*` values from `threshold_active` up to `threshold_max`, all higher and in rising order. Soldiers pass into each tired state later, so a battle wears them down more slowly |
| `deadly_volleys` | two rows of `_kv_morale`: `ume_concerned_attacked_by_projectile`, `ume_concerned_attacked_by_artillery`, both more negative. Units shot at by muskets or guns lose more morale per volley, so they waver and break sooner |
| `bigger_battles` | six rows of `_kv_rules`: `custom_battle_funds_land_0..2` and `custom_battle_funds_naval_0..2`, each about a quarter above the defaults in `ntw_sim`'s `limits.rs`. A custom battle starts with more money for each army or fleet size |
| `scarce_recruits` | two rows of `campaign_variables` (its own `key, value` layout, not a `_kv` table): `recruitment_population_cost` and `minimum_population_after_recruitment`. Each recruit takes 500 people from a region, and a region must keep 2000 behind, so recruiting stops sooner in small regions |
| `heavy_ground` | one row of `unit_movement_modifiers`, keyed by the ground type `scree`: four speed multipliers, 0.5 foot artillery, 0.4 horse artillery, 0.4 mounted, 0.6 infantry. Every class slows on scree, cavalry and horse artillery most |

## Try one

Copy the mod's folder into your `mods` folder, or start the game with `--mods example_mods` to load
all of them (`--list-mods` shows what was loaded).

## How a row override works

A table file with its **own name** in `db/<table>_tables/` is merged with the game's table by key:
only the rows it holds change. A file with the game's own name replaces the whole table. The leading
`!` is just a naming habit that keeps it apart from the game's file.

## Add an example

1. Add one line to `EXAMPLE_MODS` in `crates/ntw_data/tests/mods.rs`: folder name, table, rows.
2. Write the table file: `WRITE_EXAMPLE_MODS=1 cargo test -p ntw_data --test mods example_mods`
   (PowerShell: set `$env:WRITE_EXAMPLE_MODS=1` first).
3. Add it to the table above.

The line in step 1 handles key-value tables (`_kv_rules`, `_kv_morale`, `_kv_fatigue`). A mod of
another table needs its own row writer in that test.
