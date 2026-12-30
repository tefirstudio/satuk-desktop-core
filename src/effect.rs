use crate::bindings::{Action, Chord};
use crate::diagnostic::Diagnostic;
use crate::geometry::Rect;
use crate::layout::LayoutMode;
use crate::output::OutputId;
use crate::window::{Flags, WindowId};
use crate::workspace::WorkspaceId;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum App {
    Terminal,
    Files,
    Browser,
}

impl App {
    pub fn name(self) -> &'static str {
        match self {
            App::Terminal => "terminal",
            App::Files => "files",
            App::Browser => "browser",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ShellCommand {
    LauncherToggle,
    WorkspaceOverview,
    QuickSettings,
    WindowSwitcher,
}

impl ShellCommand {
    pub fn name(self) -> &'static str {
        match self {
            ShellCommand::LauncherToggle => "launcher",
            ShellCommand::WorkspaceOverview => "overview",
            ShellCommand::QuickSettings => "quick-settings",
            ShellCommand::WindowSwitcher => "switcher",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum SessionCommand {
    Lock,
    Logout,
    Restart,
    PowerOff,
}

impl SessionCommand {
    pub fn name(self) -> &'static str {
        match self {
            SessionCommand::Lock => "lock",
            SessionCommand::Logout => "logout",
            SessionCommand::Restart => "restart",
            SessionCommand::PowerOff => "poweroff",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ConfigOutcome {
    Accepted,
    Rejected(Vec<Diagnostic>),
    Reset,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Effect {
    Configure {
        window: WindowId,
        rect: Rect,
    },
    State {
        window: WindowId,
        flags: Flags,
    },
    Focus {
        window: Option<WindowId>,
    },
    Raise {
        window: WindowId,
    },
    Show {
        window: WindowId,
    },
    Hide {
        window: WindowId,
    },
    Close {
        window: WindowId,
    },
    Workspace {
        output: OutputId,
        workspace: WorkspaceId,
    },
    Layout {
        workspace: WorkspaceId,
        layout: LayoutMode,
    },
    Bindings(Vec<(Chord, Action)>),
    OutputFocus(OutputId),
    Launch(App),
    Shell(ShellCommand),
    Session(SessionCommand),
    Reload,
    Config(ConfigOutcome),
}

impl Effect {
    pub fn summary(&self) -> String {
        match self {
            Effect::Configure { window, rect } => format!(
                "configure {} {},{} {}x{}",
                window.0, rect.x, rect.y, rect.w, rect.h
            ),
            Effect::State { window, .. } => format!("state {}", window.0),
            Effect::Focus { window } => format!(
                "focus {}",
                window
                    .map(|id| id.0.to_string())
                    .unwrap_or_else(|| "none".to_string())
            ),
            Effect::Raise { window } => format!("raise {}", window.0),
            Effect::Show { window } => format!("show {}", window.0),
            Effect::Hide { window } => format!("hide {}", window.0),
            Effect::Close { window } => format!("close {}", window.0),
            Effect::Workspace { output, workspace } => {
                format!("workspace {} {}", output.0, workspace.0)
            }
            Effect::Layout { workspace, layout } => {
                format!("layout {} {}", workspace.0, layout.name())
            }
            Effect::Bindings(list) => format!("bindings {}", list.len()),
            Effect::OutputFocus(output) => format!("output {}", output.0),
            Effect::Launch(app) => format!("launch {}", app.name()),
            Effect::Shell(command) => format!("shell {}", command.name()),
            Effect::Session(command) => format!("session {}", command.name()),
            Effect::Reload => "reload".to_string(),
            Effect::Config(outcome) => match outcome {
                ConfigOutcome::Accepted => "config accepted".to_string(),
                ConfigOutcome::Rejected(list) => format!("config rejected {}", list.len()),
                ConfigOutcome::Reset => "config reset".to_string(),
            },
        }
    }
}
