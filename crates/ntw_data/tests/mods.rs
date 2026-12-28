//! Mods seen by the game data layer: synthetic packs and folders in the OS temp folder
//! (nothing is written into the install). The `#[ignore]` tests also need the real install:
//! `cargo test -p ntw_data --test mods -- --ignored --nocapture`.

use std::path::{Path, PathBuf};

use ntw_data::campaign::CampaignVariable;
use ntw_data::kv::KvTable;
use ntw_data::{DbRecord, GameDatabase, UnitRecord, load_kv_table, load_rule_seams, load_table};
use ntw_formats::db::{DbTable, DbValue, FieldType, Schema};
use ntw_formats::db_folder::tables;
use ntw_formats::loc::Localisation;
use ntw_formats::pack::{LayerKind, ModOptions, PackFile, UserScriptSetting, Vfs};

fn temp_dir(test: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("ntw_data_mods_{}_{test}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// A PFH0 pack with the given type and files.
fn pack(pack_type: u32, files: &[(&str, Vec<u8>)]) -> Vec<u8> {
    let mut index = Vec::new();
    for (path, data) in files {
        index.extend_from_slice(&(data.len() as u32).to_le_bytes());
        index.extend_from_slice(path.as_bytes());
        index.push(0);
    }
    let mut b = b"PFH0".to_vec();
    for v in [pack_type, 0, 0, files.len() as u32, index.len() as u32] {
        b.extend_from_slice(&v.to_le_bytes());
    }
    b.extend_from_slice(&index);
    for (_, data) in files {
        b.extend_from_slice(data);
    }
    b
}

/// A `.loc` file with the given (key, text) entries.
fn loc(entries: &[(&str, &str)]) -> Vec<u8> {
    let mut b = vec![0xFF, 0xFE, b'L', b'O', b'C', 0];
    b.extend_from_slice(&1u32.to_le_bytes());
    b.extend_from_slice(&(entries.len() as u32).to_le_bytes());
    let s = |b: &mut Vec<u8>, t: &str| {
        let u: Vec<u16> = t.encode_utf16().collect();
        b.extend_from_slice(&(u.len() as u16).to_le_bytes());
        u.iter().for_each(|x| b.extend_from_slice(&x.to_le_bytes()));
    };
    for (k, t) in entries {
        s(&mut b, k);
        s(&mut b, t);
        b.push(0);
    }
    b
}

/// A `units` table (version 4) whose rows have the given (key, dev_name); other columns default.
fn units(rows: &[(&str, &str)]) -> Vec<u8> {
    let schema = UnitRecord::schema();
    let rows = rows
        .iter()
        .map(|(key, name)| {
            schema
                .fields
                .iter()
                .enumerate()
                .map(|(i, f)| match (i, f.ty) {
                    (0, _) => DbValue::Str((*key).into()),
                    (1, _) => DbValue::Str((*name).into()),
                    (_, FieldType::Str) => DbValue::Str(String::new()),
                    (_, FieldType::OptStr) => DbValue::OptStr(None),
                    (_, FieldType::Bool) => DbValue::Bool(false),
                    (_, FieldType::I32) => DbValue::I32(0),
                    (_, FieldType::F32) => DbValue::F32(0.0),
                    (_, FieldType::U16) => DbValue::U16(0),
                })
                .collect()
        })
        .collect();
    DbTable { version: 4, has_version_marker: true, flag: 1, rows }.to_bytes(&schema).unwrap()
}

fn script(text: &str, mods_dir: Option<&Path>) -> ModOptions {
    ModOptions { user_script: UserScriptSetting::Text(text.into()), mods_dir: mods_dir.map(Path::to_path_buf) }
}

fn dev_name(t: &ntw_data::Table<UnitRecord>, key: &str) -> String {
    t.get(key).map(|u| u.dev_name.clone()).unwrap_or_default()
}

/// A synthetic install plus original-style mod packs: one overrides a DB row and one loc
/// string, and the game data layer (`load_table`, `Localisation`) sees it.
#[test]
fn synthetic_mod_overrides_row_and_string() {
    let root = temp_dir("synthetic");
    let data = root.join("data");
    std::fs::create_dir_all(&data).unwrap();
    std::fs::write(
        data.join("data.pack"),
        pack(1, &[("db\\units_tables\\units", units(&[("unit_a", "Vanilla A"), ("unit_b", "Vanilla B")]))]),
    )
    .unwrap();
    std::fs::write(
        data.join("local_en.pack"),
        pack(1, &[("text\\localisation.loc", loc(&[("greeting", "Hello"), ("bye", "Goodbye")]))]),
    )
    .unwrap();
    // Original style 1: the whole table / loc file replaced at the same path.
    std::fs::write(
        data.join("full_mod.pack"),
        pack(
            3,
            &[
                ("db\\units_tables\\units", units(&[("unit_a", "Full A"), ("unit_b", "Full B")])),
                ("text\\localisation.loc", loc(&[("greeting", "Bonjour"), ("bye", "Goodbye")])),
                // The original only opens localisation.loc and ui.loc: this one is ignored.
                ("text\\full_mod.loc", loc(&[("bye", "IGNORED")])),
            ],
        ),
    )
    .unwrap();
    // Style 2: a differently named table file that only carries the changed row (merged).
    std::fs::write(data.join("row_mod.pack"), pack(3, &[("db\\units_tables\\!row_mod", units(&[("unit_b", "Row B")]))]))
        .unwrap();
    // The same, named bob_*: on equal priority its rows replace earlier ones.
    std::fs::write(data.join("bob_mod.pack"), pack(3, &[("db\\units_tables\\bob_rows", units(&[("unit_b", "Bob B")]))]))
        .unwrap();

    // Vanilla: no mod lines, nothing changes.
    let (vfs, _) = Vfs::open_with_mods(&data, &script("", None)).unwrap();
    let t = load_table::<UnitRecord>(&vfs, &mut Vec::new()).unwrap();
    assert_eq!((dev_name(&t, "unit_a"), dev_name(&t, "unit_b")), ("Vanilla A".into(), "Vanilla B".into()));
    assert_eq!(Localisation::from_vfs(&vfs).unwrap().get("greeting"), Some("Hello"));

    // Row replacement: a mod file's row beats the vanilla row with the same key.
    let (vfs, _) = Vfs::open_with_mods(&data, &script("mod row_mod.pack;", None)).unwrap();
    let t = load_table::<UnitRecord>(&vfs, &mut Vec::new()).unwrap();
    assert_eq!((dev_name(&t, "unit_a"), dev_name(&t, "unit_b")), ("Vanilla A".into(), "Row B".into()));
    assert_eq!(t.len(), 2, "the overridden row is not duplicated");

    // Both mods active: same pack type, so the row read first (full_mod's `units`) stays.
    let (vfs, report) = Vfs::open_with_mods(&data, &script("mod \"full_mod.pack\";\nmod \"row_mod.pack\";", None)).unwrap();
    assert!(report.warnings.is_empty(), "{:?}", report.warnings);
    let mut warnings = Vec::new();
    let t = load_table::<UnitRecord>(&vfs, &mut warnings).unwrap();
    // These packs carry no `unit_class` / `unit_category`: each is one "not found" warning, and no row is dropped.
    assert!(warnings.iter().all(|w| w.contains("is not found")), "{warnings:?}");
    assert_eq!(dev_name(&t, "unit_a"), "Full A", "whole-table replacement");
    assert_eq!(dev_name(&t, "unit_b"), "Full B", "equal priority: the first row stays");
    assert_eq!(t.len(), 2);
    // ... unless the later file is named bob_*.
    let (vfs, _) = Vfs::open_with_mods(&data, &script("mod full_mod.pack;\nmod bob_mod.pack;", None)).unwrap();
    let t = load_table::<UnitRecord>(&vfs, &mut Vec::new()).unwrap();
    assert_eq!(dev_name(&t, "unit_b"), "Bob B");
    let text = Localisation::from_vfs(&vfs).unwrap();
    assert_eq!((text.get("greeting"), text.get("bye")), (Some("Bonjour"), Some("Goodbye")));

    // Our mods folder: a loose .loc with only the changed string, and a broken table that is skipped.
    let mods = root.join("mods");
    std::fs::create_dir_all(mods.join("easy").join("text")).unwrap();
    std::fs::create_dir_all(mods.join("easy").join("db").join("units_tables")).unwrap();
    std::fs::write(mods.join("easy").join("text").join("easy.loc"), loc(&[("bye", "Ciao")])).unwrap();
    std::fs::write(mods.join("easy").join("db").join("units_tables").join("broken"), b"not a table").unwrap();
    let (vfs, _) = Vfs::open_with_mods(&data, &script("mod full_mod.pack", Some(&mods))).unwrap();
    assert_eq!(vfs.origin("text/easy.loc").unwrap().kind, LayerKind::ModsFolder);
    let text = Localisation::from_vfs(&vfs).unwrap();
    assert_eq!((text.get("greeting"), text.get("bye")), (Some("Bonjour"), Some("Ciao")));
    let mut warnings = Vec::new();
    let t = load_table::<UnitRecord>(&vfs, &mut warnings).unwrap();
    assert_eq!(dev_name(&t, "unit_a"), "Full A");
    // The broken file is the one warning about units' own table; the two missing key tables add theirs.
    let broken: Vec<&String> = warnings.iter().filter(|w| !w.contains("is not found")).collect();
    assert_eq!(broken.len(), 1, "{warnings:?}");
    assert!(broken[0].contains("broken"));
}

/// Every `load_table` read of `units` (the database, the frontend's army setup, tools) leaves out a
/// row whose #14 names no `region_unit_resources` key, with one warning (`0x00EDC000`); a known,
/// empty or absent #14 keeps the row. A #14 with no `region_unit_resources` table fails the read.
#[test]
fn load_table_drops_units_naming_an_unknown_unit_resource() {
    let schema = UnitRecord::schema();
    // `units` #14 (`recruitment_scope`) set per row.
    let units_with = |rows: &[(&str, Option<&str>)]| {
        let names: Vec<(&str, &str)> = rows.iter().map(|(k, _)| (*k, *k)).collect();
        let mut t = DbTable::read(&units(&names), &schema).unwrap();
        for (row, (_, scope)) in t.rows.iter_mut().zip(rows) {
            row[14] = DbValue::OptStr(scope.map(Into::into));
        }
        t.to_bytes(&schema).unwrap()
    };
    let resources = {
        let schema = ntw_data::campaign::RegionUnitResourceRecord::schema();
        let rows = vec![vec![DbValue::Str("horses".into()), DbValue::Str("Horses".into())]];
        DbTable { version: 0, has_version_marker: false, flag: 1, rows }.to_bytes(&schema).unwrap()
    };
    let rows = [("known", Some("horses")), ("typo", Some("hroses")), ("none", None), ("empty", Some(""))];
    let root = temp_dir("unit_resource");
    let data = root.join("data");
    std::fs::create_dir_all(&data).unwrap();
    std::fs::write(
        data.join("data.pack"),
        pack(1, &[("db\\units_tables\\units", units_with(&rows)), ("db\\region_unit_resources_tables\\region_unit_resources", resources)]),
    )
    .unwrap();
    let (vfs, _) = Vfs::open_with_mods(&data, &script("", None)).unwrap();
    let mut warnings = Vec::new();
    let t = load_table::<UnitRecord>(&vfs, &mut warnings).unwrap();
    assert_eq!(t.iter().map(|u| u.key.as_str()).collect::<Vec<_>>(), ["known", "none", "empty"]);
    // This pack has no `unit_class` / `unit_category` either: those two are "not found" warnings only.
    let dropped: Vec<&String> = warnings.iter().filter(|w| w.contains("dropped")).collect();
    assert_eq!(dropped.len(), 1, "{warnings:?}");
    assert!(dropped[0].contains("\"typo\"") && dropped[0].contains("\"hroses\""), "{warnings:?}");

    // No `region_unit_resources`: a #14 cannot be checked, so the read fails (no row is kept unchecked).
    let bare = root.join("bare");
    std::fs::create_dir_all(&bare).unwrap();
    std::fs::write(bare.join("data.pack"), pack(1, &[("db\\units_tables\\units", units_with(&rows))])).unwrap();
    let (vfs, _) = Vfs::open_with_mods(&bare, &script("", None)).unwrap();
    assert!(load_table::<UnitRecord>(&vfs, &mut Vec::new()).is_err());
    let _ = std::fs::remove_dir_all(&root);
}

/// Every `load_table` read of `units` also leaves out a row whose #3 (`unit_class`) or #2 (`category`)
/// is not a key of its table (`0x00EDC000`), with one warning per row. A key the mod added to the table
/// is kept. With a key table missing, nothing is checked against it, and that is one "not found" warning.
#[test]
fn load_table_drops_units_naming_an_unknown_class_or_category() {
    let schema = UnitRecord::schema();
    // `units` rows as (key, category, unit_class): #2 and #3 set per row.
    let units_with = |rows: &[(&str, &str, &str)]| {
        let names: Vec<(&str, &str)> = rows.iter().map(|(k, _, _)| (*k, *k)).collect();
        let mut t = DbTable::read(&units(&names), &schema).unwrap();
        for (row, (_, category, class)) in t.rows.iter_mut().zip(rows) {
            row[2] = DbValue::Str((*category).into());
            row[3] = DbValue::Str((*class).into());
        }
        t.to_bytes(&schema).unwrap()
    };
    // A key table: one row per key, the other columns empty.
    let key_table = |schema: &Schema, keys: &[&str]| {
        let rows = keys
            .iter()
            .map(|k| schema.fields.iter().enumerate().map(|(i, _)| DbValue::Str(if i == 0 { (*k).into() } else { String::new() })).collect())
            .collect();
        DbTable { version: 0, has_version_marker: false, flag: 1, rows }.to_bytes(schema).unwrap()
    };
    let classes = key_table(&ntw_data::UnitClassRecord::schema(), &["infantry_line", "mod_skirmish"]);
    let categories = key_table(&ntw_data::UnitCategoryRecord::schema(), &["infantry", "mod_naval"]);
    let rows = [
        ("known", "infantry", "infantry_line"),
        ("mod_own", "mod_naval", "mod_skirmish"),
        ("bad_class", "infantry", "infantry_lin"),
        ("bad_category", "infantr", "infantry_line"),
    ];
    let root = temp_dir("unit_class");
    let data = root.join("data");
    std::fs::create_dir_all(&data).unwrap();
    std::fs::write(
        data.join("data.pack"),
        pack(1, &[
            ("db\\units_tables\\units", units_with(&rows)),
            ("db\\unit_class_tables\\unit_class", classes),
            ("db\\unit_category_tables\\unit_category", categories),
        ]),
    )
    .unwrap();
    let (vfs, _) = Vfs::open_with_mods(&data, &script("", None)).unwrap();
    let mut warnings = Vec::new();
    let t = load_table::<UnitRecord>(&vfs, &mut warnings).unwrap();
    assert_eq!(t.iter().map(|u| u.key.as_str()).collect::<Vec<_>>(), ["known", "mod_own"]);
    assert_eq!(warnings.len(), 2, "{warnings:?}");
    assert!(warnings[0].contains("\"bad_class\"") && warnings[0].contains("\"infantry_lin\""), "{warnings:?}");
    assert!(warnings[1].contains("\"bad_category\"") && warnings[1].contains("\"infantr\""), "{warnings:?}");

    // No `unit_class` / `unit_category` table: nothing is checked against it, one warning each, no row dropped.
    let bare = root.join("bare");
    std::fs::create_dir_all(&bare).unwrap();
    std::fs::write(bare.join("data.pack"), pack(1, &[("db\\units_tables\\units", units_with(&rows))])).unwrap();
    let (vfs, _) = Vfs::open_with_mods(&bare, &script("", None)).unwrap();
    let mut warnings = Vec::new();
    let t = load_table::<UnitRecord>(&vfs, &mut warnings).unwrap();
    assert_eq!(t.len(), 4);
    assert_eq!(warnings.len(), 2, "{warnings:?}");
    assert!(warnings.iter().all(|w| w.contains("is not found")), "{warnings:?}");
    let _ = std::fs::remove_dir_all(&root);
}

fn install_data_dir() -> PathBuf {
    std::env::var_os("NTW_DATA_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\Program Files (x86)\Steam\steamapps\common\Napoleon Total War\data"))
}

/// With no mods active, the install loads exactly as before mod support: every file that the
/// old packs-only VFS showed comes from the same pack with the same bytes, the new loose layer
/// adds only files no pack has, and the database is identical.
#[test]
#[ignore]
fn vanilla_install_unchanged_without_mods() {
    let data = install_data_dir();
    let (vfs, report) = Vfs::open_with_mods(&data, &ModOptions::vanilla()).unwrap();
    assert!(report.warnings.is_empty(), "{:?}", report.warnings);
    let plain = Vfs::open_install(&data).unwrap();
    assert_eq!(vfs.list(""), plain.list(""));

    // The pre-mod-support VFS: the vanilla packs only, in type + name order.
    let packs: Vec<PackFile> = plain.packs().iter().map(|p| PackFile::open(p.path()).unwrap()).collect();
    let old = Vfs::from_packs(packs);
    for path in old.list("") {
        let (a, _) = old.find(path).unwrap();
        let (b, _) = vfs.find(path).unwrap_or_else(|| panic!("{path} no longer comes from a pack"));
        assert_eq!(a.path(), b.path(), "{path}");
    }
    let loose_only = vfs.len() - old.len();
    println!("{} pack paths unchanged, {loose_only} loose-only files added", old.len());
    assert!(vfs.layers().iter().all(|l| !l.kind.is_mod()));

    let a = GameDatabase::from_vfs(&old).unwrap();
    let b = GameDatabase::from_vfs(&vfs).unwrap();
    assert_eq!(a.units, b.units);
    assert_eq!(a.unit_stats_land, b.unit_stats_land);
    assert_eq!(a.projectiles, b.projectiles);
    assert_eq!(a.factions, b.factions);
    assert_eq!(a.regions, b.regions);
    assert_eq!(a.technologies, b.technologies);
    assert_eq!(a.projectile_explosions, b.projectile_explosions);
    assert_eq!(a.projectile_impacts, b.projectile_impacts);
    assert_eq!(a.projectile_trails, b.projectile_trails);
    assert!(!b.projectile_trails.into_rows().is_empty(), "the fx tables load through the merged view");
    assert_eq!(a.kv_rules.table.entries(), b.kv_rules.table.entries());
    assert!(b.load_warnings.is_empty());
    assert_eq!(Localisation::from_vfs(&old).unwrap(), Localisation::from_vfs(&vfs).unwrap());
}

/// The real install plus a synthetic mod (an absolute-path `mod` line to a temp pack): one
/// unit row and one loc string change, and the full `GameDatabase` sees them.
#[test]
#[ignore]
fn install_with_synthetic_mod_pack() {
    let data = install_data_dir();
    let plain = Vfs::open_install(&data).unwrap();
    let vanilla = GameDatabase::from_vfs(&plain).unwrap();
    let key = "Inf_Line_Austrian_German_Fusiliers";

    // A one-row units file made from the vanilla row with a new dev_name.
    let schema = UnitRecord::schema();
    let raw = DbTable::read(&plain.read("db/units_tables/units").unwrap(), &schema).unwrap();
    let mut row = raw.rows.iter().find(|r| r[0].as_str() == Some(key)).unwrap().clone();
    row[1] = DbValue::Str("Modded Fusiliers".into());
    let one = DbTable { rows: vec![row], ..raw }.to_bytes(&schema).unwrap();
    // The full localisation.loc with one string changed (whole-file replacement, as in the original).
    let loc_bytes = plain.read("text/localisation.loc").unwrap();
    let mut file = ntw_formats::loc::LocFile::read(&loc_bytes).unwrap();
    let loc_key = file.entries[0].key.clone();
    file.entries[0].text = "MODDED TEXT".into();
    let entries: Vec<(&str, &str)> = file.entries.iter().map(|e| (e.key.as_str(), e.text.as_str())).collect();

    let root = temp_dir("install_mod");
    let mod_pack = root.join("test_mod.pack");
    std::fs::write(
        &mod_pack,
        pack(3, &[("db\\units_tables\\!test_mod_units", one), ("text\\localisation.loc", loc(&entries))]),
    )
    .unwrap();
    let opts = script(&format!("mod \"{}\";\nmod \"not_installed.pack\";", mod_pack.display()), None);
    let (vfs, report) = Vfs::open_with_mods(&data, &opts).unwrap();
    println!("{}", report.render(&vfs).lines().take(20).collect::<Vec<_>>().join("\n"));
    assert_eq!(report.warnings.len(), 1, "the missing pack is skipped with a warning");
    let modded = GameDatabase::from_vfs(&vfs).unwrap();
    assert_eq!(modded.unit(key).unwrap().dev_name, "Modded Fusiliers");
    assert_eq!(modded.units.len(), vanilla.units.len());
    assert_eq!(modded.unit_stats_land, vanilla.unit_stats_land);
    let text = Localisation::from_vfs(&vfs).unwrap();
    assert_eq!(text.get(&loc_key), Some("MODDED TEXT"));
}

/// polish19: the game database reads `region_unit_resources` once (the
/// campaign tables and the `units` resource check `0x00EDC000` share it), so a mod's broken file of
/// that table is one load warning, not one per read.
#[test]
#[ignore]
fn broken_mod_unit_resource_file_warns_once() {
    let data = install_data_dir();
    let root = temp_dir("install_broken_resources");
    let mod_pack = root.join("broken_resources.pack");
    std::fs::write(&mod_pack, pack(3, &[("db\\region_unit_resources_tables\\!broken_resources", b"not a table".to_vec())])).unwrap();
    let (vfs, _) = Vfs::open_with_mods(&data, &script(&format!("mod \"{}\";", mod_pack.display()), None)).unwrap();
    let db = GameDatabase::from_vfs(&vfs).unwrap();
    let broken: Vec<&String> = db.load_warnings.iter().filter(|w| w.contains("!broken_resources")).collect();
    assert_eq!(broken.len(), 1, "{:?}", db.load_warnings);
    assert!(!db.campaign.region_unit_resources.is_empty(), "the vanilla file still reads");
    let _ = std::fs::remove_dir_all(&root);
}

/// A `uniforms` table with the given (uniform, faction, variant, unit) rows.
fn uniforms(rows: &[(&str, &str, &str, &str)]) -> Vec<u8> {
    let rows = rows.iter().map(|r| [r.0, r.1, r.2, r.3].iter().map(|s| DbValue::Str((*s).into())).collect()).collect();
    DbTable { version: 1, has_version_marker: true, flag: 1, rows }.to_bytes(&ntw_data::UniformRecord::schema()).unwrap()
}

/// Review fix: a mod `uniforms` row under a new uniform key replaces the vanilla row of the same unit and
/// faction, because the table merges on faction + unit (the exe loader's key, `0x00FC05B0`), not on #0.
#[test]
fn mod_uniform_with_a_new_key_overrides_the_unit_picture() {
    let root = temp_dir("uniforms");
    let data = root.join("data");
    std::fs::create_dir_all(&data).unwrap();
    let vanilla = uniforms(&[("Britain_A", "britain", "Vanilla_A", "unit_a"), ("Britain_B", "britain", "Vanilla_B", "unit_b")]);
    std::fs::write(data.join("data.pack"), pack(1, &[("db\\uniforms_tables\\uniforms", vanilla)])).unwrap();
    let modded = uniforms(&[("Britain_A_Modded", "britain", "Mod_A", "unit_a")]);
    std::fs::write(data.join("row_mod.pack"), pack(3, &[("db\\uniforms_tables\\!row_mod", modded)])).unwrap();

    let (vfs, _) = Vfs::open_with_mods(&data, &script("", None)).unwrap();
    let pictures = ntw_data::UnitPictures::load(&vfs, &mut Vec::new()).unwrap();
    assert_eq!(pictures.icon(None, "unit_a", "britain"), "data/ui/units/icons/Vanilla_A_icon");

    let (vfs, _) = Vfs::open_with_mods(&data, &script("mod row_mod.pack;", None)).unwrap();
    let mut warnings = Vec::new();
    let pictures = ntw_data::UnitPictures::load(&vfs, &mut warnings).unwrap();
    assert!(warnings.is_empty(), "{warnings:?}");
    assert_eq!(pictures.icon(None, "unit_a", "britain"), "data/ui/units/icons/Mod_A_icon", "the mod row wins");
    assert_eq!(pictures.icon(None, "unit_b", "britain"), "data/ui/units/icons/Vanilla_B_icon", "other rows stay");

    // No uniforms at all: every unit falls back to its own model, with one warning.
    let empty = root.join("empty");
    std::fs::create_dir_all(&empty).unwrap();
    std::fs::write(empty.join("data.pack"), pack(1, &[])).unwrap();
    let (vfs, _) = Vfs::open_with_mods(&empty, &script("", None)).unwrap();
    let mut warnings = Vec::new();
    let pictures = ntw_data::UnitPictures::load(&vfs, &mut warnings).unwrap();
    assert_eq!(pictures.icon(None, "unit_a", "britain"), "");
    assert_eq!(warnings.len(), 1, "{warnings:?}");
}

/// A `units_to_groupings_military_permissions` table with the given (unit, grouping) rows.
fn unit_groupings(rows: &[(&str, &str)]) -> Vec<u8> {
    let rows = rows.iter().map(|r| vec![DbValue::Str(r.0.into()), DbValue::Str(r.1.into())]).collect();
    let schema = ntw_data::campaign::UnitGroupingPermission::schema();
    DbTable { version: 0, has_version_marker: false, flag: 1, rows }.to_bytes(&schema).unwrap()
}

/// Review fix: `units_to_groupings_military_permissions` merges on unit + grouping (the loader `0x00DC11A0`
/// hashes #0 with #1 appended), so a mod row for a unit already in another grouping adds a row instead of
/// replacing the unit's rows, and a repeated unit + grouping overrides that one row.
#[test]
fn mod_unit_grouping_rows_merge_on_unit_and_grouping() {
    let root = temp_dir("unit_groupings");
    let data = root.join("data");
    std::fs::create_dir_all(&data).unwrap();
    let table = "db\\units_to_groupings_military_permissions_tables\\";
    let vanilla = unit_groupings(&[("unit_a", "euro_group"), ("unit_a", "ottoman_group"), ("unit_b", "euro_group")]);
    std::fs::write(data.join("data.pack"), pack(1, &[(&format!("{table}units_to_groupings_military_permissions"), vanilla)])).unwrap();
    let modded = unit_groupings(&[("unit_a", "euro_group"), ("unit_a", "eastern_group")]);
    std::fs::write(data.join("row_mod.pack"), pack(3, &[(&format!("{table}!row_mod"), modded)])).unwrap();

    let (vfs, _) = Vfs::open_with_mods(&data, &script("mod row_mod.pack;", None)).unwrap();
    let mut warnings = Vec::new();
    let t = load_table::<ntw_data::campaign::UnitGroupingPermission>(&vfs, &mut warnings).unwrap();
    assert!(warnings.is_empty(), "{warnings:?}");
    let rows: Vec<(&str, &str)> = t.iter().map(|r| (r.unit.as_str(), r.grouping.as_str())).collect();
    assert_eq!(
        rows,
        [("unit_a", "euro_group"), ("unit_a", "ottoman_group"), ("unit_b", "euro_group"), ("unit_a", "eastern_group")],
        "both groupings of unit_a survive, the repeated pair is one row, the mod's new pair is added"
    );
    assert_eq!(t.get("unit_a").map(|r| r.grouping.as_str()), Some("euro_group"), "lookups stay on the unit");
}

/// A `trait_attribute_effects` table with the given (level, attribute, value) rows.
fn trait_attributes(rows: &[(&str, &str, i32)]) -> Vec<u8> {
    let rows = rows.iter().map(|r| vec![DbValue::Str(r.0.into()), DbValue::Str(r.1.into()), DbValue::I32(r.2)]).collect();
    let schema = ntw_data::effects::TraitAttributeEffect::schema();
    DbTable { version: 0, has_version_marker: false, flag: 1, rows }.to_bytes(&schema).unwrap()
}

/// The 16 tables of the exe's loader 0x00DBDB90 (`COLUMN_0_1_KEYED_TABLES`) merge on columns 0 + 1
/// (0x004F1200 at 0x00DBE511): a mod row sharing only column 0 with a vanilla row is added beside it,
/// and a row repeating both columns replaces that one row when its pack wins (a mod pack beats the
/// release pack; of two mod packs, the one the user script names first).
#[test]
fn mod_rows_of_the_pair_keyed_loader_merge_on_columns_0_and_1() {
    let root = temp_dir("pair_keyed");
    let data = root.join("data");
    std::fs::create_dir_all(&data).unwrap();
    let table = "db\\trait_attribute_effects_tables\\";
    let vanilla = trait_attributes(&[("lvl_a", "research", 1), ("lvl_a", "zeal", 2), ("lvl_b", "research", 4)]);
    std::fs::write(data.join("data.pack"), pack(1, &[(&format!("{table}trait_attribute_effects"), vanilla)])).unwrap();
    let first = trait_attributes(&[("lvl_a", "research", 5), ("lvl_a", "command", 3)]);
    std::fs::write(data.join("first.pack"), pack(3, &[(&format!("{table}first"), first)])).unwrap();
    let second = trait_attributes(&[("lvl_a", "command", 9), ("lvl_b", "zeal", 6)]);
    std::fs::write(data.join("second.pack"), pack(3, &[(&format!("{table}second"), second)])).unwrap();

    let (vfs, _) = Vfs::open_with_mods(&data, &script("mod first.pack;\nmod second.pack;", None)).unwrap();
    let mut warnings = Vec::new();
    let t = load_table::<ntw_data::effects::TraitAttributeEffect>(&vfs, &mut warnings).unwrap();
    assert!(warnings.is_empty(), "{warnings:?}");
    let mut rows: Vec<(&str, &str, i32)> = t.iter().map(|r| (r.level_key.as_str(), r.attribute.as_str(), r.value)).collect();
    rows.sort_unstable();
    assert_eq!(
        rows,
        [
            ("lvl_a", "command", 3),
            ("lvl_a", "research", 5),
            ("lvl_a", "zeal", 2),
            ("lvl_b", "research", 4),
            ("lvl_b", "zeal", 6),
        ],
        "rows sharing column 0 are all kept; a repeated level + attribute is one row, from the winning pack"
    );
}

/// `_rule_seams`: every row of every file is kept (implementations chain, so the same seam is not merged
/// by key), the winning pack's (the first mounted) last, as the last one applied is in force; no file
/// gives no rows.
#[test]
fn rule_seam_rows_keep_every_file_in_order() {
    let root = temp_dir("rule_seams");
    let table = |rows: &[(&str, &str)]| {
        let schema = ntw_formats::db::Schema::new().field(FieldType::Str).field(FieldType::Str);
        let rows = rows.iter().map(|(s, i)| vec![DbValue::Str((*s).into()), DbValue::Str((*i).into())]).collect();
        DbTable { version: 0, has_version_marker: false, flag: 1, rows }.to_bytes(&schema).unwrap()
    };
    std::fs::write(
        root.join("a.pack"),
        pack(3, &[("db\\_rule_seams_tables\\first", table(&[("population.grow", "a"), ("x.y", "b")]))]),
    )
    .unwrap();
    std::fs::write(
        root.join("b.pack"),
        pack(3, &[("db\\_rule_seams_tables\\second", table(&[("population.grow", "c")]))]),
    )
    .unwrap();
    let mut warnings = Vec::new();
    let mut vfs = Vfs::new();
    assert!(load_rule_seams(&vfs, &mut warnings).unwrap().is_empty());
    vfs.mount(PackFile::open(root.join("a.pack")).unwrap());
    vfs.mount(PackFile::open(root.join("b.pack")).unwrap());
    let rows = load_rule_seams(&vfs, &mut warnings).unwrap();
    let rows: Vec<(&str, &str)> = rows.iter().map(|(s, i)| (s.as_str(), i.as_str())).collect();
    assert_eq!(rows, [("population.grow", "c"), ("population.grow", "a"), ("x.y", "b")]);
    assert!(warnings.is_empty(), "{warnings:?}");
    let _ = std::fs::remove_dir_all(&root);
}

type Rows = &'static [(&'static str, f32)];

