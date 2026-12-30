#![allow(dead_code)]

use std::collections::BTreeSet;

use satuk::bindings::{Action, Chord, Key, Modifiers};
use satuk::desktop::Desktop;
use satuk::event::Event;
use satuk::geometry::{Edges, Rect, Scale, Size};
use satuk::output::{Output, OutputId};
use satuk::window::{Kind, WindowId, WindowSpec};
use satuk::workspace::WorkspaceId;

pub struct Rng(pub u64);

impl Rng {
    pub fn new(seed: u64) -> Rng {
        Rng(seed.wrapping_add(0x9e3779b97f4a7c15))
    }

    pub fn next(&mut self) -> u64 {
        let mut z = self.0.wrapping_add(0x9e3779b97f4a7c15);
        self.0 = z;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d049bb133111eb);
        z ^ (z >> 31)
    }

    pub fn below(&mut self, bound: u64) -> u64 {
        self.next() % bound.max(1)
    }

    pub fn range(&mut self, min: i32, max: i32) -> i32 {
        min + i32::try_from(self.below(u64::try_from(max - min + 1).unwrap_or(1))).unwrap_or(0)
    }

    pub fn chance(&mut self, percent: u64) -> bool {
        self.below(100) < percent
    }

    pub fn pick<'a, T>(&mut self, items: &'a [T]) -> Option<&'a T> {
        (!items.is_empty()).then(|| &items[self.below(items.len() as u64) as usize])
    }
}

pub fn spec(id: u64, app: &str, kind: Kind, transient: Option<u64>) -> WindowSpec {
    WindowSpec {
        id: WindowId(id),
        app: app.to_string(),
        instance: app.to_string(),
        title: format!("{app} {id}"),
        kind,
        transient: transient.map(WindowId),
        min: Size::default(),
        floating: None,
        tiled: None,
        flags: Default::default(),
    }
}

pub fn output(id: u32, name: &str, logical: Rect, scale: f64) -> Output {
    Output::new(OutputId(id), name, logical, Scale::new(scale))
}

pub fn keyboard() -> Vec<Chord> {
    let keys = [
        Key::Char('Q'),
        Key::Char('F'),
        Key::Char('M'),
        Key::Char('H'),
        Key::Char('T'),
        Key::Char('L'),
        Key::Char('O'),
        Key::Char('G'),
    ];
    let mut chords = Vec::new();
    for key in keys {
        chords.push(Chord::new(Modifiers::SUPER, key));
        chords.push(Chord::new(Modifiers::SUPER | Modifiers::SHIFT, key));
    }
    for direction in [Key::Left, Key::Right, Key::Up, Key::Down] {
        chords.push(Chord::new(Modifiers::SUPER, direction));
        chords.push(Chord::new(Modifiers::SUPER | Modifiers::SHIFT, direction));
        chords.push(Chord::new(Modifiers::SUPER | Modifiers::CTRL, direction));
        chords.push(Chord::new(Modifiers::SUPER | Modifiers::ALT, direction));
    }
    for digit in b'1'..=b'9' {
        let key = Key::Char(char::from(digit));
        chords.push(Chord::new(Modifiers::SUPER, key));
        chords.push(Chord::new(Modifiers::SUPER | Modifiers::SHIFT, key));
    }
    chords.push(Chord::new(Modifiers::SUPER, Key::Space));
    chords.push(Chord::new(Modifiers::SUPER | Modifiers::SHIFT, Key::Space));
    chords.push(Chord::new(Modifiers::SUPER, Key::Char('[')));
    chords.push(Chord::new(Modifiers::SUPER, Key::Char(']')));
    chords.push(Chord::RESET);
    chords
}

pub fn live_windows(desktop: &Desktop) -> Vec<WindowId> {
    desktop.windows().map(|window| window.id).collect()
}

pub fn outputs(desktop: &Desktop) -> Vec<OutputId> {
    desktop.outputs().iter().map(|output| output.id).collect()
}

