//! Log files, crash reports and the settings reset. Everything here stays in NapoleonRust's own
//! user folder ([`crate::config::user_dir`]); nothing is ever sent anywhere.
//!
//! - `logs/napoleon-<UTC time>-<pid>.log`: one file per run with what goes to the console through
//!   `tracing` and [`console`]; the newest [`RUNS_KEPT`] are kept.
//! - `crashes/crash-<UTC time>-<pid>-<n>.txt`: written by the panic hook, without user names in paths.
//! - `--reset-settings`: [`reset_preferences`].

use std::collections::VecDeque;
use std::fs::{File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Mutex, MutexGuard, OnceLock, TryLockError};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use bevy::log::{BoxedLayer, LogPlugin, tracing_subscriber};

/// Log files kept, the current run's included.
const RUNS_KEPT: usize = 5;
/// Log lines a crash report repeats.
const LAST_LINES: usize = 50;

/// This run's log; unset when the user folder is missing or cannot be written.
static LOG: OnceLock<RunLog> = OnceLock::new();

/// An open log file and its last lines.
struct RunLog(Mutex<(File, VecDeque<String>)>);

impl RunLog {
    /// Creates `<user_dir>/logs/` if needed, removes all but the newest `RUNS_KEPT - 1` logs and
    /// starts this run's file.
    fn open(user_dir: &Path, now: SystemTime) -> io::Result<Self> {
        let dir = user_dir.join("logs");
        std::fs::create_dir_all(&dir)?;
        let mut old: Vec<PathBuf> = std::fs::read_dir(&dir)?
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.starts_with("napoleon-") && n.ends_with(".log")))
            .collect();
        // The names start with the UTC time, so name order is age order.
        old.sort();
        let surplus = old.len().saturating_sub(RUNS_KEPT - 1);
        for path in &old[..surplus] {
            if let Err(e) = std::fs::remove_file(path) {
                eprintln!("WARN napoleon: old log {} not removed: {e}", path.display());
            }
        }
        let file = File::create(dir.join(format!("napoleon-{}-{}.log", stamp(now), std::process::id())))?;
        Ok(Self(Mutex::new((file, VecDeque::new()))))
    }

    fn push(&self, text: &str) {
        let mut log = self.0.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        // A full disk must not stop the game, and reporting it here would recurse.
        let _ = log.0.write_all(text.as_bytes());
        for line in text.lines() {
            if log.1.len() == LAST_LINES {
                log.1.pop_front();
            }
            log.1.push_back(line.to_owned());
        }
    }

    /// The last lines, for the panic hook: it must not block on a lock the panicking thread holds.
    fn last_lines(&self) -> Vec<String> {
        let take = |log: MutexGuard<'_, (File, VecDeque<String>)>| log.1.iter().cloned().collect();
        for _ in 0..50 {
            match self.0.try_lock() {
                Ok(log) => return take(log),
                Err(TryLockError::Poisoned(p)) => return take(p.into_inner()),
                Err(TryLockError::WouldBlock) => std::thread::sleep(Duration::from_millis(1)),
            }
        }
        vec!["(the log was busy)".to_owned()]
    }
}

/// Starts this run's log file and the crash reports in `user_dir`. Without a writable user folder
/// it warns once and the game runs on without both. Call it once, first thing.
pub fn start(user_dir: Option<PathBuf>) {
    let Some(dir) = user_dir else {
        eprintln!("WARN napoleon: no user folder found; this run has no log file and no crash report");
        return;
    };
    match RunLog::open(&dir, SystemTime::now()) {
        Ok(log) => {
            if LOG.set(log).is_ok() {
                install_panic_hook(dir.join("crashes"));
            }
        }
        Err(e) => eprintln!("WARN napoleon: cannot write to {} ({e}); this run has no log file and no crash report", dir.display()),
    }
}

/// Prints a line to the console (stderr) and into the log file, for messages outside `tracing`
/// (most are given before Bevy's logger exists).
pub fn console(message: &str) {
    eprintln!("{message}");
    if let Some(log) = LOG.get() {
        log.push(&format!("{message}\n"));
    }
}

