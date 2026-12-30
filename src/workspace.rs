use crate::layout::LayoutMode;
use crate::output::OutputId;
use crate::window::WindowId;

#[derive(
    Clone,
    Copy,
    Debug,
    Default,
    PartialEq,
    Eq,
    Hash,
    PartialOrd,
    Ord,
    serde::Serialize,
    serde::Deserialize,
)]
pub struct WorkspaceId(pub u32);

#[derive(Clone, Debug, PartialEq)]
pub struct Workspace {
    pub id: WorkspaceId,
    pub number: u32,
    pub name: String,
    pub output: Option<OutputId>,
    pub preferred: Option<String>,
    pub layout: LayoutMode,
    pub previous: Option<LayoutMode>,
    pub tiles: Vec<WindowId>,
    pub floats: Vec<WindowId>,
    pub focused: Option<WindowId>,
    pub dynamic: bool,
}

impl Workspace {
    pub fn contains(&self, window: WindowId) -> bool {
        self.tiles.contains(&window) || self.floats.contains(&window)
    }

    pub fn len(&self) -> usize {
        self.tiles.len() + self.floats.len()
    }

    pub fn is_empty(&self) -> bool {
        self.tiles.is_empty() && self.floats.is_empty()
    }
}
