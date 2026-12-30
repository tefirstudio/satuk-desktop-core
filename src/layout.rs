use crate::geometry::{Edges, Rect};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum LayoutMode {
    Floating,
    Master,
    Split,
    Hybrid,
}

impl LayoutMode {
    pub const ALL: [LayoutMode; 4] = [
        LayoutMode::Floating,
        LayoutMode::Master,
        LayoutMode::Split,
        LayoutMode::Hybrid,
    ];

    pub fn parse(value: &str) -> Option<LayoutMode> {
        match value {
            "floating" => Some(LayoutMode::Floating),
            "master" => Some(LayoutMode::Master),
            "split" => Some(LayoutMode::Split),
            "hybrid" => Some(LayoutMode::Hybrid),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            LayoutMode::Floating => "floating",
            LayoutMode::Master => "master",
            LayoutMode::Split => "split",
            LayoutMode::Hybrid => "hybrid",
        }
    }

    pub fn next(self) -> LayoutMode {
        match self {
            LayoutMode::Floating => LayoutMode::Master,
            LayoutMode::Master => LayoutMode::Split,
            LayoutMode::Split => LayoutMode::Hybrid,
            LayoutMode::Hybrid => LayoutMode::Floating,
        }
    }

    pub fn tiles(self) -> bool {
        !matches!(self, LayoutMode::Floating)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LayoutParams {
    pub mode: LayoutMode,
    pub gaps: i32,
    pub outer: i32,
    pub master: f64,
}

impl LayoutParams {
    pub const fn new(mode: LayoutMode, gaps: i32, outer: i32, master: f64) -> LayoutParams {
        LayoutParams {
            mode,
            gaps,
            outer,
            master,
        }
    }
}

pub fn tile(params: LayoutParams, area: Rect, count: usize) -> Vec<Rect> {
    if count == 0 {
        return Vec::new();
    }
    let outer = params.outer.max(0);
    let doubled = outer.saturating_mul(2);
    let edges = if area.w <= doubled || area.h <= doubled {
        Edges::default()
    } else {
        Edges::all(outer)
    };
    let inner = area.inset(&edges);
    if inner.is_empty() {
        return vec![Rect::new(inner.x, inner.y, 0, 0); count];
    }
    let gaps = params.gaps.max(0);
    match params.mode {
        LayoutMode::Floating if count > 1 => master(inner, count, gaps, 0.5),
        LayoutMode::Floating => vec![inner],
        LayoutMode::Master | LayoutMode::Hybrid => master(inner, count, gaps, params.master),
        LayoutMode::Split => spiral(inner, count, gaps),
    }
}

fn fit_gap(extent: i32, count: i32, gap: i32) -> i32 {
    if count <= 1 {
        return 0;
    }
    let room = extent.saturating_sub(count).max(0);
    gap.max(0).min(room / (count - 1))
}

pub fn rows(area: Rect, count: usize, gap: i32) -> Vec<Rect> {
    let count = clamp_count(count);
    if count == 0 {
        return Vec::new();
    }
    let gap = fit_gap(area.h, count, gap);
    let base = (area.h - (count - 1) * gap) / count;
    let mut rects = Vec::with_capacity(count as usize);
    let mut y = area.y;
    for index in 0..count {
        let last = index + 1 == count;
        let height = if last { area.bottom() - y } else { base };
        rects.push(Rect::new(area.x, y, area.w, height.max(0)));
        y += height.max(0) + gap;
    }
    rects
}

pub fn columns(area: Rect, count: usize, gap: i32) -> Vec<Rect> {
    let count = clamp_count(count);
    if count == 0 {
        return Vec::new();
    }
    let gap = fit_gap(area.w, count, gap);
    let base = (area.w - (count - 1) * gap) / count;
    let mut rects = Vec::with_capacity(count as usize);
    let mut x = area.x;
    for index in 0..count {
        let last = index + 1 == count;
        let width = if last { area.right() - x } else { base };
        rects.push(Rect::new(x, area.y, width.max(0), area.h));
        x += width.max(0) + gap;
    }
    rects
}

fn clamp_count(count: usize) -> i32 {
    count.min(i32::MAX as usize) as i32
}

fn master(inner: Rect, count: usize, gaps: i32, factor: f64) -> Vec<Rect> {
    if count == 1 {
        return vec![inner];
    }
    let factor = if factor.is_finite() {
        factor.clamp(0.1, 0.9)
    } else {
        0.5
    };
    let stack = count as i32 - 1;
    let vertical_room = if stack > 1 {
        inner.h.saturating_sub(stack) / (stack - 1)
    } else {
        i32::MAX
    };
    let gap = gaps
        .min(inner.w.saturating_sub(2))
        .min(vertical_room)
        .max(0);
    let available = inner.w - gap;
    let master_width = (((available as f64) * factor).round() as i32).clamp(0, available);
    let rest = Rect::new(
        inner.x + master_width + gap,
        inner.y,
        inner.w - master_width - gap,
        inner.h,
    );
    let mut rects = Vec::with_capacity(count);
    rects.push(Rect::new(inner.x, inner.y, master_width, inner.h));
    rects.extend(rows(rest, count - 1, gap));
    rects
}

fn spiral(inner: Rect, count: usize, gaps: i32) -> Vec<Rect> {
    let mut rects = Vec::with_capacity(count);
    let mut region = inner;
    for index in 0..count {
        if index + 1 == count {
            rects.push(region);
            break;
        }
        let wide = index % 2 == 0;
        if (if wide { region.w } else { region.h }) <= 1 {
            rects.push(region);
            rects.extend(std::iter::repeat_n(
                Rect::new(region.x, region.y, 0, 0),
                count - index - 1,
            ));
            break;
        }
        let (first, mut rest) = if wide {
            region.split_width(0.5)
        } else {
            region.split_height(0.5)
        };
        let extent = if wide { rest.w } else { rest.h };
        let gap = gaps.max(0).min(extent.saturating_sub(1));
        if wide {
            rest.x += gap;
            rest.w -= gap;
        } else {
            rest.y += gap;
            rest.h -= gap;
        }
        rects.push(first);
        region = rest;
    }
    rects
}