/// Bevy's log plugin with the log file beside the console output.
pub fn log_plugin() -> LogPlugin {
    LogPlugin { custom_layer: |_| file_layer(), ..Default::default() }
}

fn file_layer() -> Option<BoxedLayer> {
    let log = LOG.get()?;
    Some(Box::new(tracing_subscriber::fmt::layer().with_ansi(false).with_writer(move || LogWriter(log))))
}

/// The `tracing` formatter's writer: one call holds one whole event.
struct LogWriter(&'static RunLog);

impl Write for LogWriter {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.0.push(&String::from_utf8_lossy(buf));
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// Keeps the normal panic output and adds a crash report file in `dir`.
fn install_panic_hook(dir: PathBuf) {
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        previous(info);
        let message = info.payload_as_str().unwrap_or("(no message)");
        let location = info.location().map_or_else(|| "(unknown)".to_owned(), ToString::to_string);
        let backtrace = std::backtrace::Backtrace::force_capture().to_string();
        let last_lines = LOG.get().map(RunLog::last_lines).unwrap_or_default();
        let now = SystemTime::now();
        let report = Crash { now, message, location: &location, backtrace: &backtrace, last_lines: &last_lines };
        match write_report(&dir, now, &report.text(&home_dirs())) {
            Ok(path) => eprintln!("Crash report written to {}", path.display()),
            Err(e) => eprintln!("WARN napoleon: crash report not written to {}: {e}", dir.display()),
        }
    }));
}

/// What a crash report says.
struct Crash<'a> {
    now: SystemTime,
    message: &'a str,
    location: &'a str,
    backtrace: &'a str,
    last_lines: &'a [String],
}

impl Crash<'_> {
    /// The report, with the user names taken out of every path.
    fn text(&self, homes: &[String]) -> String {
        let text = format!(
            "NapoleonRust crash report\nTime: {} (UTC, YYYYMMDD-HHMMSS-ms)\nVersion: {}\nOS: {} {}\nMessage: {}\nLocation: {}\n\n\
             Backtrace:\n{}\n\nLast log lines:\n{}\n",
            stamp(self.now),
            env!("CARGO_PKG_VERSION"),
            std::env::consts::OS,
            std::env::consts::ARCH,
            self.message,
            self.location,
            self.backtrace,
            self.last_lines.join("\n"),
        );
        without_user_names(&text, homes)
    }
}

/// Writes a report to a new file in `dir` and returns its path.
fn write_report(dir: &Path, now: SystemTime, text: &str) -> io::Result<PathBuf> {
    static COUNT: AtomicU32 = AtomicU32::new(0);
    std::fs::create_dir_all(dir)?;
    let n = COUNT.fetch_add(1, Ordering::Relaxed);
    let path = dir.join(format!("crash-{}-{}-{n}.txt", stamp(now), std::process::id()));
    OpenOptions::new().write(true).create_new(true).open(&path)?.write_all(text.as_bytes())?;
    Ok(path)
}

fn home_dirs() -> Vec<String> {
    ["USERPROFILE", "HOME"].iter().filter_map(|v| std::env::var(v).ok()).collect()
}

