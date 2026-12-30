use crate::bindings::Bindings;
use crate::diagnostic::Diagnostics;
use crate::layout::{LayoutMode, LayoutParams};
use crate::window::Kind;
use serde::{Deserialize, Serialize};

pub const MAX_GAPS: i32 = 256;
pub const MAX_OUTER: i32 = 128;
pub const MAX_RADIUS: i32 = 64;
pub const MIN_MASTER: f64 = 0.1;
pub const MAX_MASTER: f64 = 0.9;
pub const MIN_WORKSPACES: u32 = 1;
pub const MAX_WORKSPACES: u32 = 36;
pub const MIN_PANEL_HEIGHT: u32 = 8;
pub const MAX_PANEL_HEIGHT: u32 = 512;
pub const MAX_DURATION_MS: u32 = 2000;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Profile {
    Minimal,
    #[default]
    Balanced,
    Expressive,
}

impl Profile {
    pub fn parse(value: &str) -> Option<Profile> {
        match value {
            "minimal" => Some(Profile::Minimal),
            "balanced" => Some(Profile::Balanced),
            "expressive" => Some(Profile::Expressive),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Profile::Minimal => "minimal",
            Profile::Balanced => "balanced",
            Profile::Expressive => "expressive",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Motion {
    None,
    #[default]
    System,
    Full,
}

impl Motion {
    pub fn parse(value: &str) -> Option<Motion> {
        match value {
            "none" => Some(Motion::None),
            "system" => Some(Motion::System),
            "full" => Some(Motion::Full),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Motion::None => "none",
            Motion::System => "system",
            Motion::Full => "full",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Renderer {
    #[default]
    Auto,
    Gpu,
    Software,
}

impl Renderer {
    pub fn parse(value: &str) -> Option<Renderer> {
        match value {
            "auto" => Some(Renderer::Auto),
            "gpu" => Some(Renderer::Gpu),
            "software" => Some(Renderer::Software),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Renderer::Auto => "auto",
            Renderer::Gpu => "gpu",
            Renderer::Software => "software",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum BatteryPolicy {
    #[default]
    Adaptive,
    Performance,
    PowerSave,
}

impl BatteryPolicy {
    pub fn parse(value: &str) -> Option<BatteryPolicy> {
        match value {
            "adaptive" => Some(BatteryPolicy::Adaptive),
            "performance" => Some(BatteryPolicy::Performance),
            "power-save" => Some(BatteryPolicy::PowerSave),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            BatteryPolicy::Adaptive => "adaptive",
            BatteryPolicy::Performance => "performance",
            BatteryPolicy::PowerSave => "power-save",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Edge {
    Top,
    Bottom,
    Left,
    Right,
}

impl Edge {
    pub fn parse(value: &str) -> Option<Edge> {
        match value {
            "top" => Some(Edge::Top),
            "bottom" => Some(Edge::Bottom),
            "left" => Some(Edge::Left),
            "right" => Some(Edge::Right),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Edge::Top => "top",
            Edge::Bottom => "bottom",
            Edge::Left => "left",
            Edge::Right => "right",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Module {
    Launcher,
    Workspaces,
    WindowTitle,
    Taskbar,
    Tray,
    Network,
    Volume,
    Brightness,
    Battery,
    Bluetooth,
    Clock,
    Calendar,
    Media,
    Notifications,
    ShowDesktop,
    Spacer,
}

impl Module {
    pub const ALL: [Module; 16] = [
        Module::Launcher,
        Module::Workspaces,
        Module::WindowTitle,
        Module::Taskbar,
        Module::Tray,
        Module::Network,
        Module::Volume,
        Module::Brightness,
        Module::Battery,
        Module::Bluetooth,
        Module::Clock,
        Module::Calendar,
        Module::Media,
        Module::Notifications,
        Module::ShowDesktop,
        Module::Spacer,
    ];

    pub fn parse(value: &str) -> Option<Module> {
        Module::ALL
            .iter()
            .copied()
            .find(|module| module.name() == value)
    }

    pub fn name(self) -> &'static str {
        match self {
            Module::Launcher => "launcher",
            Module::Workspaces => "workspaces",
            Module::WindowTitle => "window-title",
            Module::Taskbar => "taskbar",
            Module::Tray => "tray",
            Module::Network => "network",
            Module::Volume => "volume",
            Module::Brightness => "brightness",
            Module::Battery => "battery",
            Module::Bluetooth => "bluetooth",
            Module::Clock => "clock",
            Module::Calendar => "calendar",
            Module::Media => "media",
            Module::Notifications => "notifications",
            Module::ShowDesktop => "show-desktop",
            Module::Spacer => "spacer",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Desktop {
    pub layout: LayoutMode,
    pub profile: Profile,
    pub theme: String,
    pub gaps: i32,
    pub outer: i32,
    pub radius: i32,
    pub master: f64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Workspaces {
    pub initial: u32,
    pub dynamic: bool,
    pub per_output: bool,
    pub names: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Panel {
    pub id: String,
    pub output: String,
    pub edge: Edge,
    pub height: u32,
    pub floating: bool,
    pub left: Vec<Module>,
    pub center: Vec<Module>,
    pub right: Vec<Module>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Effects {
    pub motion: Motion,
    pub duration_ms: u32,
    pub blur: bool,
    pub shadows: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Performance {
    pub renderer: Renderer,
    pub idle_redraw: bool,
    pub battery_policy: BatteryPolicy,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Focus {
    pub follow_pointer: bool,
    pub new_windows: bool,
    pub urgent: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Apps {
    pub terminal: Option<String>,
    pub files: Option<String>,
    pub browser: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Matcher {
    pub app: Option<String>,
    pub title: Option<String>,
    pub kind: Option<Kind>,
}

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Rule {
    pub matcher: Matcher,
    pub floating: Option<bool>,
    pub workspace: Option<u32>,
    pub output: Option<String>,
    pub sticky: Option<bool>,
    pub focus: Option<bool>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Config {
    pub version: u32,
    pub desktop: Desktop,
    pub workspaces: Workspaces,
    pub panels: Vec<Panel>,
    pub effects: Effects,
    pub performance: Performance,
    pub bindings: Bindings,
    pub rules: Vec<Rule>,
    pub focus: Focus,
    pub apps: Apps,
}

impl Default for Desktop {
    fn default() -> Desktop {
        Desktop {
            layout: LayoutMode::Hybrid,
            profile: Profile::Balanced,
            theme: "system".to_string(),
            gaps: 0,
            outer: 0,
            radius: 0,
            master: 0.5,
        }
    }
}

impl Default for Workspaces {
    fn default() -> Workspaces {
        Workspaces {
            initial: 4,
            dynamic: true,
            per_output: false,
            names: Vec::new(),
        }
    }
}

impl Default for Panel {
    fn default() -> Panel {
        Panel {
            id: "primary".to_string(),
            output: "primary".to_string(),
            edge: Edge::Top,
            height: 32,
            floating: false,
            left: vec![Module::Launcher, Module::Workspaces],
            center: vec![Module::WindowTitle],
            right: vec![
                Module::Network,
                Module::Volume,
                Module::Battery,
                Module::Clock,
            ],
        }
    }
}

impl Default for Effects {
    fn default() -> Effects {
        Effects {
            motion: Motion::System,
            duration_ms: 120,
            blur: false,
            shadows: true,
        }
    }
}

impl Default for Performance {
    fn default() -> Performance {
        Performance {
            renderer: Renderer::Auto,
            idle_redraw: false,
            battery_policy: BatteryPolicy::Adaptive,
        }
    }
}

impl Default for Focus {
    fn default() -> Focus {
        Focus {
            follow_pointer: false,
            new_windows: true,
            urgent: false,
        }
    }
}

impl Default for Apps {
    fn default() -> Apps {
        Apps {
            terminal: Some("satuk-terminal".to_string()),
            files: Some("satuk-files".to_string()),
            browser: Some("satuk-browser".to_string()),
        }
    }
}

impl Default for Config {
    fn default() -> Config {
        Config {
            version: crate::SCHEMA_VERSION,
            desktop: Desktop::default(),
            workspaces: Workspaces::default(),
            panels: vec![Panel::default()],
            effects: Effects::default(),
            performance: Performance::default(),
            bindings: Bindings::defaults(),
            rules: Vec::new(),
            focus: Focus::default(),
            apps: Apps::default(),
        }
    }
}

impl Config {
    pub fn parse(text: &str) -> Result<Config, Diagnostics> {
        crate::schema::parse(text)
    }

    pub fn to_toml(&self) -> String {
        crate::schema::to_toml(self)
    }

    pub fn user_path(get: impl Fn(&str) -> Option<String>) -> Option<std::path::PathBuf> {
        crate::schema::user_path(get)
    }

    pub fn layout_params(&self) -> LayoutParams {
        LayoutParams::new(
            self.desktop.layout,
            self.desktop.gaps,
            self.desktop.outer,
            self.desktop.master,
        )
    }

    pub fn matches(&self, rule: &Rule, app: &str, instance: &str, title: &str, kind: Kind) -> bool {
        let matcher = &rule.matcher;
        let app = app.to_ascii_lowercase();
        let instance = instance.to_ascii_lowercase();
        matcher.app.as_ref().is_none_or(|wanted| {
            let wanted = wanted.to_ascii_lowercase();
            app == wanted || instance == wanted
        }) && matcher
            .title
            .as_ref()
            .is_none_or(|wanted| title.contains(wanted))
            && matcher.kind.is_none_or(|wanted| wanted == kind)
    }

    pub fn first_rule(&self, app: &str, instance: &str, title: &str, kind: Kind) -> Option<&Rule> {
        self.rules
            .iter()
            .find(|rule| self.matches(rule, app, instance, title, kind))
    }
}
