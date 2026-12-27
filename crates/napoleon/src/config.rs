//! Program configuration.
//!
//! The only setting so far is where the original Napoleon: Total War is installed. The game
//! READS the original files from there (read-only) and never copies or changes them.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

/// The default Steam install location.
pub const DEFAULT_INSTALL_DIR: &str =
    r"C:\Program Files (x86)\Steam\steamapps\common\Napoleon Total War";

/// Name of the environment variable that overrides the install location.
pub const INSTALL_DIR_ENV: &str = "NAPOLEON_INSTALL_DIR";

/// The game's folder inside a Steam library.
const LIBRARY_GAME_DIR: &str = "steamapps/common/Napoleon Total War";

/// The original game's `data` folder: `$NAPOLEON_INSTALL_DIR/data` if that variable is set,
/// otherwise the first Steam library that has the game, otherwise the default Windows Steam
/// location (with one warning). Looked up once, then cached.
pub fn game_data_dir() -> PathBuf {
    static DIR: OnceLock<PathBuf> = OnceLock::new();
    DIR.get_or_init(|| {
        find_data_dir(std::env::var_os(INSTALL_DIR_ENV), steam_roots).unwrap_or_else(|| {
            let fallback = PathBuf::from(DEFAULT_INSTALL_DIR).join("data");
            eprintln!(
                "WARN napoleon: Napoleon: Total War was not found in any Steam library; set {INSTALL_DIR_ENV} \
                 to the game's folder (the one that holds `data`). Trying {}",
                fallback.display()
            );
            fallback
        })
    })
    .clone()
}

/// `install_env` (the value of [`INSTALL_DIR_ENV`]) wins without any check; otherwise the first
/// `data` folder of the game in a library of one of the Steam `roots`.
fn find_data_dir(install_env: Option<OsString>, roots: impl FnOnce() -> Vec<PathBuf>) -> Option<PathBuf> {
    if let Some(install) = install_env {
        return Some(PathBuf::from(install).join("data"));
    }
    roots().into_iter().find_map(|root| {
        // The root is itself a library, also when the list is missing or broken.
        std::iter::once(root.clone())
            .chain(listed_libraries(&root))
            .map(|library| library.join(LIBRARY_GAME_DIR).join("data"))
            .find(|data| data.is_dir())
    })
}

/// The libraries in the Steam root's `steamapps/libraryfolders.vdf`. A missing file is normal (no
/// Steam there); one that cannot be read or parsed is reported.
fn listed_libraries(root: &Path) -> Vec<PathBuf> {
    let file = root.join("steamapps/libraryfolders.vdf");
    let libraries = match std::fs::read_to_string(&file) {
        Ok(text) => parse_library_folders(&text),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Vec::new(),
        Err(e) => Err(e.to_string()),
    };
    libraries.unwrap_or_else(|e| {
        eprintln!("WARN napoleon: cannot read {}: {e}", file.display());
        Vec::new()
    })
}

/// The library folders named by the text of a `libraryfolders.vdf`: the `path` of each numbered
/// block, or (older Steam clients) the value of each numbered key.
fn parse_library_folders(text: &str) -> Result<Vec<PathBuf>, String> {
    let mut chars = text.trim_start_matches('\u{feff}').chars().peekable();
    let mut libraries = Vec::new();
    // The keys of the open blocks, and a key still waiting for its value.
    let mut blocks: Vec<String> = Vec::new();
    let mut key: Option<String> = None;
    let numbered = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    while let Some(c) = chars.next() {
        match c {
            c if c.is_whitespace() => {}
            '/' if chars.peek() == Some(&'/') => while chars.next().is_some_and(|c| c != '\n') {},
            '{' => blocks.push(key.take().ok_or("`{` without a key")?),
            '}' if key.is_none() => {
                blocks.pop().ok_or("`}` without `{`")?;
            }
            '"' => {
                let mut token = String::new();
                loop {
                    match chars.next().ok_or("unterminated string")? {
                        '"' => break,
                        '\\' => token.push(match chars.next().ok_or("unterminated string")? {
                            'n' => '\n',
                            't' => '\t',
                            other => other,
                        }),
                        other => token.push(other),
                    }
                }
                match key.take() {
                    None => key = Some(token),
                    Some(k) => {
                        let is_library = match blocks.as_slice() {
                            [_] => numbered(&k),
                            [_, entry] => numbered(entry) && k.eq_ignore_ascii_case("path"),
                            _ => false,
                        };
                        if is_library && !token.is_empty() {
                            libraries.push(PathBuf::from(token));
                        }
                    }
                }
            }
            other => return Err(format!("unexpected `{other}`")),
        }
    }
    if !blocks.is_empty() || key.is_some() {
        return Err("the file ends early".to_owned());
    }
    Ok(libraries)
}

