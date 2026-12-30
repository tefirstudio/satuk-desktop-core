mod support;

use satuk::bindings::{Action, Chord, Modifiers};
use satuk::config::Config;
use satuk::desktop::Desktop;
use satuk::effect::{ConfigOutcome, Effect};
use satuk::event::{Drag, DragKind, Phase, Request};
use satuk::geometry::{Pos, Rect, Size};
use satuk::output::{Output, OutputId};
use satuk::trace;
use satuk::window::{Kind, WindowId};
use support::output;

const FIXTURE: &str = include_str!("fixtures/replay.json");

fn laptop() -> Output {
    let mut output = output(0, "LVDS-1", Rect::new(0, 0, 1366, 768), 1.0);
    output.reserved.top = 32;
    output.primary = true;
    output
}

fn open(desktop: &mut Desktop, id: u64, app: &str) -> Vec<Effect> {
    desktop.apply(satuk::event::Event::WindowAdded(support::spec(
        id,
        app,
        Kind::Normal,
        None,
    )))
}

fn configure(effects: &[Effect], id: WindowId) -> Option<Rect> {
    effects.iter().find_map(|effect| match effect {
        Effect::Configure { window, rect } if *window == id => Some(*rect),
        _ => None,
    })
}

#[test]
fn recorded_fixture_replays_without_failures() {
    let trace = trace::load(FIXTURE).expect("fixture parses");
    assert_eq!(trace.version, 1);
    assert_eq!(trace.steps.len(), 10);
    let report = trace::replay(&trace);
    assert!(report.failures.is_empty(), "{:#?}", report.failures);
    assert_eq!(report.snapshots.len(), trace.steps.len());
    let replayed = trace::replay(&trace);
    assert_eq!(
        replayed, report,
        "replaying the same trace must be deterministic"
    );
}

#[test]
fn tile_float_restore_keeps_focus_and_geometry() {
    let (mut desktop, _) = Desktop::new(Config::default(), vec![laptop()]);
    open(&mut desktop, 1, "satuk-terminal");
    let effects = open(&mut desktop, 2, "satuk-files");
    assert_eq!(
        configure(&effects, WindowId(1)),
        Some(Rect::new(0, 32, 683, 736))
    );
    assert_eq!(
        configure(&effects, WindowId(2)),
        Some(Rect::new(683, 32, 683, 736))
    );
    assert_eq!(desktop.focus().window, Some(WindowId(2)));

    let floated = desktop.apply(satuk::event::Event::Key(Chord::new(
        Modifiers::SUPER | Modifiers::SHIFT,
        satuk::bindings::Key::Space,
    )));
    assert_eq!(desktop.focus().window, Some(WindowId(2)));
    assert_eq!(
        configure(&floated, WindowId(2)),
        Some(Rect::new(273, 179, 819, 441))
    );
    assert_eq!(
        configure(&floated, WindowId(1)),
        Some(Rect::new(0, 32, 1366, 736))
    );

    let restored = desktop.apply(satuk::event::Event::Key(Chord::new(
        Modifiers::SUPER | Modifiers::SHIFT,
        satuk::bindings::Key::Space,
    )));
    assert_eq!(desktop.focus().window, Some(WindowId(2)));
    assert_eq!(
        configure(&restored, WindowId(2)),
        Some(Rect::new(683, 32, 683, 736))
    );
    assert_eq!(
        configure(&restored, WindowId(1)),
        Some(Rect::new(0, 32, 683, 736))
    );

    let again = desktop.apply(satuk::event::Event::Action(Action::WindowToggleFloating));
    assert_eq!(
        configure(&again, WindowId(2)),
        Some(Rect::new(273, 179, 819, 441)),
        "floating geometry is remembered"
    );
    support::check(&desktop, "tile float restore");
}