/// The example mods in the repo's `example_mods/` folder (its README says how to add one): the
/// mod's folder name, its table, and the rows its table file holds. The values are our own.
const EXAMPLE_MODS: &[(&str, &str, Rows)] =
    &[
        ("gentle_morale", "_kv_morale", &[("charge_bonus", 7.0), ("waver_base_timeout", 45.0)]),
        (
            "long_battles",
            "_kv_fatigue",
            &[
                ("threshold_active", 3000.0),
                ("threshold_winded", 6000.0),
                ("threshold_tired", 12000.0),
                ("threshold_very_tired", 18000.0),
                ("threshold_exhausted", 36000.0),
                ("threshold_max", 45000.0),
            ],
        ),
        (
            "deadly_volleys",
            "_kv_morale",
            &[("ume_concerned_attacked_by_projectile", -6.0), ("ume_concerned_attacked_by_artillery", -10.0)],
        ),
        (
            "bigger_battles",
            "_kv_rules",
            &[
                ("custom_battle_funds_land_0", 6250.0),
                ("custom_battle_funds_land_1", 12500.0),
                ("custom_battle_funds_land_2", 17500.0),
                ("custom_battle_funds_naval_0", 6250.0),
                ("custom_battle_funds_naval_1", 17500.0),
                ("custom_battle_funds_naval_2", 30000.0),
            ],
        ),
    ];

