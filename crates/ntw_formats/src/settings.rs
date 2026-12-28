//! The settings definitions: which keys [`crate::preferences`] knows, each with its type and the
//! value it has before any file is read. They are game data, one setting a line:
//!
//! ```text
//! gfx_vsync = ["bool", false]                          # [type, default]
//! my_mod_size = ["int", 3, "my_mod_size <int>", "Size"]  # optional usage and help text
//! ```
//!
//! Every line is TOML ([`crate::toml_subset`]) and is read on its own, so a bad one is skipped
//! alone and whatever defined the key before it stays. Napoleon's list is compiled in
//! (`settings/napoleon.toml`); the game's files may add `settings/<name>.toml` files that add or
//! override keys. Files apply from the lowest layer to the highest (mod load order); of files in
//! one layer, or of equal priority, the one that wins a shared key is the one in the layer mounted
//! first, then the later name. As for any game file, only the winning copy of one path is read.

use std::collections::BTreeMap;
use std::sync::{OnceLock, PoisonError, RwLock};

use crate::pack::{GameFiles, normalize_path};
use crate::toml_subset::{self, Value};

/// The folder of the game's files that holds settings definitions.
pub const SETTINGS_FOLDER: &str = "settings";
/// A definition file's extension.
pub const SETTINGS_EXTENSION: &str = ".toml";

const NAPOLEON: &str = include_str!("settings/napoleon.toml");

/// A setting's type.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingKind {
    /// `true` / `false`.
    Bool,
    /// A whole number.
    Int,
    /// A number.
    Float,
    /// Free text.
    Text,
}

/// One setting's definition.
#[derive(Debug, Clone, PartialEq)]
pub struct Setting {
    /// Its type.
    pub kind: SettingKind,
    /// The default, as the preferences file would spell it.
    pub default: String,
    /// The usage text, if the definition gives one (Napoleon's gives none).
    pub usage: Option<String>,
    /// The help text, if the definition gives one.
    pub help: Option<String>,
}

/// A set of settings definitions, by key.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Settings {
    by_key: BTreeMap<String, Setting>,
}

impl Settings {
    /// The definition of `key`.
    pub fn get(&self, key: &str) -> Option<&Setting> {
        self.by_key.get(key)
    }

    /// Every definition, in key order.
    pub fn iter(&self) -> impl Iterator<Item = (&str, &Setting)> {
        self.by_key.iter().map(|(k, s)| (k.as_str(), s))
    }

    /// Adds one file's lines over these definitions; `name` words the problems, one per bad line.
    pub fn add(&mut self, name: &str, text: &str, problems: &mut Vec<String>) {
        let mut seen: Vec<String> = Vec::new();
        for (i, line) in text.strip_prefix('\u{feff}').unwrap_or(text).lines().enumerate() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            match parse_row(line) {
                Ok((key, _)) if seen.contains(&key) => problems.push(format!("{name}: line {}: key {key:?} is given twice; skipped", i + 1)),
                Ok((key, setting)) => {
                    seen.push(key.clone());
                    self.by_key.insert(key, setting);
                }
                // The row reader saw one line, so its own line number is left out.
                Err(e) => problems.push(format!("{name}: line {}: {}; skipped", i + 1, e.strip_prefix("line 1: ").unwrap_or(&e))),
            }
        }
    }

    /// The built-in definitions under the game files' own, with one line per problem.
    pub fn read(files: &GameFiles<'_>) -> (Self, Vec<String>) {
        let mut problems = Vec::new();
        let mut settings = built_in().clone();
        let vfs = files.vfs;
        let prefix = normalize_path(&format!("{SETTINGS_FOLDER}/"));
        // Lowest priority first. An insertion, not a sort: `Vfs::beats` is not a total order.
        let mut order: Vec<(usize, &str)> = Vec::new();
        for path in vfs.list(&prefix) {
            if !path.ends_with(SETTINGS_EXTENSION) {
                continue;
            }
            let Some(layer) = vfs.origin_index(path) else { continue };
            let beats_new = |held: usize| held != layer && (vfs.beats(held, layer) || (!vfs.beats(layer, held) && held < layer));
            let at = order.iter().position(|&(held, _)| beats_new(held)).unwrap_or(order.len());
            order.insert(at, (layer, path));
        }
        for (_, path) in order {
            match files.read(path).and_then(|b| String::from_utf8(b).map_err(|_| "not UTF-8 text".to_owned())) {
                Ok(text) => settings.add(path, &text, &mut problems),
                Err(e) => problems.push(format!("{path}: {e}; skipped")),
            }
        }
        (settings, problems)
    }
}