#[test]
fn invalid_hotkey_rolls_back_the_whole_candidate() {
    let (mut desktop, _) = Desktop::new(Config::default(), vec![laptop()]);
    open(&mut desktop, 1, "satuk-terminal");
    open(&mut desktop, 2, "satuk-files");
    desktop.apply(satuk::event::Event::Action(
        Action::parse("window.focus.left").expect("known"),
    ));
    let before = desktop.snapshot();
    let bindings_before = desktop.config().bindings.iter().collect::<Vec<_>>();

    let effects = desktop.apply(satuk::event::Event::ConfigCandidate(String::from(
        "[desktop]\ngaps = 40\n\n[bindings]\n\"Super+Shift+Space\" = \"window.explode\"\n",
    )));
    assert!(
        matches!(
            effects.as_slice(),
            [Effect::Config(ConfigOutcome::Rejected(_))]
        ),
        "a rejected reload yields exactly one effect"
    );
    assert_eq!(
        desktop.snapshot(),
        before,
        "a rejected reload preserves windows, geometry and focus"
    );
    assert_eq!(
        desktop.config().bindings.iter().collect::<Vec<_>>(),
        bindings_before,
        "a rejected reload preserves keybindings"
    );
    assert_eq!(
        desktop.config().desktop.gaps,
        0,
        "the accepted part of a rejected file is not applied"
    );

    let pressed = desktop.apply(satuk::event::Event::Key(Chord::new(
        Modifiers::SUPER | Modifiers::SHIFT,
        satuk::bindings::Key::Space,
    )));
    assert!(
        pressed
            .iter()
            .any(|effect| matches!(effect, Effect::Configure { .. })),
        "the previous binding for the chord still works"
    );
}

#[test]
fn emergency_reset_always_reaches_safe_defaults() {
    let (mut desktop, _) = Desktop::new(Config::default(), vec![laptop()]);
    let effects = desktop.apply(satuk::event::Event::Key(Chord::RESET));
    assert!(
        effects
            .iter()
            .any(|effect| matches!(effect, Effect::Config(ConfigOutcome::Reset)))
    );
    assert!(
        effects
            .iter()
            .any(|effect| matches!(effect, Effect::Bindings(_)))
    );
    assert_eq!(
        desktop.config().bindings.get(Chord::RESET),
        Some(Action::ConfigReset)
    );
}

#[test]
fn focused_client_exit_focuses_the_previous_window() {
    let (mut desktop, _) = Desktop::new(Config::default(), vec![laptop()]);
    open(&mut desktop, 1, "one");
    open(&mut desktop, 2, "two");
    open(&mut desktop, 3, "three");
    assert_eq!(desktop.focus().window, Some(WindowId(3)));
    desktop.apply(satuk::event::Event::WindowRemoved(WindowId(3)));
    assert_eq!(desktop.focus().window, Some(WindowId(2)));
    desktop.apply(satuk::event::Event::WindowRemoved(WindowId(2)));
    assert_eq!(desktop.focus().window, Some(WindowId(1)));
    desktop.apply(satuk::event::Event::WindowRemoved(WindowId(1)));
    assert_eq!(desktop.focus().window, None);
    assert_eq!(desktop.windows().count(), 0);
}

#[test]
fn oversized_hints_never_break_the_tiling() {
    let (mut desktop, _) = Desktop::new(Config::default(), vec![laptop()]);
    let mut big = support::spec(1, "huge", Kind::Normal, None);
    big.min = Size::new(4000, 3000);
    desktop.apply(satuk::event::Event::WindowAdded(big));
    open(&mut desktop, 2, "small");
    assert_eq!(
        desktop
            .window(WindowId(1))
            .and_then(|window| window.configured),
        Some(Rect::new(0, 32, 683, 736))
    );
    support::check(&desktop, "oversized hints");
}

