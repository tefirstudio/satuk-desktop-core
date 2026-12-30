use std::collections::BTreeMap;
use std::fmt;
use std::ops::{BitOr, BitOrAssign};
use std::str::FromStr;

use crate::layout::LayoutMode;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Modifiers(u8);

impl Modifiers {
    pub const NONE: Modifiers = Modifiers(0);
    pub const SHIFT: Modifiers = Modifiers(1);
    pub const CTRL: Modifiers = Modifiers(2);
    pub const ALT: Modifiers = Modifiers(4);
    pub const SUPER: Modifiers = Modifiers(8);

    pub const fn bits(self) -> u8 {
        self.0
    }

    pub const fn is_empty(self) -> bool {
        self.0 == 0
    }

    pub const fn contains(self, other: Modifiers) -> bool {
        self.0 & other.0 == other.0
    }

    pub fn parse(name: &str) -> Option<Modifiers> {
        match name.to_ascii_lowercase().as_str() {
            "shift" => Some(Modifiers::SHIFT),
            "ctrl" | "control" => Some(Modifiers::CTRL),
            "alt" | "mod1" | "option" => Some(Modifiers::ALT),
            "super" | "logo" | "win" | "meta" | "mod4" => Some(Modifiers::SUPER),
            _ => None,
        }
    }

    pub fn names(self) -> Vec<&'static str> {
        let mut names = Vec::new();
        if self.contains(Modifiers::SUPER) {
            names.push("Super");
        }
        if self.contains(Modifiers::CTRL) {
            names.push("Ctrl");
        }
        if self.contains(Modifiers::ALT) {
            names.push("Alt");
        }
        if self.contains(Modifiers::SHIFT) {
            names.push("Shift");
        }
        names
    }
}

impl BitOr for Modifiers {
    type Output = Modifiers;

    fn bitor(self, rhs: Modifiers) -> Modifiers {
        Modifiers(self.0 | rhs.0)
    }
}

impl BitOrAssign for Modifiers {
    fn bitor_assign(&mut self, rhs: Modifiers) {
        self.0 |= rhs.0;
    }
}

impl Serialize for Modifiers {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.names().serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for Modifiers {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Modifiers, D::Error> {
        let names = Vec::<String>::deserialize(deserializer)?;
        let mut mods = Modifiers::NONE;
        for name in names {
            let found = Modifiers::parse(&name)
                .ok_or_else(|| serde::de::Error::custom(format!("unknown modifier {name}")))?;
            mods |= found;
        }
        Ok(mods)
    }
}

pub const MAX_NUMBER: u32 = 99;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Key {
    Char(char),
    Return,
    Escape,
    Tab,
    Space,
    BackSpace,
    Delete,
    Insert,
    Pause,
    Print,
    Menu,
    Left,
    Right,
    Up,
    Down,
    Home,
    End,
    PageUp,
    PageDown,
    CapsLock,
    NumLock,
    ScrollLock,
    F(u8),
}

impl Key {
    pub fn parse(name: &str) -> Option<Key> {
        let lower = name.to_ascii_lowercase();
        let named = match lower.as_str() {
            "return" | "enter" => Some(Key::Return),
            "escape" | "esc" => Some(Key::Escape),
            "tab" => Some(Key::Tab),
            "space" => Some(Key::Space),
            "backspace" => Some(Key::BackSpace),
            "delete" | "del" => Some(Key::Delete),
            "insert" | "ins" => Some(Key::Insert),
            "pause" => Some(Key::Pause),
            "print" => Some(Key::Print),
            "menu" => Some(Key::Menu),
            "left" => Some(Key::Left),
            "right" => Some(Key::Right),
            "up" => Some(Key::Up),
            "down" => Some(Key::Down),
            "home" => Some(Key::Home),
            "end" => Some(Key::End),
            "pageup" | "page_up" | "prior" => Some(Key::PageUp),
            "pagedown" | "page_down" | "next" => Some(Key::PageDown),
            "capslock" | "caps_lock" => Some(Key::CapsLock),
            "numlock" | "num_lock" => Some(Key::NumLock),
            "scrolllock" | "scroll_lock" => Some(Key::ScrollLock),
            "minus" => Some(Key::Char('-')),
            "equal" => Some(Key::Char('=')),
            "plus" => Some(Key::Char('+')),
            "grave" => Some(Key::Char('`')),
            "comma" => Some(Key::Char(',')),
            "period" => Some(Key::Char('.')),
            "slash" => Some(Key::Char('/')),
            "backslash" => Some(Key::Char('\\')),
            "semicolon" => Some(Key::Char(';')),
            "apostrophe" => Some(Key::Char('\'')),
            "bracketleft" => Some(Key::Char('[')),
            "bracketright" => Some(Key::Char(']')),
            _ => None,
        };
        if named.is_some() {
            return named;
        }
        let mut chars = name.chars();
        if let (Some(single), None) = (chars.next(), chars.next()) {
            if single.is_ascii_graphic() {
                return Some(Key::Char(single.to_ascii_uppercase()));
            }
            return None;
        }
        if let Some(number) = lower
            .strip_prefix('f')
            .and_then(|rest| rest.parse::<u8>().ok())
            .filter(|number| (1..=24).contains(number))
        {
            return Some(Key::F(number));
        }
        None
    }

