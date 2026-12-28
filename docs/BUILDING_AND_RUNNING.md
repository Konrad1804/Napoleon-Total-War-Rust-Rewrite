# Building and running

This page covers what you need to build and start NapoleonRust on Windows and Linux, where it finds the original game, where it keeps its own files, and the command-line switches. The README has the project overview.

## What you need

- **Rust** stable, 1.95 or newer, through [rustup](https://rustup.rs). Update with `rustup update stable`.
- **Napoleon: Total War** installed from Steam. NapoleonRust reads every asset from that install and never changes it.
- **Windows:** nothing else. CI builds and tests on Windows only.
- **Linux:** the audio, input and window libraries Bevy needs for the `napoleon` crate:

  ```bash
  sudo apt-get install -y libasound2-dev libudev-dev libwayland-dev libxkbcommon-dev
  ```

  CI does not build on Linux, and some parts of the game are Windows-only (see below).

## Building and running

```bash
cargo build -p napoleon            # debug build
cargo run -p napoleon              # plays the intro movies, then the main menu
cargo run -p napoleon --release    # full speed (debug builds are playable too)
cargo test --workspace             # tests; the ones that need the install skip themselves when it is missing
cargo clippy --workspace --all-targets -- -D warnings
```

Pass program options after `--`, for example `cargo run -p napoleon -- --no-intro`.

## Finding the original game

The game reads its data from the `data` folder inside the install:

- By default, `C:\Program Files (x86)\Steam\steamapps\common\Napoleon Total War\data` on Windows.
- Set `NAPOLEON_INSTALL_DIR` to the install folder if yours is somewhere else. Linux needs this, because the default is a Windows path.
- The game does not search Steam library folders yet.
- If the data cannot be loaded from that folder, the game logs a warning and runs on a built-in test set of made-up numbers, which are not the original's.

## Where NapoleonRust keeps its files

- **Its own user folder** is `%APPDATA%\NapoleonRust` on Windows and `$XDG_DATA_HOME/NapoleonRust` (usually `~/.local/share/NapoleonRust`) on Linux, or the folder in `NAPOLEONRUST_USER_DIR` if that is set. Inside it:
  - `save_games\` holds campaign saves (`.save`), named from the save panel;
  - `scripts\` holds its copy of the preferences, which seeds from the original's file on first run;
  - `language.txt` (optional) sets the text language, for example `FR`;
  - `replays\`, `battle_preferences\` and `army_setups\` hold their files when those are used.
- **The original game's folder** is `%APPDATA%\The Creative Assembly\Napoleon`. NapoleonRust only reads it, for the original settings and `user.script.txt`.
- **Mods** are read from a `mods` folder next to the program (`--mods <folder>` to choose another). A `load_order.txt` in that folder sets the order.
- **Windows-only parts:** the original's campaign unlock value (read from the registry), the Windows speaker setup, and the `%APPDATA%` folders above.

## Logs

The game prints to the console and writes the same lines to a log file per run in `logs/` in the user folder; the newest five are kept. A crash writes a report to `crashes/` there, with user names taken out of the usual home paths; look through it before you share it. Nothing is ever sent anywhere. Warnings and errors (including script errors, which start with `ERROR`) show at the default level. For more detail, set `RUST_LOG=debug` before starting.

## Command-line switches

For testing, the switches jump past the menus. They are not needed to play.

| Switch | What it does |
|---|---|
| `--no-intro` | Skips the intro movies. `--intro` plays them even in a test run. |
| `--no-frontend-movie` | Turns off the moving background of the main menu. |
| `--campaign <name>` | Opens a campaign map directly, for example `eur_napoleon`. `--campaign list` prints the campaign folders and exits. |
| `--campaign-faction <key>` | The faction to play, for example `france`. |
| `--campaign-save <file>` | Loads a save at start. |
| `--campaign-ai on\|off` | The campaign AI plays the other factions (default on). |
| `--battle` | Opens a test battle directly. |
| `--battle-map <name>` | Uses a battle map. `--battle-map list` prints the names. |
| `--battle-key <key>` | Fights a historical battle, for example `NHB_Arcole`. |
| `--ai on\|off` | The battle AI controls the other army (default on). |
| `--view-model <key>` | Opens the 3D model viewer. `--list-models <text>` lists matching models. |
| `--play-movie <name>` | Plays one movie full screen. |
| `--screenshot <file.png>` | Saves a screenshot and exits (for automated checks). |
| `--mods <folder>` | Loads mods from this folder instead of the one next to the program. |
| `--no-mods` | Loads the install alone, with no mods. |
| `--user-script <file>` | Reads the mod lines from this file instead of the original's `user.script.txt`. |
| `--list-mods` | Prints what would load, then exits. |
| `--reset-settings` | Sets the preferences back to their defaults; the old file is kept as `.bak`. |
| `--ui-scale <n>` | Makes the interface larger or smaller (0.5 to 3, default 1), for example `1.5` on a high-resolution screen. The preferences line `ui_scale_factor 1.5;` sets it for good. |
| `--language <code>` | Text language for this run, for example `fr`. |

Some other switches exist for development checks, such as the campaign and battle proof flags. They are not documented here.
