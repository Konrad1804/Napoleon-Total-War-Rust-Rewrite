//! A mods folder's settings definitions reach every settings read once the install is opened.
//! Its own test binary: the definitions in use are process-wide.

use ntw_formats::pack::{ModOptions, Vfs, set_mod_options};
use ntw_formats::preferences::{Preferences, registered_default};

#[test]
fn a_mods_definitions_are_read_when_the_install_is_opened() {
    let dir = std::env::temp_dir().join(format!("ntw_settings_install_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let (data, mods) = (dir.join("data"), dir.join("mods"));
    std::fs::create_dir_all(&data).unwrap();
    std::fs::create_dir_all(mods.join("m").join("settings")).unwrap();
    std::fs::write(mods.join("m").join("settings").join("m.toml"), "gfx_unit_scale = [\"int\", 3]\nm_key = [\"bool\", true]\n").unwrap();

    assert_eq!(registered_default("gfx_unit_scale"), Some("2"));
    let options = ModOptions { mods_dir: Some(mods), ..ModOptions::vanilla() };
    set_mod_options(Some(options));
    Vfs::open_install(&data).unwrap();
    assert_eq!(registered_default("gfx_unit_scale"), Some("3"));
    assert_eq!(Preferences::default().get_bool("m_key"), Some(true));
    // Nothing is written into a preferences file by a definition.
    assert!(Preferences::default().to_text().is_empty());
    std::fs::remove_dir_all(&dir).unwrap();
}