/// A key-value table file (`_kv_morale` and friends): string key, float value.
fn kv(rows: &[(&str, f32)]) -> Vec<u8> {
    let rows = rows.iter().map(|(k, v)| vec![DbValue::Str((*k).into()), DbValue::F32(*v)]).collect();
    DbTable { version: 0, has_version_marker: false, flag: 1, rows }.to_bytes(&KvTable::schema()).unwrap()
}

/// Checks example mod `name`'s committed table file (`db/<table>_tables/!<name>`) against `rows_bytes`,
/// rewriting it first under `WRITE_EXAMPLE_MODS=1`. Then builds a temporary install: `data/data.pack`
/// holds `vanilla` as the table, and the mod's file sits in a mods folder. Returns the install's root
/// (`data` and `mods` inside it); the caller removes it.
fn example_mod_install(name: &str, table: &str, rows_bytes: Vec<u8>, vanilla: Vec<u8>) -> PathBuf {
    let file = Path::new("db").join(format!("{table}_tables")).join(format!("!{name}"));
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../example_mods").join(name).join(&file);
    if std::env::var_os("WRITE_EXAMPLE_MODS").is_some() {
        std::fs::create_dir_all(source.parent().unwrap()).unwrap();
        std::fs::write(&source, &rows_bytes).unwrap();
    }
    let bytes = std::fs::read(&source).unwrap_or_else(|e| panic!("{}: {e}", source.display()));
    assert_eq!(bytes, rows_bytes, "{name}: the committed file differs from its rows");

    let root = temp_dir(name);
    let data = root.join("data");
    std::fs::create_dir_all(&data).unwrap();
    let path = format!("db\\{table}_tables\\{table}");
    std::fs::write(data.join("data.pack"), pack(1, &[(&path, vanilla)])).unwrap();
    let installed = root.join("mods").join(name).join(&file);
    std::fs::create_dir_all(installed.parent().unwrap()).unwrap();
    std::fs::write(installed, bytes).unwrap();
    root
}