/// `text` with each home folder written as `~`, and the name after any other `Users` or `home`
/// folder as `<user>` (either separator, also doubled as in `Debug` output).
fn without_user_names(text: &str, homes: &[String]) -> String {
    let separator = |c: char| c == '/' || c == '\\';
    let ends_name = |c: char| separator(c) || "\"':;<>|*?\r\n".contains(c);
    let mut text = text.to_owned();
    for home in homes {
        let home = home.trim_end_matches(separator);
        if home.is_empty() {
            continue;
        }
        for form in [home.to_owned(), home.replace('\\', r"\\"), home.replace('\\', "/")] {
            let mut parts = text.split(&form);
            let mut replaced = parts.next().unwrap_or_default().to_owned();
            for part in parts {
                // `/home/bo` is not the start of `/home/bob`.
                let whole = part.chars().next().is_none_or(|c| ends_name(c) || c.is_whitespace());
                replaced.push_str(if whole { "~" } else { &form });
                replaced.push_str(part);
            }
            text = replaced;
        }
    }
    let mut out = String::with_capacity(text.len());
    let mut rest = text.as_str();
    while let Some(i) = rest.find(separator) {
        let (before, from) = rest.split_at(i);
        out.push_str(before);
        let after = from.trim_start_matches(separator);
        out.push_str(&from[..from.len() - after.len()]);
        rest = after;
        let folder = &after[..after.find(ends_name).unwrap_or(after.len())];
        if folder.eq_ignore_ascii_case("users") || folder.eq_ignore_ascii_case("home") {
            let tail = &after[folder.len()..];
            let name = tail.trim_start_matches(separator);
            let len = name.find(ends_name).unwrap_or(name.len());
            if name.len() < tail.len() && len > 0 {
                out.push_str(folder);
                out.push_str(&tail[..tail.len() - name.len()]);
                out.push_str("<user>");
                rest = &name[len..];
            }
        }
    }
    out.push_str(rest);
    out
}