pub fn request(rng: &mut Rng, desktop: &Desktop, next_id: &mut u64) -> Option<Event> {
    let live = live_windows(desktop);
    let screens = outputs(desktop);
    let window = rng.pick(&live).copied();
    let screen = rng.pick(&screens).copied();
    Some(match rng.below(16) {
        0..=3 => {
            let id = WindowId(*next_id);
            *next_id += 1;
            let kind = match rng.below(5) {
                0 => Kind::Dialog,
                1 => Kind::Utility,
                2 => Kind::Splash,
                3 => Kind::Toolbar,
                _ => Kind::Normal,
            };
            let mut spec = spec(
                id.0,
                "satuk-terminal",
                kind,
                rng.pick(&live)
                    .filter(|_| rng.chance(30))
                    .map(|parent| parent.0),
            );
            if rng.chance(15) {
                spec.min = Size::new(rng.range(0, 4000), rng.range(0, 3000));
            }
            if rng.chance(20) {
                spec.tiled = Some(rng.chance(50));
            }
            if rng.chance(10) {
                spec.floating = Some(Rect::new(
                    rng.range(-2000, 3000),
                    rng.range(-2000, 3000),
                    rng.range(1, 900),
                    rng.range(1, 700),
                ));
            }
            Event::WindowAdded(spec)
        }
        4 => Event::WindowRemoved(window?),
        5 => Event::Action(Action::WindowToggleFloating),
        6 => Event::Action(match rng.below(4) {
            0 => Action::parse("window.focus.left"),
            1 => Action::parse("window.focus.right"),
            2 => Action::parse("window.focus.up"),
            _ => Action::parse("window.focus.down"),
        }?),
        7 => Event::Action(match rng.below(4) {
            0 => Action::parse("window.swap.left"),
            1 => Action::parse("window.swap.right"),
            2 => Action::parse("window.move.up"),
            _ => Action::parse("window.resize.down"),
        }?),
        8 => Event::Action(Action::WorkspaceSelect(rng.range(1, 9) as u32)),
        9 => Event::Action(Action::WorkspaceMoveWindow(rng.range(1, 6) as u32)),
        10 => Event::WindowRequest {
            window: window?,
            request: match rng.below(6) {
                0 => satuk::event::Request::Fullscreen(true),
                1 => satuk::event::Request::Fullscreen(false),
                2 => satuk::event::Request::Maximize(rng.chance(50)),
                3 => satuk::event::Request::Minimize,
                4 => satuk::event::Request::Restore,
                _ => satuk::event::Request::Activate,
            },
        },
        11 => {
            let id = OutputId(100 + rng.below(3) as u32);
            if screens.contains(&id) {
                Event::OutputRemoved(id)
            } else {
                let logical = match rng.below(4) {
                    0 => Rect::new(1366, 0, 1920, 1080),
                    1 => Rect::new(-1024, 200, 1024, 768),
                    2 => Rect::new(0, 768, 64, 64),
                    _ => Rect::new(10, 10, 1, 1),
                };
                let scale = match rng.below(3) {
                    0 => 1.0,
                    1 => 1.25,
                    _ => 2.0,
                };
                Event::OutputAdded(output(id.0, &format!("SCREEN-{}", id.0), logical, scale))
            }
        }
        12 => Event::OutputReserved {
            output: screen?,
            reserved: Edges::new(
                rng.range(0, 64),
                rng.range(0, 64),
                rng.range(0, 64),
                rng.range(0, 64),
            ),
        },
        13 => {
            let output = desktop.output(screen?)?;
            Event::OutputResized {
                output: output.id,
                logical: Rect::new(
                    output.logical.x,
                    output.logical.y,
                    rng.range(1, 2000),
                    rng.range(1, 1200),
                ),
            }
        }
        14 => Event::Key(*rng.pick(&keyboard())?),
        _ => match rng.below(3) {
            0 => Event::Action(Action::WindowSticky),
            1 => Event::ConfigCandidate(String::from("[desktop]\ngaps = 8\n")),
            _ => {
                Event::ConfigCandidate(String::from("[bindings]\n\"Super+Q\" = \"window.nope\"\n"))
            }
        },
    })
}

