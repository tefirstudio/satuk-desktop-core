use crate::bindings::Action;
use crate::diagnostic::Diagnostic;
use crate::effect::Effect;
use crate::geometry::{Edges, Rect, Scale};
use crate::layout::LayoutMode;
use crate::trace::Snapshot;
use crate::window::Kind;
use crate::window::WindowId;
use serde::{Deserialize, Serialize};

pub const MAX_MESSAGE: usize = 64 * 1024;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WindowInfo {
    pub id: u64,
    pub app: String,
    pub instance: String,
    pub title: String,
    pub kind: Kind,
    pub workspace: u32,
    pub output: Option<u32>,
    pub floating: bool,
    pub rect: Option<Rect>,
    pub fullscreen: bool,
    pub maximized: bool,
    pub minimized: bool,
    pub sticky: bool,
    pub urgent: bool,
    pub focused: bool,
    pub visible: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkspaceInfo {
    pub id: u32,
    pub number: u32,
    pub name: String,
    pub output: Option<u32>,
    pub layout: LayoutMode,
    pub visible: bool,
    pub windows: usize,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct OutputInfo {
    pub id: u32,
    pub name: String,
    pub logical: Rect,
    pub scale: Scale,
    pub reserved: Edges,
    pub primary: bool,
    pub workspace: Option<u32>,
    pub active: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BindingInfo {
    pub chord: String,
    pub action: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum WindowOp {
    Close,
    Focus,
    ToggleFloating,
    Fullscreen(bool),
    Maximize(bool),
    Minimize,
    Restore,
    MoveToWorkspace(u32),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Command {
    Ping,
    Version,
    Inspect,
    Windows,
    Workspaces,
    Outputs,
    Focus,
    Bindings,
    Config,
    ConfigValidate { text: String },
    ConfigReload { text: Option<String> },
    ConfigReset,
    ConfigRollback,
    Execute { action: Action },
    Window { window: WindowId, op: WindowOp },
    Subscribe,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Body {
    Pong,
    Version {
        core: String,
        protocol: u32,
        schema: u32,
    },
    Snapshot(Snapshot),
    Windows(Vec<WindowInfo>),
    Workspaces(Vec<WorkspaceInfo>),
    Outputs(Vec<OutputInfo>),
    Focus(Option<u64>),
    Bindings(Vec<BindingInfo>),
    Config {
        text: String,
    },
    Diagnostics(Vec<Diagnostic>),
    Accepted,
    Subscribed,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Request {
    pub id: u64,
    pub command: Command,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Reply {
    Ok {
        id: u64,
        body: Body,
    },
    Error {
        id: u64,
        code: String,
        message: String,
    },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Notice {
    Effects(Vec<Effect>),
    Closed,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Frame {
    Request(Request),
    Reply(Reply),
    Notice(Notice),
}
