use crate::bindings::{Action, Chord};
use crate::geometry::{Edges, Pos, Rect, Scale, Size};
use crate::output::{Output, OutputId};
use crate::window::{WindowId, WindowSpec};
use crate::workspace::WorkspaceId;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Anchor {
    TopLeft,
    Top,
    TopRight,
    Right,
    BottomRight,
    Bottom,
    BottomLeft,
    Left,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum DragKind {
    Move,
    Resize(Anchor),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Phase {
    Start,
    Update,
    End,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Drag {
    pub window: WindowId,
    pub kind: DragKind,
    pub phase: Phase,
    pub pointer: Pos,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Request {
    Fullscreen(bool),
    Maximize(bool),
    Minimize,
    Restore,
    Activate,
    Close,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Event {
    OutputAdded(Output),
    OutputRemoved(OutputId),
    OutputResized { output: OutputId, logical: Rect },
    OutputScale { output: OutputId, scale: Scale },
    OutputReserved { output: OutputId, reserved: Edges },
    OutputPrimary(OutputId),
    WorkspaceSelect { workspace: WorkspaceId },
    WindowAdded(WindowSpec),
    WindowRemoved(WindowId),
    WindowTitle { window: WindowId, title: String },
    WindowMinSize { window: WindowId, min: Size },
    WindowFloating { window: WindowId, rect: Rect },
    WindowUrgent { window: WindowId },
    WindowRequest { window: WindowId, request: Request },
    Drag(Drag),
    Key(Chord),
    Action(Action),
    ConfigCandidate(String),
    ConfigRollback,
    ConfigReset,
}
