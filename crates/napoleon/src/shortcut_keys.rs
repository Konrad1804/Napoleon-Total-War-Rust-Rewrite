//! The original's key names for the keyboard shortcuts of `text/default_keys.xml`
//! (`ntw_formats::default_keys`): a physical key → the name the exe's key table gives it.

use bevy::prelude::*;
use ntw_formats::default_keys::{self, Held, Shortcuts};
use ntw_formats::pack::Vfs;
use ntw_script::ui::ShortcutMachine;

/// One input mode's key bindings ("campaign", "battle"), read once from `text/default_keys.xml`
/// through the install's file system (mods included): the default keyset's funcs with a mapping in
/// that mode or in "all", each to its component (`Shortcuts::mode_bindings`; the exe's loader
/// `0x00EDB080`, its mode switch `0x00ED5640`). The one reader of the keys file for every HUD. A
/// missing or unreadable file is logged once and leaves no bindings.
pub(crate) fn mode_shortcuts(vfs: &Vfs, mode: &str) -> ShortcutMachine {
    match vfs.read(default_keys::PATH).map_err(|e| e.to_string()).and_then(|b| Shortcuts::parse(&b).map_err(|e| e.to_string())) {
        Ok(s) => ShortcutMachine::new(s.mode_bindings(mode)),
        Err(e) => {
            warn!("{} not read, no {mode} keyboard shortcuts: {e}", default_keys::PATH);
            ShortcutMachine::default()
        }
    }
}

/// The longest frame time the frame tick passes on, 300 ms: the time a shortcut poll gives its
/// presses (CONFIRMED, `0x0048A650`: the delta from `0x010A1E10` is capped at 300 ms unless the
/// frame-rate test is on).
pub(crate) const MAX_FRAME_TIME: f32 = 0.3;

/// A camera bookmark binding of the keys file, the same in the campaign (`0x0095A510`) and the
/// battle (`0x005EAF00`): `camera_bookmark_save<n>` keeps the view in slot `n`,
/// `camera_bookmark_view<n>` goes back to it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CameraBookmark {
    Save(usize),
    View(usize),
}

impl CameraBookmark {
    /// The bookmark a func names (CONFIRMED, both handlers): the prefix is 20 characters, and the
    /// slot is the one character after it (`0x004F47D0`: position 20, length 1) read as leading
    /// digits (`0x004F37B0`), so a digit gives its value and anything else (nothing, a letter)
    /// slot 0; `camera_bookmark_save12` is slot 1. Vanilla binds slots 0..3
    /// (`text/default_keys.xml`: SHIFT + F9..F12 save, F9..F12 view).
    pub(crate) fn from_binding(func: &str) -> Option<Self> {
        let slot = |rest: &str| rest.chars().next().and_then(|c| c.to_digit(10)).map_or(0, |d| d as usize);
        if let Some(rest) = func.strip_prefix("camera_bookmark_save") {
            Some(Self::Save(slot(rest)))
        } else {
            func.strip_prefix("camera_bookmark_view").map(|rest| Self::View(slot(rest)))
        }
    }
}

