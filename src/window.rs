use crate::geometry::{Rect, Size};
use crate::output::OutputId;
use crate::workspace::WorkspaceId;
use serde::{Deserialize, Serialize};

#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize,
)]
pub struct WindowId(pub u64);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Kind {
    #[default]
    Normal,
    Dialog,
    Utility,
    Toolbar,
    Splash,
}

impl Kind {
    pub fn parse(value: &str) -> Option<Kind> {
        match value {
            "normal" => Some(Kind::Normal),
            "dialog" => Some(Kind::Dialog),
            "utility" => Some(Kind::Utility),
            "toolbar" => Some(Kind::Toolbar),
            "splash" => Some(Kind::Splash),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Kind::Normal => "normal",
            Kind::Dialog => "dialog",
            Kind::Utility => "utility",
            Kind::Toolbar => "toolbar",
            Kind::Splash => "splash",
        }
    }

    pub fn is_dialog(self) -> bool {
        matches!(self, Kind::Dialog | Kind::Utility | Kind::Splash)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Flags {
    pub fullscreen: bool,
    pub maximized: bool,
    pub minimized: bool,
    pub sticky: bool,
    pub urgent: bool,
    pub above: bool,
    pub below: bool,
    pub skip_taskbar: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct WindowSpec {
    pub id: WindowId,
    #[serde(default)]
    pub app: String,
    #[serde(default)]
    pub instance: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub kind: Kind,
    #[serde(default)]
    pub transient: Option<WindowId>,
    #[serde(default)]
    pub min: Size,
    #[serde(default)]
    pub floating: Option<Rect>,
    #[serde(default)]
    pub tiled: Option<bool>,
    #[serde(default)]
    pub flags: Flags,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Window {
    pub id: WindowId,
    pub app: String,
    pub instance: String,
    pub title: String,
    pub kind: Kind,
    pub transient: Option<WindowId>,
    pub floating: Option<Rect>,
    pub remembered: Option<Rect>,
    pub tiled_index: Option<usize>,
    pub pinned: Option<bool>,
    pub min: Size,
    pub flags: Flags,
    pub workspace: WorkspaceId,
    pub configured: Option<Rect>,
    pub visible: bool,
    pub output: Option<OutputId>,
}

impl Window {
    pub fn new(id: WindowId, app: impl Into<String>, title: impl Into<String>) -> Window {
        Window {
            id,
            app: app.into(),
            instance: String::new(),
            title: title.into(),
            kind: Kind::Normal,
            transient: None,
            floating: None,
            remembered: None,
            tiled_index: None,
            pinned: None,
            min: Size::default(),
            flags: Flags::default(),
            workspace: WorkspaceId(0),
            configured: None,
            visible: false,
            output: None,
        }
    }

    pub fn from_spec(spec: WindowSpec) -> Window {
        Window {
            id: spec.id,
            app: spec.app,
            instance: spec.instance,
            title: spec.title,
            kind: spec.kind,
            transient: spec.transient,
            floating: spec.floating,
            remembered: spec.floating,
            tiled_index: None,
            pinned: spec.tiled,
            min: spec.min,
            flags: spec.flags,
            workspace: WorkspaceId(0),
            configured: None,
            visible: false,
            output: None,
        }
    }

    pub fn is_floating(&self) -> bool {
        self.floating.is_some()
    }

    pub fn is_transient_dialog(&self) -> bool {
        self.transient.is_some() || self.kind.is_dialog()
    }
}