pub fn check(desktop: &Desktop, context: &str) {
    let mut listed = BTreeSet::new();
    for workspace in desktop.workspaces() {
        for id in workspace.tiles.iter().chain(workspace.floats.iter()) {
            assert!(
                listed.insert(*id),
                "{context}: window {id:?} listed more than once; tiles {:?} floats {:?} history {:?} focus {:?}",
                workspace.tiles,
                workspace.floats,
                desktop.history(),
                desktop.focus()
            );
            let Some(window) = desktop.window(*id) else {
                panic!("{context}: listed window {id:?} does not exist");
            };
            assert_eq!(
                window.workspace, workspace.id,
                "{context}: window {id:?} workspace mismatch"
            );
            assert_eq!(
                window.floating.is_some(),
                workspace.floats.contains(id),
                "{context}: window {id:?} mode mismatch"
            );
        }
    }
    let total = desktop.windows().count();
    assert_eq!(listed.len(), total, "{context}: unlisted windows exist");
    let mapped = |workspace: WorkspaceId| {
        desktop.workspace(workspace).is_some_and(|found| {
            found
                .output
                .is_some_and(|owner| desktop.output(owner).is_some())
        }) || desktop
            .outputs()
            .iter()
            .any(|output| desktop.active_workspace(output.id) == Some(workspace))
    };
    for workspace in desktop
        .workspaces()
        .iter()
        .filter(|workspace| mapped(workspace.id))
    {
        let rects: Vec<(WindowId, Rect, bool)> = workspace
            .tiles
            .iter()
            .filter_map(|id| {
                desktop.window(*id).and_then(|window| {
                    window
                        .configured
                        .map(|rect| (*id, rect, window.flags.fullscreen || window.flags.maximized))
                })
            })
            .collect();
        for (index, (first, a, raised_a)) in rects.iter().enumerate() {
            for (second, b, raised_b) in rects.iter().skip(index + 1) {
                assert!(
                    a.is_empty() || b.is_empty() || *raised_a || *raised_b || !a.intersects(*b),
                    "{context}: tiles {first:?} and {second:?} overlap on workspace {:?}",
                    workspace.id
                );
            }
        }
    }
    for window in desktop.windows() {
        assert!(
            listed.contains(&window.id),
            "{context}: window {:?} is not on any list",
            window.id
        );
        let Some(rect) = window.configured else {
            continue;
        };
        assert!(
            rect.w >= 0 && rect.h >= 0,
            "{context}: window {:?} has a negative size",
            window.id
        );
        let Some(output) = window.output.and_then(|id| desktop.output(id)) else {
            continue;
        };
        if window.flags.fullscreen {
            assert_eq!(
                rect, output.logical,
                "{context}: fullscreen window {:?} is not the whole output",
                window.id
            );
        } else if desktop.workspace(window.workspace).is_some() {
            let area = output.work_area();
            if window.floating.is_some() {
                assert!(
                    rect.is_empty() || rect.intersects(output.logical) || output.logical.is_empty(),
                    "{context}: floating window {:?} {rect:?} left the output {:?} work area {area:?} workspace {:?}",
                    window.id,
                    output.logical,
                    window.workspace
                );
            } else {
                assert!(
                    rect.x >= area.x
                        && rect.y >= area.y
                        && rect.right() <= area.right()
                        && rect.bottom() <= area.bottom(),
                    "{context}: tiled window {:?} {rect:?} escapes the work area {area:?}; workspace {:?} active {:?}",
                    window.id,
                    desktop.workspace(window.workspace),
                    desktop.snapshot().active
                );
            }
        }
    }
    if let Some(focus) = desktop.focus().window {
        let Some(window) = desktop.window(focus) else {
            panic!("{context}: focus points at a missing window");
        };
        assert!(
            !window.flags.minimized,
            "{context}: a minimized window keeps focus"
        );
        assert!(
            desktop.is_window_visible(focus),
            "{context}: an invisible window keeps focus"
        );
    }
    for output in desktop.outputs() {
        assert!(
            desktop
                .active_workspace(output.id)
                .is_some_and(|workspace| desktop.workspace(workspace).is_some()),
            "{context}: output {:?} has no active workspace",
            output.id
        );
    }
    if let Some(active) = desktop.active_output() {
        assert!(
            desktop.output(active).is_some(),
            "{context}: active output is missing"
        );
    }
    let history = desktop.history();
    let unique: BTreeSet<WindowId> = history.iter().copied().collect();
    assert_eq!(
        unique.len(),
        history.len(),
        "{context}: focus history has duplicates"
    );
    assert!(
        history.iter().all(|id| desktop.window(*id).is_some()),
        "{context}: focus history names a removed window"
    );
}