/// `YYYYMMDD-HHMMSS-mmm` in UTC.
fn stamp(time: SystemTime) -> String {
    let since = time.duration_since(UNIX_EPOCH).unwrap_or_default();
    let (days, secs) = (since.as_secs() / 86_400, since.as_secs() % 86_400);
    // Gregorian date from the day number (Howard Hinnant's `civil_from_days`).
    let z = days + 719_468;
    let (era, doe) = (z / 146_097, z % 146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + u64::from(month <= 2);
    format!("{year:04}{month:02}{day:02}-{:02}{:02}{:02}-{:03}", secs / 3600, secs / 60 % 60, secs % 60, since.subsec_millis())
}

/// `--reset-settings`: puts our preferences copy back to the defaults, keeping the old file as
/// `preferences.script.txt.<UTC time>.bak`, and returns that backup's path (`None`: there was no
/// old file). The new file is empty (every setting is then the default the game registers it
/// with); deleting it instead would copy the original's settings in again. The original's file is
/// not touched.
pub fn reset_preferences(user_dir: &Path, now: SystemTime) -> io::Result<Option<PathBuf>> {
    let dir = user_dir.join("scripts");
    let path = dir.join("preferences.script.txt");
    let old = match std::fs::read(&path) {
        Ok(bytes) => Some(bytes),
        Err(e) if e.kind() == io::ErrorKind::NotFound => None,
        Err(e) => return Err(e),
    };
    let backup = match old {
        Some(bytes) => {
            let backup = dir.join(format!("preferences.script.txt.{}.bak", stamp(now)));
            // Never over an earlier backup.
            OpenOptions::new().write(true).create_new(true).open(&backup)?.write_all(&bytes)?;
            Some(backup)
        }
        None => None,
    };
    ntw_script::ui::frontend::save_preferences(Some(user_dir), &Default::default())?;
    Ok(backup)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A temporary folder, removed on drop.
    struct TempDir(PathBuf);

    impl TempDir {
        fn new(name: &str) -> Self {
            let path = std::env::temp_dir().join(format!("napoleon-diagnostics-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&path);
            std::fs::create_dir_all(&path).unwrap();
            Self(path)
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn at(secs: u64) -> SystemTime {
        UNIX_EPOCH + Duration::from_secs(secs)
    }

    fn names(dir: &Path) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
        names.sort();
        names
    }

    #[test]
    fn stamps_are_utc_dates() {
        assert_eq!(stamp(at(0)), "19700101-000000-000");
        assert_eq!(stamp(at(951_827_696) + Duration::from_millis(7)), "20000229-123456-007");
        assert_eq!(stamp(at(1_798_400_700)), "20261227-194500-000");
    }

    #[test]
    fn only_the_last_five_runs_are_kept() {
        let tmp = TempDir::new("rotate");
        let logs = tmp.0.join("logs");
        std::fs::create_dir_all(&logs).unwrap();
        std::fs::write(logs.join("notes.txt"), "not ours").unwrap();
        for run in 0..8 {
            RunLog::open(&tmp.0, at(run)).unwrap().push(&format!("run {run}\n"));
        }
        let kept = names(&logs);
        assert_eq!(kept.len(), RUNS_KEPT + 1, "{kept:?}");
        assert!(kept[0].starts_with("napoleon-19700101-000003-") && kept[4].starts_with("napoleon-19700101-000007-"), "{kept:?}");
        assert_eq!(kept[5], "notes.txt");
        assert_eq!(std::fs::read_to_string(logs.join(&kept[4])).unwrap(), "run 7\n");
    }

    #[test]
    fn a_folder_that_cannot_be_written_is_an_error() {
        let tmp = TempDir::new("unwritable");
        let file = tmp.0.join("a_file");
        std::fs::write(&file, "").unwrap();
        assert!(RunLog::open(&file, at(0)).is_err());
    }

    #[test]
    fn the_last_lines_are_bounded() {
        let tmp = TempDir::new("lines");
        let log = RunLog::open(&tmp.0, at(0)).unwrap();
        for i in 0..LAST_LINES + 3 {
            log.push(&format!("line {i}\n"));
        }
        let lines = log.last_lines();
        assert_eq!((lines.len(), lines[0].as_str()), (LAST_LINES, "line 3"));
    }

    #[test]
    fn a_report_has_every_part_and_no_user_name() {
        let tmp = TempDir::new("report");
        let lines = ["WARN read /home/alice/x".to_owned(), r#"path "C:\\Users\\Bob Smith\\mods""#.to_owned()];
        let report = Crash {
            now: at(0),
            message: r"cannot open D:\Profiles\carol\save",
            location: "src/main.rs:1:2",
            backtrace: "at C:/users/dave/.cargo/lib.rs",
            last_lines: &lines,
        };
        let path = write_report(&tmp.0.join("crashes"), at(0), &report.text(&[r"D:\Profiles\carol".to_owned()])).unwrap();
        let text = std::fs::read_to_string(path).unwrap();
        for part in [
            "Time: 19700101-000000-000",
            concat!("Version: ", env!("CARGO_PKG_VERSION")),
            std::env::consts::OS,
            r"Message: cannot open ~\save",
            "Location: src/main.rs:1:2",
            "at C:/users/<user>/.cargo/lib.rs",
            "WARN read /home/<user>/x",
            r#"path "C:\\Users\\<user>\\mods""#,
        ] {
            assert!(text.contains(part), "missing {part} in:\n{text}");
        }
        for name in ["alice", "Bob", "Smith", "carol", "dave"] {
            assert!(!text.contains(name), "{name} in:\n{text}");
        }
    }

    #[test]
    fn a_home_is_replaced_only_as_a_whole_folder() {
        let homes = ["/srv/bo/".to_owned()];
        assert_eq!(without_user_names("/srv/bo/a /srv/bob/a /srv/bo", &homes), "~/a /srv/bob/a ~");
        assert_eq!(without_user_names("/root/x", &["/".to_owned()]), "/root/x");
    }

    #[test]
    fn reset_keeps_a_backup_and_leaves_the_defaults() {
        let tmp = TempDir::new("reset");
        assert_eq!(reset_preferences(&tmp.0, at(0)).unwrap(), None);
        let path = tmp.0.join("scripts").join("preferences.script.txt");
        let old = b"camera_turn_speed 9; # #\r\n";
        std::fs::write(&path, old).unwrap();
        let backup = reset_preferences(&tmp.0, at(1)).unwrap().unwrap();
        assert_eq!(std::fs::read(&backup).unwrap(), old);
        // The reset file wins over the original's settings.
        let original = TempDir::new("reset-original");
        std::fs::create_dir_all(original.0.join("scripts")).unwrap();
        std::fs::write(original.0.join("scripts").join("preferences.script.txt"), old).unwrap();
        let prefs = ntw_script::ui::frontend::load_preferences(Some(&tmp.0), Some(&original.0));
        assert!(prefs.lines.is_empty());
        // The same moment again: the earlier backup is not written over, and nothing changes.
        assert!(reset_preferences(&tmp.0, at(1)).is_err());
        assert_eq!(std::fs::read(&backup).unwrap(), old);
    }
}