/// Each example mod, alone in a mods folder (as `--mods` reads one) over made-up vanilla rows,
/// changes exactly its own rows; without it nothing changes.
/// `WRITE_EXAMPLE_MODS=1` rewrites the mods' table files from [`EXAMPLE_MODS`].
#[test]
fn example_mods_change_only_their_rows() {
    for &(name, table, rows) in EXAMPLE_MODS {
        // Made-up vanilla: the mod's keys plus one it does not touch.
        let vanilla: Vec<(&str, f32)> = rows.iter().map(|(k, _)| (*k, 1.0)).chain([("untouched_key", 2.0)]).collect();
        let root = example_mod_install(name, table, kv(rows), kv(&vanilla));
        let data = root.join("data");
        let mods = root.join("mods");

        let read = |mods_dir: Option<&Path>| {
            let (vfs, report) = Vfs::open_with_mods(&data, &script("", mods_dir)).unwrap();
            let mut warnings = report.warnings;
            let t = load_kv_table(&vfs, table, &mut warnings).unwrap();
            assert!(warnings.is_empty(), "{name}: {warnings:?}");
            t.entries().to_vec()
        };
        let owned = |rows: &[(&str, f32)]| rows.iter().map(|(k, v)| ((*k).to_owned(), *v)).collect::<Vec<_>>();
        assert_eq!(read(None), owned(&vanilla), "{name}: nothing changes without the mod");
        let expected: Vec<(&str, f32)> = rows.iter().copied().chain([("untouched_key", 2.0)]).collect();
        assert_eq!(read(Some(&mods)), owned(&expected), "{name}: only its rows change");
        let _ = std::fs::remove_dir_all(&root);
    }
}