/// Where the Steam client may be installed on this system.
fn steam_roots() -> Vec<PathBuf> {
    if cfg!(windows) {
        let default = PathBuf::from(r"C:\Program Files (x86)\Steam");
        std::iter::once(default).chain(registry_value(r"HKCU\Software\Valve\Steam", "SteamPath").map(PathBuf::from)).collect()
    } else {
        let Some(home) = std::env::var_os("HOME").map(PathBuf::from) else { return Vec::new() };
        [
            ".steam/steam",
            ".steam/debian-installation",
            ".local/share/Steam",
            ".var/app/com.valvesoftware.Steam/.local/share/Steam",
        ]
        .iter()
        .map(|p| home.join(p))
        .collect()
    }
}

/// A registry value as `reg query` prints it (read only); `None` if it is absent or unreadable.
fn registry_value(key: &str, name: &str) -> Option<String> {
    let out = std::process::Command::new("reg").args(["query", key, "/v", name]).output().ok()?;
    parse_reg_value(&String::from_utf8_lossy(&out.stdout), name)
}

/// The data of value `name` in `reg query` output (`    <name>    REG_<type>    <data>`).
fn parse_reg_value(output: &str, name: &str) -> Option<String> {
    output.lines().find_map(|line| {
        let rest = line.trim().strip_prefix(name)?.trim_start().strip_prefix("REG_")?;
        let data = rest.split_once(char::is_whitespace)?.1.trim();
        (!data.is_empty()).then(|| data.to_owned())
    })
}

/// The original game's own user folder, `%APPDATA%\The Creative Assembly\Napoleon` (saves,
/// preferences). NapoleonRust only READS it.
pub fn original_user_dir() -> Option<PathBuf> {
    std::env::var_os("APPDATA").map(|a| PathBuf::from(a).join("The Creative Assembly").join("Napoleon"))
}

/// Name of the environment variable that overrides NapoleonRust's own user folder.
pub const USER_DIR_ENV: &str = "NAPOLEONRUST_USER_DIR";

/// NapoleonRust's own user folder (our preferences copy lives in its `scripts\`):
/// `$NAPOLEONRUST_USER_DIR` if set, otherwise `%APPDATA%\NapoleonRust`. It is never the original
/// game's folder, so the original's settings stay untouched.
pub fn user_dir() -> Option<PathBuf> {
    std::env::var_os(USER_DIR_ENV)
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("APPDATA").map(|a| PathBuf::from(a).join("NapoleonRust")))
}

/// Napoleon's campaign progress `nap_unlock` (1..=4). The original reads it from the registry value
/// `HKCU\Software\The Creative Assembly\Napoleon\nap_unlock` (default 1, clamped to 1..4;
/// CONFIRMED `0x0047B750`). We read the same value (read only, with `reg query`), default 1.
pub fn nap_unlock() -> u32 {
    let value = registry_value(r"HKCU\Software\The Creative Assembly\Napoleon", "nap_unlock")
        .and_then(|v| v.strip_prefix("0x").map_or_else(|| v.parse().ok(), |h| u32::from_str_radix(h, 16).ok()));
    value.unwrap_or(1).clamp(1, 4)
}

/// Our easy-mod folder next to the program: `<exe folder>\mods` (packs and loose folders, with an
/// optional `load_order.txt`; see `ntw_formats::pack::ModOptions`).
pub fn default_mods_dir() -> Option<PathBuf> {
    Some(std::env::current_exe().ok()?.parent()?.join("mods"))
}

