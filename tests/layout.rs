mod support;

use satuk::config::Config;
use satuk::desktop::Desktop;
use satuk::event::Event;
use satuk::geometry::{Edges, Rect, Scale};
use satuk::layout::{LayoutMode, LayoutParams, tile};
use support::output;

const AREAS: [Rect; 5] = [
    Rect::new(0, 32, 1366, 736),
    Rect::new(-1024, 200, 1024, 768),
    Rect::new(0, 0, 640, 480),
    Rect::new(3, 5, 64, 64),
    Rect::new(0, 0, 1, 1),
];

fn check_tiles(params: LayoutParams, area: Rect, count: usize) {
    let rects = tile(params, area, count);
    assert_eq!(rects.len(), count, "{params:?} {area:?} {count}");
    for rect in &rects {
        assert!(rect.w >= 0 && rect.h >= 0, "negative tile {rect:?}");
        assert!(
            rect.x >= area.x
                && rect.y >= area.y
                && rect.right() <= area.right()
                && rect.bottom() <= area.bottom(),
            "tile {rect:?} escapes {area:?}"
        );
    }
    for (index, first) in
        rects
            .iter()
            .enumerate()
            .take(if params.mode.tiles() { rects.len() } else { 0 })
    {
        for second in rects.iter().skip(index + 1) {
            assert!(
                first.is_empty() || second.is_empty() || !first.intersects(*second),
                "tiles overlap: {first:?} {second:?} for {params:?} {area:?} {count}"
            );
        }
    }
    if params.mode.tiles()
        && count > 0
        && params.gaps == 0
        && params.outer == 0
        && area.w >= count as i32 * 4
        && area.h >= count as i32 * 4
    {
        let covered: i64 = rects
            .iter()
            .map(|rect| i64::from(rect.w) * i64::from(rect.h))
            .sum();
        assert_eq!(
            covered,
            i64::from(area.w) * i64::from(area.h),
            "pixels lost for {params:?} {area:?} {count}"
        );
    }
}

#[test]
fn every_layout_covers_small_and_large_areas_without_loss() {
    for mode in LayoutMode::ALL {
        for gaps in [0, 8] {
            for outer in [0, 4] {
                for area in AREAS {
                    for count in 0..=20 {
                        check_tiles(LayoutParams::new(mode, gaps, outer, 0.5), area, count);
                    }
                }
            }
        }
    }
}

#[test]
fn master_stack_splits_exactly_in_half_without_gaps() {
    let area = Rect::new(0, 32, 1366, 736);
    let rects = tile(LayoutParams::new(LayoutMode::Master, 0, 0, 0.5), area, 3);
    assert_eq!(
        rects,
        vec![
            Rect::new(0, 32, 683, 736),
            Rect::new(683, 32, 683, 368),
            Rect::new(683, 400, 683, 368)
        ]
    );
    let odd = tile(
        LayoutParams::new(LayoutMode::Master, 0, 0, 0.5),
        Rect::new(0, 0, 11, 10),
        2,
    );
    assert_eq!(odd[0].w + odd[1].w, 11);
}

#[test]
fn spiral_alternates_the_split_axis() {
    let area = Rect::new(0, 0, 800, 800);
    let rects = tile(LayoutParams::new(LayoutMode::Split, 0, 0, 0.5), area, 3);
    assert_eq!(rects[0], Rect::new(0, 0, 400, 800));
    assert_eq!(rects[1], Rect::new(400, 0, 400, 400));
    assert_eq!(rects[2], Rect::new(400, 400, 400, 400));
}

#[test]
fn fractional_scales_round_edges_consistently() {
    let scale = Scale::new(1.25);
    let left = Rect::new(0, 0, 683, 736).to_buffer(scale);
    let right = Rect::new(683, 0, 683, 736).to_buffer(scale);
    assert_eq!(
        left.x + left.w,
        right.x,
        "adjacent logical tiles stay adjacent in the buffer"
    );
    let whole = Rect::new(0, 0, 1366, 736).to_buffer(scale);
    assert_eq!(left.x, whole.x);
    assert_eq!(right.x + right.w, whole.x + whole.w);
    let negative = Rect::new(-1024, -10, 100, 50).to_buffer(scale);
    assert_eq!(negative.w, 125);
}

#[test]
fn reserved_edges_shrink_the_work_area() {
    let mut output = output(0, "eDP-1", Rect::new(-500, -300, 1280, 720), 1.0);
    assert_eq!(output.work_area(), Rect::new(-500, -300, 1280, 720));
    output.reserved = Edges::new(32, 0, 40, 12);
    assert_eq!(output.work_area(), Rect::new(-488, -268, 1268, 648));
    output.reserved = Edges::all(5000);
    assert_eq!(output.work_area(), Rect::new(-500, -300, 0, 0));
}

#[test]
fn layout_toggle_is_reversible() {
    let (mut desktop, _) = Desktop::new(
        Config::default(),
        vec![output(0, "DP-1", Rect::new(0, 0, 1366, 768), 1.0)],
    );
    for id in 1..=3 {
        desktop.apply(Event::WindowAdded(support::spec(
            id,
            "app",
            satuk::window::Kind::Normal,
            None,
        )));
    }
    let start = desktop.snapshot();
    for _ in 0..4 {
        desktop.apply(Event::Action(satuk::bindings::Action::LayoutNext));
        support::check(&desktop, "layout toggle");
    }
    assert_eq!(
        desktop.snapshot(),
        start,
        "cycling through every layout returns to the original geometry"
    );
    desktop.apply(Event::Action(
        satuk::bindings::Action::parse("layout.master").expect("known"),
    ));
    let master = desktop.snapshot();
    desktop.apply(Event::Action(
        satuk::bindings::Action::parse("layout.split").expect("known"),
    ));
    assert_ne!(desktop.snapshot(), master);
    desktop.apply(Event::Action(
        satuk::bindings::Action::parse("layout.split").expect("known"),
    ));
    assert_eq!(
        desktop.snapshot(),
        master,
        "setting the same layout again returns to the previous one"
    );
}

#[test]
fn hybrid_floats_dialogs_and_tiles_ordinary_windows() {
    let (mut desktop, _) = Desktop::new(
        Config::default(),
        vec![output(0, "DP-1", Rect::new(0, 0, 1366, 768), 1.0)],
    );
    desktop.apply(Event::WindowAdded(support::spec(
        1,
        "app",
        satuk::window::Kind::Normal,
        None,
    )));
    desktop.apply(Event::WindowAdded(support::spec(
        2,
        "dialog",
        satuk::window::Kind::Dialog,
        Some(1),
    )));
    assert!(
        desktop
            .window(satuk::window::WindowId(1))
            .is_some_and(|window| window.floating.is_none())
    );
    assert!(
        desktop
            .window(satuk::window::WindowId(2))
            .is_some_and(|window| window.floating.is_some())
    );
    assert_eq!(desktop.windows().count(), 2);
    assert!(
        desktop.workspaces()[0]
            .tiles
            .contains(&satuk::window::WindowId(1))
    );
    assert!(
        desktop.workspaces()[0]
            .floats
            .contains(&satuk::window::WindowId(2))
    );
}
