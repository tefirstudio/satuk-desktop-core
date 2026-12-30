use crate::geometry::{Edges, Rect, Scale};
use serde::{Deserialize, Serialize};

#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize,
)]
pub struct OutputId(pub u32);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Transform {
    #[default]
    Normal,
    Rot90,
    Rot180,
    Rot270,
    Flipped,
    FlippedRot90,
    FlippedRot180,
    FlippedRot270,
}

impl Transform {
    pub fn parse(value: &str) -> Option<Transform> {
        match value {
            "normal" => Some(Transform::Normal),
            "90" => Some(Transform::Rot90),
            "180" => Some(Transform::Rot180),
            "270" => Some(Transform::Rot270),
            "flipped" => Some(Transform::Flipped),
            "flipped-90" => Some(Transform::FlippedRot90),
            "flipped-180" => Some(Transform::FlippedRot180),
            "flipped-270" => Some(Transform::FlippedRot270),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Transform::Normal => "normal",
            Transform::Rot90 => "90",
            Transform::Rot180 => "180",
            Transform::Rot270 => "270",
            Transform::Flipped => "flipped",
            Transform::FlippedRot90 => "flipped-90",
            Transform::FlippedRot180 => "flipped-180",
            Transform::FlippedRot270 => "flipped-270",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Output {
    pub id: OutputId,
    pub name: String,
    pub logical: Rect,
    pub scale: Scale,
    pub reserved: Edges,
    pub transform: Transform,
    pub primary: bool,
}

impl Output {
    pub fn new(id: OutputId, name: impl Into<String>, logical: Rect, scale: Scale) -> Output {
        Output {
            id,
            name: name.into(),
            logical,
            scale,
            reserved: Edges::default(),
            transform: Transform::Normal,
            primary: false,
        }
    }

    pub fn work_area(&self) -> Rect {
        self.logical.inset(&self.reserved)
    }
}