/// The mods the game loads, from the command line:
/// - `--no-mods`: none (the install alone);
/// - otherwise the original's `user.script.txt` `mod` lines (`--user-script <file>`, else the
///   original's own file under `%APPDATA%`, read-only) and our mods folder (`--mods <dir>`, else
///   [`default_mods_dir`]).
///
/// Also returns a warning for each of these flags given without its value (the default is then used).
pub fn mod_options_from_args(args: &[String]) -> (ntw_formats::pack::ModOptions, Vec<String>) {
    use ntw_formats::pack::{ModOptions, UserScriptSetting};
    if args.iter().any(|a| a == "--no-mods") {
        return (ModOptions::vanilla(), Vec::new());
    }
    let mut warnings = Vec::new();
    let mut value = |flag: &str, what: &str, default: &str| {
        let i = args.iter().position(|a| a == flag)?;
        let v = args.get(i + 1).filter(|v| !v.starts_with("--"));
        if v.is_none() {
            warnings.push(format!("{flag} needs {what}; using {default}"));
        }
        v
    };
    let user_script = value("--user-script", "a file", "the original's user.script.txt")
        .map_or(UserScriptSetting::Default, |p| UserScriptSetting::File(PathBuf::from(p)));
    let mods_dir = value("--mods", "a folder", "the mods folder next to the program").map(PathBuf::from).or_else(default_mods_dir);
    (ModOptions { user_script, mods_dir }, warnings)
}

/// Applies the mod setting ([`mod_options_from_args`]) for every later `Vfs::open_install`. Call
/// it once at start-up, before anything opens the install. With `--list-mods` it prints what
/// would load (layers, files from mods, warnings) and returns `true`: the caller then exits.
pub fn apply_mod_setting(args: &[String]) -> bool {
    let (options, warnings) = mod_options_from_args(args);
    for w in &warnings {
        eprintln!("WARN napoleon: {w}");
    }
    if args.iter().any(|a| a == "--list-mods") {
        let dir = game_data_dir();
        match ntw_formats::pack::Vfs::open_with_mods(&dir, &options) {
            Ok((vfs, report)) => print!("{}", report.render(&vfs)),
            Err(e) => eprintln!("cannot open the install at {}: {e}", dir.display()),
        }
        return true;
    }
    ntw_formats::pack::set_mod_options(Some(options));
    false
}