/// The exe's name of a physical key (CONFIRMED: its key table `0x0139FEC8`, 143 entries of
/// {code, DirectInput scan code, name}, which the keys file's parser `0x00E20290` searches by
/// name, case-sensitive). Bevy's `KeyCode` is the physical key, as the exe's DirectInput scan
/// codes are. None for a key Bevy has no code for (AT, COLON, UNDERLINE, KANJI, STOP, AX,
/// ABNT_C2: Japanese and Brazilian keyboard keys) and for Bevy codes the table lacks.
pub(crate) fn exe_key_name(k: KeyCode) -> Option<&'static str> {
    use KeyCode::*;
    Some(match k {
        Escape => "ESCAPE",
        Digit1 => "1",
        Digit2 => "2",
        Digit3 => "3",
        Digit4 => "4",
        Digit5 => "5",
        Digit6 => "6",
        Digit7 => "7",
        Digit8 => "8",
        Digit9 => "9",
        Digit0 => "0",
        Minus => "MINUS",
        Equal => "EQUALS",
        Backspace => "BACK",
        Tab => "TAB",
        KeyQ => "Q",
        KeyW => "W",
        KeyE => "E",
        KeyR => "R",
        KeyT => "T",
        KeyY => "Y",
        KeyU => "U",
        KeyI => "I",
        KeyO => "O",
        KeyP => "P",
        BracketLeft => "LBRACKET",
        BracketRight => "RBRACKET",
        Enter => "RETURN",
        ControlLeft => "LCONTROL",
        KeyA => "A",
        KeyS => "S",
        KeyD => "D",
        KeyF => "F",
        KeyG => "G",
        KeyH => "H",
        KeyJ => "J",
        KeyK => "K",
        KeyL => "L",
        Semicolon => "SEMICOLON",
        Quote => "APOSTROPHE",
        Backquote => "GRAVE",
        ShiftLeft => "LSHIFT",
        Backslash => "BACKSLASH",
        KeyZ => "Z",
        KeyX => "X",
        KeyC => "C",
        KeyV => "V",
        KeyB => "B",
        KeyN => "N",
        KeyM => "M",
        Comma => "COMMA",
        Period => "PERIOD",
        Slash => "SLASH",
        ShiftRight => "RSHIFT",
        NumpadMultiply => "MULTIPLY",
        AltLeft => "LALT",
        Space => "SPACE",
        CapsLock => "CAPITAL",
        F1 => "F1",
        F2 => "F2",
        F3 => "F3",
        F4 => "F4",
        F5 => "F5",
        F6 => "F6",
        F7 => "F7",
        F8 => "F8",
        F9 => "F9",
        F10 => "F10",
        NumLock => "NUMLOCK",
        ScrollLock => "SCROLL",
        Numpad7 => "NUMPAD7",
        Numpad8 => "NUMPAD8",
        Numpad9 => "NUMPAD9",
        NumpadSubtract => "SUBTRACT",
        Numpad4 => "NUMPAD4",
        Numpad5 => "NUMPAD5",
        Numpad6 => "NUMPAD6",
        NumpadAdd => "ADD",
        Numpad1 => "NUMPAD1",
        Numpad2 => "NUMPAD2",
        Numpad3 => "NUMPAD3",
        Numpad0 => "NUMPAD0",
        NumpadDecimal => "DECIMAL",
        IntlBackslash => "OEM_102",
        F11 => "F11",
        F12 => "F12",
        F13 => "F13",
        F14 => "F14",
        F15 => "F15",
        KanaMode => "KANA",
        IntlRo => "ABNT_C1",
        Convert => "CONVERT",
        NonConvert => "NOCONVERT",
        IntlYen => "YEN",
        NumpadEqual => "NUMPADEQUALS",
        MediaTrackPrevious => "PREVTRACK",
        MediaTrackNext => "NEXTTRACK",
        NumpadEnter => "NUMPADENTER",
        ControlRight => "RCONTROL",
        AudioVolumeMute => "MUTE",
        LaunchApp2 => "CALCULATOR",
        MediaPlayPause => "PLAYPAUSE",
        MediaStop => "MEDIASTOP",
        AudioVolumeDown => "VOLUMEDOWN",
        AudioVolumeUp => "VOLUMEUP",
        BrowserHome => "WEBHOME",
        NumpadComma => "NUMPADCOMMA",
        NumpadDivide => "DIVIDE",
        PrintScreen => "SYSRQ",
        AltRight => "RALT",
        Pause => "PAUSE",
        Home => "HOME",
        ArrowUp => "UP",
        PageUp => "PAGE_UP",
        ArrowLeft => "LEFT",
        ArrowRight => "RIGHT",
        End => "END",
        ArrowDown => "DOWN",
        PageDown => "PAGE_DOWN",
        Insert => "INSERT",
        Delete => "DELETE",
        SuperLeft => "LWIN",
        SuperRight => "RWIN",
        ContextMenu => "APPS",
        Power => "POWER",
        Sleep => "SLEEP",
        WakeUp => "WAKE",
        BrowserSearch => "WEBSEARCH",
        BrowserFavorites => "WEBFAVORITES",
        BrowserRefresh => "WEBREFRESH",
        BrowserStop => "WEBSTOP",
        BrowserForward => "WEBFORWARD",
        BrowserBack => "WEBBACK",
        LaunchApp1 => "MYCOMPUTER",
        LaunchMail => "MAIL",
        MediaSelect => "MEDIASELECT",
        _ => return None,
    })
}