/// A `campaign_variables` table file: `key` (`s`) and `value` (`f`), the table's own layout. It is
/// key-value like `kv` above, but its record is [`CampaignVariable`], so it needs its own writer.
fn campaign_variables(rows: &[(&str, f32)]) -> Vec<u8> {
    let rows = rows.iter().map(|(k, v)| vec![DbValue::Str((*k).into()), DbValue::F32(*v)]).collect();
    DbTable { version: 0, has_version_marker: false, flag: 1, rows }.to_bytes(&CampaignVariable::schema()).unwrap()
}

/// The `scarce_recruits` example mod's rows (`campaign_variables`): a recruit takes 500 population
/// and must leave 2000 behind. Written by `WRITE_EXAMPLE_MODS=1`, like [`EXAMPLE_MODS`].
const SCARCE_RECRUITS: &[(&str, f32)] = &[("recruitment_population_cost", 500.0), ("minimum_population_after_recruitment", 2000.0)];

/// `scarce_recruits` alone in a mods folder over made-up vanilla variables: its two rows change, the
/// others stay, and without it nothing changes.
#[test]
fn scarce_recruits_changes_only_its_two_variables() {
    let (name, table) = ("scarce_recruits", "campaign_variables");
    let vanilla = [("recruitment_population_cost", 0.0), ("minimum_population_after_recruitment", 0.0), ("untouched_key", 2.0)];
    let root = example_mod_install(name, table, campaign_variables(SCARCE_RECRUITS), campaign_variables(&vanilla));
    let data = root.join("data");
    let mods = root.join("mods");

    let read = |mods_dir: Option<&Path>| {
        let (vfs, report) = Vfs::open_with_mods(&data, &script("", mods_dir)).unwrap();
        let mut warnings = report.warnings;
        let t = load_table::<CampaignVariable>(&vfs, &mut warnings).unwrap();
        assert!(warnings.is_empty(), "{name}: {warnings:?}");
        t.iter().map(|v| (v.key.clone(), v.value)).collect::<Vec<_>>()
    };
    let owned = |rows: &[(&str, f32)]| rows.iter().map(|(k, v)| ((*k).to_owned(), *v)).collect::<Vec<_>>();
    assert_eq!(read(None), owned(&vanilla), "{name}: nothing changes without the mod");
    let expected: Vec<(&str, f32)> = SCARCE_RECRUITS.iter().copied().chain([("untouched_key", 2.0)]).collect();
    assert_eq!(read(Some(&mods)), owned(&expected), "{name}: only its two variables change");
    let _ = std::fs::remove_dir_all(&root);
}