/// Applies the text language setting: `--language <code>` on the command line, else the code in
/// NapoleonRust's own `language.txt` (in [`user_dir`]; same one-line form as the install's
/// `data\language.txt`, e.g. `FR`), else nothing (the install's `language.txt` is used). A code
/// whose `local_<code>*.pack` is not installed is ignored by the VFS (see
/// `ntw_formats::pack::set_language_override`). The install's own file is never written.
pub fn apply_language_setting(args: &[String]) {
    let from_args = args.iter().position(|a| a == "--language").and_then(|i| args.get(i + 1)).cloned();
    let from_file = || user_dir().and_then(|d| std::fs::read_to_string(d.join("language.txt")).ok());
    let lang = from_args.or_else(from_file).map(|s| s.trim().to_owned()).filter(|s| !s.is_empty());
    ntw_formats::pack::set_language_override(lang.as_deref());
    let dir = game_data_dir();
    let effective = ntw_formats::pack::effective_language(&dir);
    if let Some(l) = &lang
        && !l.eq_ignore_ascii_case(&effective)
    {
        eprintln!(
            "language {l} is not installed (installed: {:?}); using {effective}",
            ntw_formats::pack::installed_languages(&dir)
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ntw_formats::pack::UserScriptSetting;

    fn args(a: &[&str]) -> Vec<String> {
        a.iter().map(|s| s.to_string()).collect()
    }

    /// `--mods` / `--user-script` without a value warn and fall back to the defaults.
    #[test]
    fn mod_flags_without_a_value_warn() {
        let (o, w) = mod_options_from_args(&args(&["napoleon", "--mods"]));
        assert_eq!(o.mods_dir, default_mods_dir());
        assert_eq!(w, ["--mods needs a folder; using the mods folder next to the program"]);
        let (o, w) = mod_options_from_args(&args(&["napoleon", "--user-script", "--mods", "m"]));
        assert_eq!(o.user_script, UserScriptSetting::Default);
        assert_eq!(o.mods_dir, Some(PathBuf::from("m")));
        assert_eq!(w.len(), 1);
        let (_, w) = mod_options_from_args(&args(&["napoleon", "--mods", "m", "--user-script", "u.txt"]));
        assert!(w.is_empty());
    }

    /// A temporary folder of this test's own, removed when dropped.
    struct TempDir(PathBuf);

    impl TempDir {
        fn new(name: &str) -> Self {
            let dir = std::env::temp_dir().join(format!("napoleon-config-{}-{name}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            TempDir(dir)
        }

        /// Creates the game's `data` folder in the library `library` and returns it.
        fn game(&self, library: &str) -> PathBuf {
            let data = self.0.join(library).join(LIBRARY_GAME_DIR).join("data");
            std::fs::create_dir_all(&data).unwrap();
            data
        }

        /// Writes the library list of the Steam root `root`.
        fn vdf(&self, root: &str, text: &str) {
            let dir = self.0.join(root).join("steamapps");
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(dir.join("libraryfolders.vdf"), text).unwrap();
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn library_folders_with_escapes_and_several_libraries() {
        let text = "\u{feff}// comment\n\"libraryfolders\"\n{\n\t\"0\"\n\t{\n\t\t\"path\"\t\t\"C:\\\\Program Files (x86)\\\\Steam\"\n\
                    \t\t\"label\"\t\t\"\"\n\t\t\"apps\"\n\t\t{\n\t\t\t\"34030\"\t\t\"123\"\n\t\t}\n\t}\n\
                    \t\"1\"\n\t{\n\t\t\"path\"\t\t\"D:\\\\Say \\\"Games\\\"\"\n\t}\n}\n";
        let expected = [r"C:\Program Files (x86)\Steam", r#"D:\Say "Games""#].map(PathBuf::from);
        assert_eq!(parse_library_folders(text).unwrap(), expected);
    }

    #[test]
    fn library_folders_of_the_old_format() {
        let text = r#""LibraryFolders" { "TimeNextStatsReport" "17" "1" "E:\\SteamLibrary" }"#;
        assert_eq!(parse_library_folders(text).unwrap(), [PathBuf::from(r"E:\SteamLibrary")]);
    }

    #[test]
    fn broken_library_folders_are_errors() {
        for text in [r#""a" { "0" { "path" "x"#, r#""a" {"#, "}", "{}", r#""a" { "k" }"#, "<html>"] {
            assert!(parse_library_folders(text).is_err(), "{text}");
        }
    }

    #[test]
    fn finds_the_game_in_a_listed_library() {
        let tmp = TempDir::new("listed");
        let data = tmp.game("second library");
        let path = |p: &str| tmp.0.join(p).display().to_string().replace('\\', "\\\\");
        tmp.vdf(
            "root",
            &format!(r#""libraryfolders" {{ "0" {{ "path" "{}" }} "1" {{ "path" "{}" }} }}"#, path("empty"), path("second library")),
        );
        assert_eq!(find_data_dir(None, || vec![tmp.0.join("no steam"), tmp.0.join("root")]), Some(data));
    }

    #[test]
    fn finds_the_game_in_the_root_without_a_usable_list() {
        let tmp = TempDir::new("root");
        let data = tmp.game("root");
        assert_eq!(find_data_dir(None, || vec![tmp.0.join("root")]), Some(data.clone()));
        tmp.vdf("root", "\"libraryfolders\" {");
        assert_eq!(find_data_dir(None, || vec![tmp.0.join("root")]), Some(data));
        assert_eq!(find_data_dir(None, || vec![tmp.0.join("other")]), None);
    }

    #[test]
    fn the_environment_variable_wins_without_looking() {
        let found = find_data_dir(Some("chosen".into()), || panic!("Steam must not be searched"));
        assert_eq!(found, Some(PathBuf::from("chosen").join("data")));
    }

    #[test]
    fn reg_query_output() {
        let out = "\r\nHKEY_CURRENT_USER\\Software\\Valve\\Steam\r\n    SteamPath    REG_SZ    c:/program files (x86)/steam\r\n";
        assert_eq!(parse_reg_value(out, "SteamPath").as_deref(), Some("c:/program files (x86)/steam"));
        assert_eq!(parse_reg_value("    nap_unlock    REG_DWORD    0x3\r\n", "nap_unlock").as_deref(), Some("0x3"));
        assert_eq!(parse_reg_value("", "SteamPath"), None);
    }
}