/// The keys down at each of a frame's key events (the modifiers a focused component's key hears)
/// and, after the last, the keys down at the frame's end, which a frame's shortcut poll reads as
/// the exe's frame key snapshot (`0x00E20190`) has them (`0x00EEE250`). Bevy's
/// [`ButtonInput`] only holds the frame's end state, so [`Self::rewind`] winds it back to the
/// frame's start and [`Self::apply`] replays the events in order (a key pressed and let go in one
/// frame is still down at its press).
#[derive(Debug, Default, Clone, PartialEq)]
pub(crate) struct KeysDown(pub Vec<KeyCode>);

impl KeysDown {
    /// Winds back to the keys down before the frame's `events` (key, pressed): the keys down at
    /// the end of the frame without an event, and each key with events in the opposite of its
    /// first event's state. Reuses this set's buffer (no allocation once it has grown).
    pub(crate) fn rewind(&mut self, end: impl Iterator<Item = KeyCode>, events: &[(KeyCode, bool)]) {
        self.0.clear();
        self.0.extend(end.filter(|k| !events.iter().any(|(e, _)| e == k)));
        for (i, &(k, pressed)) in events.iter().enumerate() {
            if !pressed && !events[..i].iter().any(|(e, _)| *e == k) {
                self.0.push(k);
            }
        }
    }

    /// One key event: `key` goes down or up.
    pub(crate) fn apply(&mut self, key: KeyCode, pressed: bool) {
        if !pressed {
            self.0.retain(|k| *k != key);
        } else if !self.0.contains(&key) {
            self.0.push(key);
        }
    }

    /// Replays a frame's `events` (key, pressed; no auto-repeats) from the frame's start (after
    /// [`Self::rewind`]) for a shortcut poll, so a key pressed and let go within the frame is not
    /// missed: `poll` gets the keys down before a release that follows a press no poll has seen
    /// (of any key: the release may be its modifier), before a press of a key let go since the last
    /// poll, and at the end. A frame without such a pair polls once.
    ///
    /// PROVISIONAL: the extra polls are ours. The exe's handler polls once per frame, and whether
    /// its key state keeps a key tapped within one frame is not traced. The requests of all a
    /// frame's polls are applied after the last, so a toggle tapped twice in one frame may act once.
    pub(crate) fn poll_through(&mut self, events: &[(KeyCode, bool)], mut poll: impl FnMut(&Self)) {
        let mut seen = 0;
        for (i, &(key, pressed)) in events.iter().enumerate() {
            let unseen = events[seen..i].iter().any(|&(k, p)| if pressed { !p && k == key } else { p });
            if unseen {
                poll(self);
                seen = i;
            }
            self.apply(key, pressed);
        }
        poll(self);
    }

    /// The exe's names of the keys down ([`exe_key_name`]) into `out` (emptied first; no
    /// allocation once it has grown).
    pub(crate) fn names_into(&self, out: &mut Vec<&'static str>) {
        out.clear();
        out.extend(self.0.iter().filter_map(|k| exe_key_name(*k)));
    }