#[test]
fn unplug_during_a_drag_rehomes_the_window() {
    let (mut desktop, _) = Desktop::new(
        Config::default(),
        vec![
            output(0, "eDP-1", Rect::new(0, 0, 1366, 768), 1.0),
            output(1, "DP-1", Rect::new(1366, 0, 1920, 1080), 1.0),
        ],
    );
    let mut dialog = support::spec(1, "dialog", Kind::Dialog, None);
    dialog.floating = Some(Rect::new(1500, 100, 400, 300));
    desktop.apply(satuk::event::Event::WindowAdded(dialog));
    assert_eq!(
        desktop.window(WindowId(1)).and_then(|window| window.output),
        Some(OutputId(1))
    );
    desktop.apply(satuk::event::Event::Drag(Drag {
        window: WindowId(1),
        kind: DragKind::Move,
        phase: Phase::Start,
        pointer: Pos::new(1700, 200),
    }));
    desktop.apply(satuk::event::Event::Drag(Drag {
        window: WindowId(1),
        kind: DragKind::Move,
        phase: Phase::Update,
        pointer: Pos::new(1800, 260),
    }));
    assert_eq!(
        desktop
            .window(WindowId(1))
            .and_then(|window| window.floating),
        Some(Rect::new(1600, 160, 400, 300))
    );

    desktop.apply(satuk::event::Event::OutputRemoved(OutputId(1)));
    support::check(&desktop, "unplug during drag");
    let rect = desktop
        .window(WindowId(1))
        .and_then(|window| window.floating)
        .expect("still floating");
    let area = Rect::new(0, 0, 1366, 768);
    assert!(
        rect.x >= area.x
            && rect.right() <= area.right()
            && rect.y >= area.y
            && rect.bottom() <= area.bottom(),
        "the dialog is pulled inside the remaining output: {rect:?}"
    );
    let after = desktop.apply(satuk::event::Event::Drag(Drag {
        window: WindowId(1),
        kind: DragKind::Move,
        phase: Phase::Update,
        pointer: Pos::new(1900, 320),
    }));
    assert!(after.is_empty(), "the drag ended with the output");
}

#[test]
fn mixed_scale_outputs_tile_their_buffer_without_gaps() {
    let (mut desktop, _) = Desktop::new(
        Config::default(),
        vec![
            output(0, "eDP-1", Rect::new(0, 0, 1366, 768), 1.0),
            output(1, "DP-1", Rect::new(1366, 0, 1920, 1080), 2.0),
        ],
    );
    for id in 1..=5 {
        open(&mut desktop, id, "app");
    }
    desktop.apply(satuk::event::Event::Action(Action::OutputSelect(2)));
    for id in 6..=9 {
        open(&mut desktop, id, "app");
    }
    for workspace in desktop.workspaces() {
        if !desktop.is_workspace_visible(workspace.id) || workspace.tiles.len() < 2 {
            continue;
        }
        let Some(output) = desktop
            .outputs()
            .iter()
            .find(|output| desktop.active_workspace(output.id) == Some(workspace.id))
        else {
            continue;
        };
        let area = output.work_area().to_buffer(output.scale);
        let covered: i64 = workspace
            .tiles
            .iter()
            .filter_map(|id| desktop.window(*id))
            .filter_map(|window| window.configured)
            .map(|rect| {
                let buffer = rect.to_buffer(output.scale);
                i64::from(buffer.w.max(0)) * i64::from(buffer.h.max(0))
            })
            .sum();
        assert_eq!(
            covered,
            i64::from(area.w) * i64::from(area.h),
            "scale {} leaves gaps or overlaps in the buffer",
            output.scale.get()
        );
    }
    support::check(&desktop, "mixed scales");
}

#[test]
fn minimizing_and_restoring_keeps_geometry() {
    let (mut desktop, _) = Desktop::new(Config::default(), vec![laptop()]);
    open(&mut desktop, 1, "one");
    open(&mut desktop, 2, "two");
    let effects = desktop.apply(satuk::event::Event::WindowRequest {
        window: WindowId(2),
        request: Request::Minimize,
    });
    assert!(effects.iter().any(|effect| matches!(
        effect,
        Effect::Hide {
            window: WindowId(2)
        }
    )));
    assert_eq!(desktop.focus().window, Some(WindowId(1)));
    desktop.apply(satuk::event::Event::WindowRequest {
        window: WindowId(2),
        request: Request::Activate,
    });
    assert_eq!(desktop.focus().window, Some(WindowId(2)));
    assert_eq!(
        desktop
            .window(WindowId(2))
            .and_then(|window| window.configured),
        Some(Rect::new(683, 32, 683, 736))
    );
    support::check(&desktop, "minimize");
}