fn parse_row(line: &str) -> Result<(String, Setting), String> {
    let mut tables = toml_subset::parse(line)?;
    let shape = || "expected `key = [type, default]` or `key = [type, default, usage, help]`".to_owned();
    let entry = match tables.pop() {
        Some(mut t) if t.name.is_empty() => t.entries.pop().ok_or_else(shape)?,
        _ => return Err(shape()),
    };
    let Value::List(items) = entry.value else { return Err(shape()) };
    let (kind, default, usage, help) = match items.as_slice() {
        [Value::Text(k), d] => (k, d, None, None),
        [Value::Text(k), d, Value::Text(u), Value::Text(h)] => (k, d, Some(u.clone()), Some(h.clone())),
        _ => return Err(shape()),
    };
    let (kind, default) = match (kind.as_str(), default) {
        ("bool", Value::Bool(v)) => (SettingKind::Bool, v.to_string()),
        ("int", Value::Number(v)) if v.fract() == 0.0 && *v >= f64::from(i32::MIN) && *v <= f64::from(i32::MAX) => {
            (SettingKind::Int, (*v as i32).to_string())
        }
        ("float", Value::Number(v)) if (*v as f32).is_finite() => (SettingKind::Float, v.to_string()),
        // A `;` or a line break would end the value in the preferences file.
        ("text", Value::Text(v)) if !v.contains([';', '\r', '\n']) => (SettingKind::Text, v.clone()),
        (k @ ("bool" | "int" | "float" | "text"), _) => return Err(format!("{:?}: the default does not fit type {k:?}", entry.key)),
        (k, _) => return Err(format!("{:?}: unknown type {k:?}", entry.key)),
    };
    Ok((entry.key, Setting { kind, default, usage, help }))
}

/// Napoleon's definitions, compiled in.
pub fn built_in() -> &'static Settings {
    static BUILT_IN: OnceLock<Settings> = OnceLock::new();
    BUILT_IN.get_or_init(|| {
        let mut settings = Settings::default();
        let mut problems = Vec::new();
        settings.add("settings/napoleon.toml (built in)", NAPOLEON, &mut problems);
        for p in problems {
            log::error!("Settings definition {p}");
        }
        settings
    })
}

/// The definitions in use when a mod changed them; `None` = the built-in ones.
static ACTIVE: RwLock<Option<&'static Settings>> = RwLock::new(None);

/// The definitions every settings read goes through.
pub fn active() -> &'static Settings {
    ACTIVE.read().unwrap_or_else(PoisonError::into_inner).unwrap_or_else(built_in)
}