    /// The modifier keys held, as the exe's modifier test `0x00EC53A0` reads them (CONFIRMED: CTRL
    /// is LCONTROL or RCONTROL, SHIFT LSHIFT or RSHIFT, ALT LALT or RALT).
    pub(crate) fn modifiers(&self) -> Held {
        let any = |a: KeyCode, b: KeyCode| self.0.contains(&a) || self.0.contains(&b);
        Held {
            ctrl: any(KeyCode::ControlLeft, KeyCode::ControlRight),
            shift: any(KeyCode::ShiftLeft, KeyCode::ShiftRight),
            alt: any(KeyCode::AltLeft, KeyCode::AltRight),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn physical_keys_get_the_exes_names() {
        assert_eq!(exe_key_name(KeyCode::KeyS), Some("S"));
        assert_eq!(exe_key_name(KeyCode::Escape), Some("ESCAPE"));
        assert_eq!(exe_key_name(KeyCode::ControlLeft), Some("LCONTROL"));
        assert_eq!(exe_key_name(KeyCode::NumpadEnter), Some("NUMPADENTER"));
        assert_eq!(exe_key_name(KeyCode::PageUp), Some("PAGE_UP"));
        assert_eq!(exe_key_name(KeyCode::Fn), None);
    }

    #[test]
    fn modifiers_are_either_side() {
        let keys = KeysDown(vec![KeyCode::ControlRight, KeyCode::AltLeft]);
        assert_eq!(keys.modifiers(), Held { ctrl: true, shift: false, alt: true });
    }

    /// The keys down each poll of a frame's `events` sees, given the keys down at its end.
    fn polls(end: &[KeyCode], events: &[(KeyCode, bool)]) -> Vec<Vec<KeyCode>> {
        let mut keys = KeysDown::default();
        keys.rewind(end.iter().copied(), events);
        let mut seen = Vec::new();
        keys.poll_through(events, |k| seen.push(k.0.clone()));
        seen
    }

    #[test]
    fn taps_within_a_frame_are_polled_in_order() {
        use KeyCode::{ControlLeft as C, KeyP as P, KeyT as T, KeyW as W};
        // A quiet frame and a plain press or release poll once.
        assert_eq!(polls(&[W], &[]), [vec![W]]);
        assert_eq!(polls(&[W], &[(W, true)]), [vec![W]]);
        assert_eq!(polls(&[], &[(W, false)]), [vec![]]);
        // A tap is seen down, then up.
        assert_eq!(polls(&[], &[(P, true), (P, false)]), [vec![P], vec![]]);
        // Tapped twice: two presses with a release between.
        assert_eq!(polls(&[], &[(P, true), (P, false), (P, true), (P, false)]), [vec![P], vec![], vec![P], vec![]]);
        // Let go and pressed again.
        assert_eq!(polls(&[P], &[(P, false), (P, true)]), [vec![], vec![P]]);
        // A held modifier let go before the tapped key: the key is still seen with it.
        assert_eq!(polls(&[], &[(T, true), (C, false), (T, false)])[0], [C, T]);
    }

    /// A frame's events replay from the frame's start: a key tapped within the frame is down at its
    /// press, a key let go is down before its release, an untouched key stays down throughout.
    #[test]
    fn a_frames_key_events_replay_from_its_start() {
        use KeyCode::{ControlLeft as C, KeyS as S, KeyW as W};
        // End of frame: W and CTRL down. Events: S down, S up, CTRL up, CTRL down.
        let events = [(S, true), (S, false), (C, false), (C, true)];
        let mut keys = KeysDown::default();
        keys.rewind([W, C].into_iter(), &events);
        assert_eq!(keys, KeysDown(vec![W, C]));
        let mut seen = Vec::new();
        for (k, p) in events {
            keys.apply(k, p);
            let mut names = Vec::new();
            keys.names_into(&mut names);
            seen.push(names);
        }
        assert_eq!(seen, [vec!["W", "LCONTROL", "S"], vec!["W", "LCONTROL"], vec!["W"], vec!["W", "LCONTROL"]]);
    }
}
