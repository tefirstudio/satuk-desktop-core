use serde::{Deserialize, Serialize};

#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize,
)]
pub struct Pos {
    pub x: i32,
    pub y: i32,
}

impl Pos {
    pub const fn new(x: i32, y: i32) -> Pos {
        Pos { x, y }
    }
}

#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize,
)]
pub struct Size {
    pub w: i32,
    pub h: i32,
}

impl Size {
    pub const fn new(w: i32, h: i32) -> Size {
        Size { w, h }
    }

    pub const fn is_empty(self) -> bool {
        self.w <= 0 || self.h <= 0
    }

    pub fn at_least(self, minimum: Size) -> Size {
        Size::new(self.w.max(minimum.w), self.h.max(minimum.h))
    }

    pub fn at_most(self, maximum: Size) -> Size {
        Size::new(self.w.min(maximum.w), self.h.min(maximum.h))
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

impl Rect {
    pub const fn new(x: i32, y: i32, w: i32, h: i32) -> Rect {
        Rect { x, y, w, h }
    }

    pub const fn at(origin: Pos, size: Size) -> Rect {
        Rect::new(origin.x, origin.y, size.w, size.h)
    }

    pub const fn origin(self) -> Pos {
        Pos::new(self.x, self.y)
    }

    pub const fn size(self) -> Size {
        Size::new(self.w, self.h)
    }

    pub const fn right(self) -> i32 {
        self.x + self.w
    }

    pub const fn bottom(self) -> i32 {
        self.y + self.h
    }

    pub const fn is_empty(self) -> bool {
        self.w <= 0 || self.h <= 0
    }

    pub const fn center(self) -> Pos {
        Pos::new(self.x + self.w / 2, self.y + self.h / 2)
    }

    pub fn contains(self, point: Pos) -> bool {
        point.x >= self.x && point.x < self.right() && point.y >= self.y && point.y < self.bottom()
    }

    pub fn intersects(self, other: Rect) -> bool {
        self.x < other.right()
            && other.x < self.right()
            && self.y < other.bottom()
            && other.y < self.bottom()
    }

    pub fn inset(self, edges: &Edges) -> Rect {
        let left = self.x.saturating_add(edges.left.max(0));
        let top = self.y.saturating_add(edges.top.max(0));
        let right = self.right().saturating_sub(edges.right.max(0));
        let bottom = self.bottom().saturating_sub(edges.bottom.max(0));
        if right <= left || bottom <= top {
            return Rect::new(self.x, self.y, 0, 0);
        }
        Rect::new(left, top, right - left, bottom - top)
    }

    pub fn outset(self, edges: &Edges) -> Rect {
        let left = self.x.saturating_sub(edges.left.max(0));
        let top = self.y.saturating_sub(edges.top.max(0));
        Rect::new(
            left,
            top,
            self.w.saturating_add(edges.horizontal()),
            self.h.saturating_add(edges.vertical()),
        )
    }

    pub fn translate(self, delta: Pos) -> Rect {
        Rect::new(self.x + delta.x, self.y + delta.y, self.w, self.h)
    }

    pub fn with_size(self, size: Size) -> Rect {
        Rect::new(self.x, self.y, size.w.max(0), size.h.max(0))
    }

    pub fn split_width(self, factor: f64) -> (Rect, Rect) {
        let left = split_amount(self.w, factor);
        (
            Rect::new(self.x, self.y, left, self.h),
            Rect::new(self.x + left, self.y, self.w - left, self.h),
        )
    }

    pub fn split_height(self, factor: f64) -> (Rect, Rect) {
        let top = split_amount(self.h, factor);
        (
            Rect::new(self.x, self.y, self.w, top),
            Rect::new(self.x, self.y + top, self.w, self.h - top),
        )
    }

    pub fn fit_inside(self, outer: Rect) -> Rect {
        let size = Size::new(
            self.w.clamp(0, outer.w.max(0)),
            self.h.clamp(0, outer.h.max(0)),
        );
        let x = if size.w == 0 {
            outer.x
        } else {
            self.x.clamp(outer.x, outer.right() - size.w)
        };
        let y = if size.h == 0 {
            outer.y
        } else {
            self.y.clamp(outer.y, outer.bottom() - size.h)
        };
        Rect::new(x, y, size.w, size.h)
    }

    pub fn centered_in(self, size: Size) -> Rect {
        let size = Size::new(size.w.min(self.w).max(0), size.h.min(self.h).max(0));
        Rect::at(
            Pos::new(
                self.x + (self.w - size.w) / 2,
                self.y + (self.h - size.h) / 2,
            ),
            size,
        )
    }

    pub fn to_buffer(self, scale: Scale) -> PixelRect {
        let x = scale.to_buffer(self.x);
        let y = scale.to_buffer(self.y);
        PixelRect::new(
            x,
            y,
            scale.to_buffer(self.right()) - x,
            scale.to_buffer(self.bottom()) - y,
        )
    }
}

fn split_amount(extent: i32, factor: f64) -> i32 {
    if !factor.is_finite() {
        return extent / 2;
    }
    let amount = ((extent as f64) * factor.clamp(0.0, 1.0)).round() as i32;
    amount.clamp(0, extent.max(0))
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct PixelRect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

impl PixelRect {
    pub const fn new(x: i32, y: i32, w: i32, h: i32) -> PixelRect {
        PixelRect { x, y, w, h }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, PartialOrd, Serialize, Deserialize)]
pub struct Scale(f64);

impl Scale {
    pub const ONE: Scale = Scale(1.0);

    pub const fn new(value: f64) -> Scale {
        Scale(value)
    }

    pub fn checked(value: f64) -> Option<Scale> {
        if value.is_finite() && value > 0.0 {
            Some(Scale(value))
        } else {
            None
        }
    }

    pub const fn get(self) -> f64 {
        self.0
    }

    pub fn to_buffer(self, logical: i32) -> i32 {
        ((logical as f64) * self.0).round() as i32
    }

    pub fn to_logical(self, buffer: i32) -> i32 {
        ((buffer as f64) / self.0).round() as i32
    }
}

impl Default for Scale {
    fn default() -> Scale {
        Scale::ONE
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Edges {
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
    pub left: i32,
}

impl Edges {
    pub const fn new(top: i32, right: i32, bottom: i32, left: i32) -> Edges {
        Edges {
            top,
            right,
            bottom,
            left,
        }
    }

    pub const fn all(value: i32) -> Edges {
        Edges::new(value, value, value, value)
    }

    pub const fn horizontal(&self) -> i32 {
        self.left + self.right
    }

    pub const fn vertical(&self) -> i32 {
        self.top + self.bottom
    }

    pub const fn is_empty(&self) -> bool {
        self.top == 0 && self.right == 0 && self.bottom == 0 && self.left == 0
    }
}