/// Puts the game files' definitions in use; returns the problems for the caller to log. Called
/// when a load order is resolved ([`crate::pack::Vfs::open_install`]). A changed set is kept for
/// the rest of the process (readers hold `&'static str`), so only a change allocates one.
pub(crate) fn install(files: &GameFiles<'_>) -> Vec<String> {
    let (settings, problems) = Settings::read(files);
    let mut held = ACTIVE.write().unwrap_or_else(PoisonError::into_inner);
    if settings == *built_in() {
        *held = None;
    } else if held.is_none_or(|h| *h != settings) {
        *held = Some(Box::leak(Box::new(settings)));
    }
    problems
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pack::{LayerKind, Vfs};

    const FORMER_DEFAULTS: &[(&str, &str)] = &[
        ("allow_drop_in_battles", "true"),
        ("app_multirun", "false"),
        ("audio_memory_size_in_megabytes", "100"),
        ("automanage_regions", "false"),
        ("autoresolve_difficulty", "0"),
        ("battle_advice_level", "2"),
        ("battle_camera_shake_enabled", "true"),
        ("battle_difficulty", "0"),
        ("battle_time_limit", "60"),
        ("bink_use_thread", "true"),
        ("build_audio_mod_data", "false"),
        ("build_sound_packs", "false"),
        ("camera_move_speed", "100"),
        ("camera_turn_speed", "5"),
        ("campaign_advice_level", "2"),
        ("campaign_difficulty", "0"),
        ("campaign_time_limit", "-1"),
        ("campaign_unit_multiplier", "0.75"),
        ("default_camera_type", "0"),
        ("enable_sound", "true"),
        ("fix_res", "true"),
        ("fix_window_pos", "true"),
        ("friend_only_drop_in_battles", "false"),
        ("generate_audio_pack_file", "false"),
        ("gfx_aa", "0"),
        ("gfx_brightness_setting", "1.2"),
        ("gfx_building_quality", "2"),
        ("gfx_depth_of_field", "false"),
        ("gfx_disable_terrain_ao_gpu", "false"),
        ("gfx_distortion", "false"),
        ("gfx_effects_quality", "2"),
        ("gfx_first_run", "true"),
        ("gfx_frame_rate", "60"),
        ("gfx_fullscreen", "true"),
        ("gfx_gamma_setting", "2"),
        ("gfx_grass_quality", "2"),
        ("gfx_hardware_shadows", "false"),
        ("gfx_hdr", "true"),
        ("gfx_low_quality_shaders", "false"),
        ("gfx_picture_in_picture", "true"),
        ("gfx_shadermodel", "1"),
        ("gfx_shadow_quality", "2"),
        ("gfx_ship_quality", "2"),
        ("gfx_sky_quality", "2"),
        ("gfx_ssao", "false"),
        ("gfx_terrain_quality", "0"),
        ("gfx_texture_filtering", "1"),
        ("gfx_texture_quality", "2"),
        ("gfx_tree_quality", "2"),
        ("gfx_unit_quality", "2"),
        ("gfx_unit_scale", "2"),
        ("gfx_video_memory", "0"),
        ("gfx_vignette", "true"),
        ("gfx_volumetric_effect", "false"),
        ("gfx_vsync", "false"),
        ("gfx_water_quality", "2"),
        ("invert_cam_x_axis", "false"),
        ("invert_cam_y_axis", "false"),
        ("limitless_ammo", "true"),
        ("minimised_ui", "false"),
        ("mouse_wheel_sensitivity", "50"),
        ("multithreaded_model_enabled", "true"),
        ("number_of_threads", "0"),
        ("occupiable_building_markers", "true"),
        ("override_autoresolve_handicap", "false"),
        ("show_cpu_moves", "true"),
        ("show_path_markers", "true"),
        ("show_selection_markers", "true"),
        ("show_target_zones", "true"),
        ("sound_channels", "128"),
        ("sound_debug", "false"),
        ("sound_file_caching", "false"),
        ("sound_master_enabled", "true"),
        ("sound_master_volume", "100"),
        ("sound_max_files_to_read_each_frame", "256"),
        ("sound_multithreading", "false"),
        ("sound_music_enabled", "true"),
        ("sound_music_volume", "100"),
        ("sound_provider", "0"),
        ("sound_sfx_enabled", "true"),
        ("sound_sfx_volume", "100"),
        ("sound_speech_enabled", "true"),
        ("sound_speech_volume", "100"),
        ("sound_variations", "2"),
        ("subtitles", "false"),
        ("ui_card_mode", "0"),
        ("ui_land_unit_ids", "0"),
        ("ui_mouse_scroll", "true"),
        ("ui_naval_unit_ids", "0"),
        ("ui_order_button_mode", "0"),
        ("ui_radar_mode", "0"),
        ("ui_show_campaign_labels", "true"),
        ("unit_test", "false"),
        ("vfs_log_level", "0"),
        ("voice_chat_enable", "true"),
        ("voice_chat_microphone_gain", "100"),
        ("voice_chat_microphone_gain_boost", "true"),
        ("voice_chat_quality", "2"),
        ("voice_chat_transmit_only_when_key_pressed", "true"),
        ("voice_chat_volume", "100"),
        ("write_preferences_at_exit", "true"),
        ("x_pos", "0"),
        ("x_res", "0"),
        ("y_pos", "0"),
        ("y_res", "0"),
    ];

    const FORMER_FLOATS: &[&str] = &[
        "camera_move_speed",
        "camera_turn_speed",
        "campaign_unit_multiplier",
        "gfx_brightness_setting",
        "gfx_gamma_setting",
    ];

    /// The embedded file is the table that was compiled in: every key, default and type.
    #[test]
    fn the_built_in_definition_is_the_former_table() {
        let mut problems = Vec::new();
        let mut read = Settings::default();
        read.add("napoleon", NAPOLEON, &mut problems);
        assert_eq!(problems, Vec::<String>::new());
        assert_eq!((read.by_key.len(), FORMER_DEFAULTS.len()), (105, 105));
        for ((key, setting), &(former_key, former_default)) in read.iter().zip(FORMER_DEFAULTS) {
            let kind = match former_default {
                "true" | "false" => SettingKind::Bool,
                _ if FORMER_FLOATS.contains(&former_key) => SettingKind::Float,
                _ => SettingKind::Int,
            };
            assert_eq!((key, setting.default.as_str(), setting.kind), (former_key, former_default, kind));
        }
    }

    fn write(root: &std::path::Path, path: &str, text: &str) {
        let path = root.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    /// Mods add and override in load order (the higher layer wins whatever its file's name), and
    /// a bad row is reported once and leaves the definition before it.
    #[test]
    fn mods_add_and_override_and_bad_rows_are_skipped() {
        let dir = std::env::temp_dir().join(format!("ntw_settings_mods_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let (first, second) = (dir.join("first"), dir.join("second"));
        // `first` is mounted first, so it beats `second` (equal rank).
        write(&first, "settings/a.toml", "gfx_vsync = [\"bool\", true]\nshared = [\"int\", 1]\n");
        write(
            &second,
            "settings/z.toml",
            "shared = [\"int\", 2]\nadded = [\"float\", 1.5, \"added <float>\", \"Added\"]\nname = [\"text\", \"x\"]\n\
             gfx_aa = [\"int\", 2.5]\ngfx_hdr = [\"bool\", \"no\"]\nnot a row\ngfx_ssao = [\"colour\", 1]\nadded = [\"int\", 9]\n",
        );
        let mut vfs = Vfs::new();
        vfs.mount_dir(&first, LayerKind::ModsFolder).unwrap();
        vfs.mount_dir(&second, LayerKind::ModsFolder).unwrap();
        let (settings, problems) = Settings::read(&GameFiles { vfs: &vfs });
        let get = |key: &str| settings.get(key).map(|s| (s.kind, s.default.as_str()));
        assert_eq!(get("gfx_vsync"), Some((SettingKind::Bool, "true")));
        assert_eq!(get("shared"), Some((SettingKind::Int, "1")));
        assert_eq!(get("added"), Some((SettingKind::Float, "1.5")));
        assert_eq!(settings.get("added").unwrap().help.as_deref(), Some("Added"));
        assert_eq!(get("name"), Some((SettingKind::Text, "x")));
        assert_eq!((get("gfx_aa"), get("gfx_hdr"), get("gfx_ssao")), (Some((SettingKind::Int, "0")), Some((SettingKind::Bool, "true")), Some((SettingKind::Bool, "false"))));
        assert_eq!(problems.len(), 5, "{problems:?}");
        for (problem, line) in problems.iter().zip(4..) {
            assert!(problem.contains(&format!("z.toml: line {line}: ")), "{problem}");
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