    pub fn name(self) -> String {
        match self {
            Key::Char(value) => value.to_string(),
            Key::Return => "Return".to_string(),
            Key::Escape => "Escape".to_string(),
            Key::Tab => "Tab".to_string(),
            Key::Space => "Space".to_string(),
            Key::BackSpace => "BackSpace".to_string(),
            Key::Delete => "Delete".to_string(),
            Key::Insert => "Insert".to_string(),
            Key::Pause => "Pause".to_string(),
            Key::Print => "Print".to_string(),
            Key::Menu => "Menu".to_string(),
            Key::Left => "Left".to_string(),
            Key::Right => "Right".to_string(),
            Key::Up => "Up".to_string(),
            Key::Down => "Down".to_string(),
            Key::Home => "Home".to_string(),
            Key::End => "End".to_string(),
            Key::PageUp => "PageUp".to_string(),
            Key::PageDown => "PageDown".to_string(),
            Key::CapsLock => "CapsLock".to_string(),
            Key::NumLock => "NumLock".to_string(),
            Key::ScrollLock => "ScrollLock".to_string(),
            Key::F(number) => format!("F{number}"),
        }
    }
}

impl fmt::Display for Key {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.name())
    }
}

impl Serialize for Key {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.name().serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for Key {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Key, D::Error> {
        let name = String::deserialize(deserializer)?;
        Key::parse(&name).ok_or_else(|| serde::de::Error::custom(format!("unknown key {name}")))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Chord {
    pub mods: Modifiers,
    pub key: Key,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChordError {
    Empty,
    Unknown,
    MissingKey,
    Duplicate,
}

impl Chord {
    pub const RESET: Chord = Chord {
        mods: Modifiers(9),
        key: Key::Escape,
    };

    pub const fn new(mods: Modifiers, key: Key) -> Chord {
        Chord { mods, key }
    }

    pub fn parse(text: &str) -> Result<Chord, ChordError> {
        let mut mods = Modifiers::NONE;
        let mut key = None;
        for token in text.split('+').map(str::trim) {
            if token.is_empty() {
                return Err(ChordError::Empty);
            }
            if let Some(found) = Modifiers::parse(token) {
                if mods.contains(found) {
                    return Err(ChordError::Duplicate);
                }
                mods |= found;
            } else if let Some(found) = Key::parse(token) {
                if key.replace(found).is_some() {
                    return Err(ChordError::Unknown);
                }
            } else {
                return Err(ChordError::Unknown);
            }
        }
        key.map(|key| Chord { mods, key })
            .ok_or(ChordError::MissingKey)
    }

    pub fn invalid_token(text: &str) -> Option<String> {
        text.split('+')
            .map(str::trim)
            .find(|token| {
                token.is_empty()
                    || (Modifiers::parse(token).is_none() && Key::parse(token).is_none())
            })
            .map(str::to_string)
    }
}

impl FromStr for Chord {
    type Err = ChordError;

    fn from_str(text: &str) -> Result<Chord, ChordError> {
        Chord::parse(text)
    }
}

impl fmt::Display for Chord {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for name in self.mods.names() {
            f.write_str(name)?;
            f.write_str("+")?;
        }
        write!(f, "{}", self.key)
    }
}

impl Serialize for Chord {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.to_string().serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for Chord {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Chord, D::Error> {
        let text = String::deserialize(deserializer)?;
        Chord::parse(&text)
            .map_err(|err| serde::de::Error::custom(format!("invalid chord {text}: {err:?}")))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Direction {
    Left,
    Right,
    Up,
    Down,
}

impl Direction {
    pub fn parse(value: &str) -> Option<Direction> {
        match value {
            "left" => Some(Direction::Left),
            "right" => Some(Direction::Right),
            "up" => Some(Direction::Up),
            "down" => Some(Direction::Down),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Direction::Left => "left",
            Direction::Right => "right",
            Direction::Up => "up",
            Direction::Down => "down",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Scratch {
    Toggle,
    Show,
    Hide,
}

impl Scratch {
    pub fn parse(value: &str) -> Option<Scratch> {
        match value {
            "toggle" => Some(Scratch::Toggle),
            "show" => Some(Scratch::Show),
            "hide" => Some(Scratch::Hide),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Scratch::Toggle => "toggle",
            Scratch::Show => "show",
            Scratch::Hide => "hide",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Action {
    LauncherToggle,
    TerminalOpen,
    WorkspaceOverview,
    QuickSettings,
    WindowSwitcher,
    ConfigReload,
    ConfigReset,
    WindowClose,
    WindowToggleFloating,
    WindowToggleFullscreen,
    WindowMaximize,
    WindowMinimize,
    WindowRestore,
    WindowSticky,
    WindowFocus(Direction),
    WindowSwap(Direction),
    WindowMove(Direction),
    WindowResize(Direction),
    WindowScratchpad(Scratch),
    WorkspaceSelect(u32),
    WorkspaceNext,
    WorkspacePrevious,
    WorkspaceMoveWindow(u32),
    WorkspaceMoveWindowNext,
    WorkspaceMoveWindowPrevious,
    LayoutNext,
    LayoutSet(LayoutMode),
    OutputNext,
    OutputPrevious,
    OutputSelect(u32),
    OutputMoveWindow,
    SessionLock,
    SessionLogout,
    SessionRestart,
    SessionPowerOff,
}

impl Action {
    pub const ALL: [Action; 52] = [
        Action::LauncherToggle,
        Action::TerminalOpen,
        Action::WorkspaceOverview,
        Action::QuickSettings,
        Action::WindowSwitcher,
        Action::ConfigReload,
        Action::ConfigReset,
        Action::WindowClose,
        Action::WindowToggleFloating,
        Action::WindowToggleFullscreen,
        Action::WindowMaximize,
        Action::WindowMinimize,
        Action::WindowRestore,
        Action::WindowSticky,
        Action::WindowFocus(Direction::Left),
        Action::WindowFocus(Direction::Right),
        Action::WindowFocus(Direction::Up),
        Action::WindowFocus(Direction::Down),
        Action::WindowSwap(Direction::Left),
        Action::WindowSwap(Direction::Right),
        Action::WindowSwap(Direction::Up),
        Action::WindowSwap(Direction::Down),
        Action::WindowMove(Direction::Left),
        Action::WindowMove(Direction::Right),
        Action::WindowMove(Direction::Up),
        Action::WindowMove(Direction::Down),
        Action::WindowResize(Direction::Left),
        Action::WindowResize(Direction::Right),
        Action::WindowResize(Direction::Up),
        Action::WindowResize(Direction::Down),
        Action::WindowScratchpad(Scratch::Toggle),
        Action::WindowScratchpad(Scratch::Show),
        Action::WindowScratchpad(Scratch::Hide),
        Action::WorkspaceSelect(1),
        Action::WorkspaceNext,
        Action::WorkspacePrevious,
        Action::WorkspaceMoveWindow(1),
        Action::WorkspaceMoveWindowNext,
        Action::WorkspaceMoveWindowPrevious,
        Action::LayoutNext,
        Action::LayoutSet(LayoutMode::Floating),
        Action::LayoutSet(LayoutMode::Master),
        Action::LayoutSet(LayoutMode::Split),
        Action::LayoutSet(LayoutMode::Hybrid),
        Action::OutputNext,
        Action::OutputPrevious,
        Action::OutputSelect(1),
        Action::OutputMoveWindow,
        Action::SessionLock,
        Action::SessionLogout,
        Action::SessionRestart,
        Action::SessionPowerOff,
    ];

    pub fn parse(id: &str) -> Option<Action> {
        let (head, rest) = id.split_once('.')?;
        let number = || parse_number(rest);
        let movement = |prefix: &str| -> Option<Action> {
            let tail = rest.strip_prefix(prefix)?;
            let direction = Direction::parse(tail)?;
            match prefix {
                "focus." => Some(Action::WindowFocus(direction)),
                "swap." => Some(Action::WindowSwap(direction)),
                "move." => Some(Action::WindowMove(direction)),
                _ => Some(Action::WindowResize(direction)),
            }
        };
        match head {
            "launcher" => (rest == "toggle").then_some(Action::LauncherToggle),
            "terminal" => (rest == "open").then_some(Action::TerminalOpen),
            "quick" => (rest == "settings").then_some(Action::QuickSettings),
            "config" => match rest {
                "reload" => Some(Action::ConfigReload),
                "reset" => Some(Action::ConfigReset),
                _ => None,
            },
            "window" => match rest {
                "switcher" => Some(Action::WindowSwitcher),
                "close" => Some(Action::WindowClose),
                "toggle-floating" => Some(Action::WindowToggleFloating),
                "fullscreen" => Some(Action::WindowToggleFullscreen),
                "maximize" => Some(Action::WindowMaximize),
                "minimize" => Some(Action::WindowMinimize),
                "restore" => Some(Action::WindowRestore),
                "sticky" => Some(Action::WindowSticky),
                _ => match rest.strip_prefix("scratchpad.").and_then(Scratch::parse) {
                    Some(scratch) => Some(Action::WindowScratchpad(scratch)),
                    None => ["focus.", "swap.", "move.", "resize."]
                        .iter()
                        .find_map(|prefix| movement(prefix)),
                },
            },
            "workspace" => match rest {
                "overview" => Some(Action::WorkspaceOverview),
                "next" => Some(Action::WorkspaceNext),
                "previous" => Some(Action::WorkspacePrevious),
                "move.next" => Some(Action::WorkspaceMoveWindowNext),
                "move.previous" => Some(Action::WorkspaceMoveWindowPrevious),
                _ => match rest.strip_prefix("move.") {
                    Some(tail) => parse_number(tail).map(Action::WorkspaceMoveWindow),
                    None => number().map(Action::WorkspaceSelect),
                },
            },
            "layout" => match rest {
                "next" => Some(Action::LayoutNext),
                _ => LayoutMode::parse(rest).map(Action::LayoutSet),
            },
            "output" => match rest {
                "next" => Some(Action::OutputNext),
                "previous" => Some(Action::OutputPrevious),
                "move" => Some(Action::OutputMoveWindow),
                _ => number().map(Action::OutputSelect),
            },
            "session" => match rest {
                "lock" => Some(Action::SessionLock),
                "logout" => Some(Action::SessionLogout),
                "restart" => Some(Action::SessionRestart),
                "poweroff" => Some(Action::SessionPowerOff),
                _ => None,
            },
            _ => None,
        }
    }

    pub fn id(&self) -> String {
        match self {
            Action::LauncherToggle => "launcher.toggle".to_string(),
            Action::TerminalOpen => "terminal.open".to_string(),
            Action::WorkspaceOverview => "workspace.overview".to_string(),
            Action::QuickSettings => "quick.settings".to_string(),
            Action::WindowSwitcher => "window.switcher".to_string(),
            Action::ConfigReload => "config.reload".to_string(),
            Action::ConfigReset => "config.reset".to_string(),
            Action::WindowClose => "window.close".to_string(),
            Action::WindowToggleFloating => "window.toggle-floating".to_string(),
            Action::WindowToggleFullscreen => "window.fullscreen".to_string(),
            Action::WindowMaximize => "window.maximize".to_string(),
            Action::WindowMinimize => "window.minimize".to_string(),
            Action::WindowRestore => "window.restore".to_string(),
            Action::WindowSticky => "window.sticky".to_string(),
            Action::WindowFocus(direction) => format!("window.focus.{}", direction.name()),
            Action::WindowSwap(direction) => format!("window.swap.{}", direction.name()),
            Action::WindowMove(direction) => format!("window.move.{}", direction.name()),
            Action::WindowResize(direction) => format!("window.resize.{}", direction.name()),
            Action::WindowScratchpad(scratch) => format!("window.scratchpad.{}", scratch.name()),
            Action::WorkspaceSelect(number) => format!("workspace.{number}"),
            Action::WorkspaceNext => "workspace.next".to_string(),
            Action::WorkspacePrevious => "workspace.previous".to_string(),
            Action::WorkspaceMoveWindow(number) => format!("workspace.move.{number}"),
            Action::WorkspaceMoveWindowNext => "workspace.move.next".to_string(),
            Action::WorkspaceMoveWindowPrevious => "workspace.move.previous".to_string(),
            Action::LayoutNext => "layout.next".to_string(),
            Action::LayoutSet(mode) => format!("layout.{}", mode.name()),
            Action::OutputNext => "output.next".to_string(),
            Action::OutputPrevious => "output.previous".to_string(),
            Action::OutputSelect(number) => format!("output.{number}"),
            Action::OutputMoveWindow => "output.move".to_string(),
            Action::SessionLock => "session.lock".to_string(),
            Action::SessionLogout => "session.logout".to_string(),
            Action::SessionRestart => "session.restart".to_string(),
            Action::SessionPowerOff => "session.poweroff".to_string(),
        }
    }

    pub fn needs_window(&self) -> bool {
        matches!(
            self,
            Action::WindowClose
                | Action::WindowToggleFloating
                | Action::WindowToggleFullscreen
                | Action::WindowMaximize
                | Action::WindowMinimize
                | Action::WindowRestore
                | Action::WindowSticky
                | Action::WindowFocus(_)
                | Action::WindowSwap(_)
                | Action::WindowMove(_)
                | Action::WindowResize(_)
                | Action::WindowScratchpad(_)
                | Action::WorkspaceMoveWindow(_)
                | Action::WorkspaceMoveWindowNext
                | Action::WorkspaceMoveWindowPrevious
                | Action::OutputMoveWindow
        )
    }
}

fn parse_number(text: &str) -> Option<u32> {
    let number = text.parse::<u32>().ok()?;
    (1..=MAX_NUMBER).contains(&number).then_some(number)
}

impl Serialize for Action {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.id().serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for Action {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Action, D::Error> {
        let id = String::deserialize(deserializer)?;
        Action::parse(&id).ok_or_else(|| serde::de::Error::custom(format!("unknown action {id}")))
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Bindings {
    map: BTreeMap<Chord, Action>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BindingError {
    Reserved,
}

impl Bindings {
    pub fn empty() -> Bindings {
        Bindings {
            map: BTreeMap::new(),
        }
    }

    pub fn defaults() -> Bindings {
        let super_key = |key: Key| Chord::new(Modifiers::SUPER, key);
        let super_shift = |key: Key| Chord::new(Modifiers::SUPER | Modifiers::SHIFT, key);
        let mut bindings = Bindings::empty();
        let arrows = [
            (Key::Left, Direction::Left),
            (Key::Right, Direction::Right),
            (Key::Up, Direction::Up),
            (Key::Down, Direction::Down),
        ];
        for (key, direction) in arrows {
            bindings
                .map
                .insert(super_key(key), Action::WindowFocus(direction));
            bindings
                .map
                .insert(super_shift(key), Action::WindowSwap(direction));
            bindings.map.insert(
                Chord::new(Modifiers::SUPER | Modifiers::CTRL, key),
                Action::WindowMove(direction),
            );
            bindings.map.insert(
                Chord::new(Modifiers::SUPER | Modifiers::ALT, key),
                Action::WindowResize(direction),
            );
        }
        for digit in b'1'..=b'9' {
            let key = Key::Char(char::from(digit));
            bindings.map.insert(
                super_key(key),
                Action::WorkspaceSelect(u32::from(digit - b'0')),
            );
            bindings.map.insert(
                super_shift(key),
                Action::WorkspaceMoveWindow(u32::from(digit - b'0')),
            );
        }
        let simple = [
            (super_key(Key::Space), "launcher.toggle"),
            (super_key(Key::Return), "terminal.open"),
            (super_key(Key::Tab), "workspace.overview"),
            (super_key(Key::Char('A')), "quick.settings"),
            (super_shift(Key::Space), "window.toggle-floating"),
            (super_shift(Key::Char('R')), "config.reload"),
            (super_key(Key::Char('Q')), "window.close"),
            (super_key(Key::Char('F')), "window.fullscreen"),
            (super_key(Key::Char('M')), "window.maximize"),
            (super_key(Key::Char('H')), "window.minimize"),
            (super_key(Key::Char('T')), "layout.next"),
            (super_key(Key::Char('[')), "workspace.previous"),
            (super_key(Key::Char(']')), "workspace.next"),
            (super_key(Key::Char('O')), "output.next"),
            (super_shift(Key::Char('O')), "output.move"),
            (super_key(Key::Char('L')), "session.lock"),
            (super_shift(Key::Char('Q')), "session.logout"),
            (super_shift(Key::Char('G')), "window.scratchpad.toggle"),
            (Chord::new(Modifiers::ALT, Key::Tab), "window.switcher"),
        ];
        for (chord, id) in simple {
            bindings
                .map
                .insert(chord, Action::parse(id).expect("known action"));
        }
        bindings.map.insert(Chord::RESET, Action::ConfigReset);
        bindings
    }

    pub fn get(&self, chord: Chord) -> Option<Action> {
        self.map.get(&chord).copied()
    }

    pub fn insert(&mut self, chord: Chord, action: Action) -> Result<(), BindingError> {
        if chord == Chord::RESET {
            return Err(BindingError::Reserved);
        }
        self.map.insert(chord, action);
        Ok(())
    }

    pub fn remove(&mut self, chord: Chord) -> Option<Action> {
        if chord == Chord::RESET {
            return None;
        }
        self.map.remove(&chord)
    }

    pub fn chord_for(&self, action: &Action) -> Option<Chord> {
        self.map
            .iter()
            .find_map(|(chord, found)| (found == action).then_some(*chord))
    }

    pub fn iter(&self) -> impl Iterator<Item = (Chord, Action)> + '_ {
        self.map.iter().map(|(chord, action)| (*chord, *action))
    }

    pub fn len(&self) -> usize {
        self.map.len()
    }

    pub fn is_empty(&self) -> bool {
        self.map.is_empty()
    }
}