/// A `unit_movement_modifiers` table file: a ground-type name (`s`) and its four speed multipliers
/// (`f`, in the order of `MovementClass::column`: foot artillery, horse artillery, mounted, infantry).
fn movement_modifiers(rows: &[(&str, [f32; 4])]) -> Vec<u8> {
    let rows = rows
        .iter()
        .map(|(name, speeds)| std::iter::once(DbValue::Str((*name).into())).chain(speeds.iter().map(|v| DbValue::F32(*v))).collect())
        .collect();
    let schema = Schema::from_codes("s,f,f,f,f").unwrap();
    DbTable { version: 0, has_version_marker: false, flag: 1, rows }.to_bytes(&schema).unwrap()
}

/// The `heavy_ground` example mod's row (`unit_movement_modifiers`): on `scree` every class moves at
/// 0.5 (foot artillery), 0.4 (horse artillery), 0.4 (mounted) and 0.6 (infantry) of its speed.
/// Written by `WRITE_EXAMPLE_MODS=1`, like [`EXAMPLE_MODS`].
const HEAVY_GROUND: &[(&str, [f32; 4])] = &[("scree", [0.5, 0.4, 0.4, 0.6])];

/// `heavy_ground` alone in a mods folder over made-up vanilla speeds: the `scree` row changes, the
/// other ground types stay, and without it nothing changes.
#[test]
fn heavy_ground_slows_only_its_ground_type() {
    let (name, table) = ("heavy_ground", "unit_movement_modifiers");
    let vanilla: &[(&str, [f32; 4])] = &[("field_ploughed", [1.0; 4]), ("scree", [0.8; 4]), ("road", [1.2; 4])];
    let root = example_mod_install(name, table, movement_modifiers(HEAVY_GROUND), movement_modifiers(vanilla));
    let data = root.join("data");
    let mods = root.join("mods");

    let read = |mods_dir: Option<&Path>| {
        let (vfs, report) = Vfs::open_with_mods(&data, &script("", mods_dir)).unwrap();
        let mut warnings = report.warnings;
        let rows = tables::UNIT_MOVEMENT_MODIFIERS.read_with(&vfs, &mut warnings).unwrap();
        assert!(warnings.is_empty(), "{name}: {warnings:?}");
        rows.iter()
            .map(|r| {
                let f = |i: usize| r[i].as_f32().unwrap();
                (r[0].as_str().unwrap().to_owned(), [f(1), f(2), f(3), f(4)])
            })
            .collect::<Vec<_>>()
    };
    let owned = |rows: &[(&str, [f32; 4])]| rows.iter().map(|(k, v)| ((*k).to_owned(), *v)).collect::<Vec<_>>();
    assert_eq!(read(None), owned(vanilla), "{name}: nothing changes without the mod");
    let expected = [("field_ploughed", [1.0; 4]), ("scree", [0.5, 0.4, 0.4, 0.6]), ("road", [1.2; 4])];
    assert_eq!(read(Some(&mods)), owned(&expected), "{name}: only the scree row changes");
    let _ = std::fs::remove_dir_all(&root);
}
