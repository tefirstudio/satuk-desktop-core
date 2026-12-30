mod support;

use satuk::bindings::{Action, Chord, Key, Modifiers};
use satuk::config::Config;
use satuk::desktop::Desktop;
use satuk::effect::{ConfigOutcome, Effect};
use satuk::event::Event;
use satuk::geometry::Rect;
use satuk::output::{Output, OutputId};
use satuk::window::Kind;
use satuk::workspace::WorkspaceId;

use support::spec;

fn laptop() -> Output {
    let mut screen = support::output(0, "LVDS-1", Rect::new(0, 0, 1366, 768), 1.0);
    screen.reserved.top = 32;
    screen.primary = true;
    screen
}

fn open(desktop: &mut Desktop, id: u64, app: &str) {
    desktop.apply(Event::WindowAdded(spec(id, app, Kind::Normal, None)));
}

fn outcome(effects: &[Effect]) -> Option<&ConfigOutcome> {
    effects.iter().find_map(|found| match found {
        Effect::Config(outcome) => Some(outcome),
        _ => None,
    })
}

#[test]
fn an_accepted_candidate_changes_gaps_and_bindings() {
    let (mut desktop, _) = Desktop::new(Config::default(), vec![laptop()]);
    open(&mut desktop, 1, "satuk-terminal");
    open(&mut desktop, 2, "satuk-files");
    let before = desktop.snapshot();

    let effects = desktop.apply(Event::ConfigCandidate(String::from(
        "[desktop]\ngaps = 12\n\n[bindings]\n\"Super+Space\" = \"terminal.open\"\n",
    )));

    assert_eq!(
        outcome(&effects),
        Some(&ConfigOutcome::Accepted),
        "{effects:?}"
    );
    assert!(
        effects
            .iter()
            .any(|found| matches!(found, Effect::Bindings(_)))
    );
    assert_eq!(desktop.config().desktop.gaps, 12);
    assert_eq!(
        desktop
            .config()
            .bindings
            .get(Chord::parse("Super+Space").expect("chord")),
        Some(Action::TerminalOpen)
    );
    assert_eq!(
        desktop
            .config()
            .bindings
            .get(Chord::new(Modifiers::SUPER, Key::Char('Q'))),
        Some(Action::WindowClose),
        "defaults survive beside the user bindings"
    );

    let configured: Vec<&Effect> = effects
        .iter()
        .filter(|found| matches!(found, Effect::Configure { .. }))
        .collect();
    assert!(!configured.is_empty(), "windows are reconfigured");
    assert_ne!(desktop.snapshot(), before, "the layout moved");

    let parsed = Config::parse(&desktop.config_text()).expect("the live config serializes");
    assert_eq!(parsed.desktop.gaps, 12);
    assert_eq!(parsed, *desktop.config());
}

#[test]
fn a_rejected_candidate_preserves_windows_bindings_and_focus() {
    let (mut desktop, _) = Desktop::new(Config::default(), vec![laptop()]);
    open(&mut desktop, 1, "satuk-terminal");
    open(&mut desktop, 2, "satuk-files");
    desktop.apply(Event::Action(
        Action::parse("window.focus.left").expect("known"),
    ));
    let before = desktop.snapshot();
    let bindings: Vec<(Chord, Action)> = desktop.config().bindings.iter().collect();

    let effects = desktop.apply(Event::ConfigCandidate(String::from(
        "[desktop]\ngaps = 20\n\n[bindings]\n\"Super+Shift+Escape\" = \"window.close\"\n",
    )));

    match outcome(&effects) {
        Some(ConfigOutcome::Rejected(diagnostics)) => {
            assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
            assert_eq!(diagnostics[0].code, "bindings.reserved");
        }
        other => panic!("expected a rejection, got {other:?}"),
    }
    assert_eq!(effects.len(), 1, "a rejection yields exactly one effect");
    assert_eq!(desktop.snapshot(), before);
    assert_eq!(
        desktop.config().bindings.iter().collect::<Vec<_>>(),
        bindings
    );
    assert_eq!(desktop.config().desktop.gaps, 0);

    let pressed = desktop.apply(Event::Key(Chord::new(
        Modifiers::SUPER | Modifiers::SHIFT,
        Key::Space,
    )));
    assert!(
        pressed
            .iter()
            .any(|found| matches!(found, Effect::Configure { .. })),
        "the previous chord still toggles the floating state"
    );
}

#[test]
fn rollback_returns_to_the_last_accepted_configuration() {
    let (mut desktop, _) = Desktop::new(Config::default(), vec![laptop()]);
    desktop.apply(Event::ConfigCandidate(String::from(
        "[desktop]\ngaps = 12\n",
    )));
    assert_eq!(desktop.config().desktop.gaps, 12);

    let effects = desktop.apply(Event::ConfigRollback);
    assert_eq!(outcome(&effects), Some(&ConfigOutcome::Accepted));
    assert_eq!(desktop.config().desktop.gaps, 0);
    assert_eq!(
        desktop
            .config()
            .bindings
            .get(Chord::parse("Super+Space").expect("chord")),
        Some(Action::LauncherToggle)
    );

    let again = desktop.apply(Event::ConfigRollback);
    assert!(again.is_empty(), "nothing to roll back to");
}

#[test]
fn reset_always_lands_on_the_built_in_defaults() {
    let (mut desktop, _) = Desktop::new(Config::default(), vec![laptop()]);
    desktop.apply(Event::ConfigCandidate(String::from(
        "[desktop]\ngaps = 14\n\n[focus]\nfollow-pointer = true\n",
    )));
    assert_eq!(desktop.config().desktop.gaps, 14);

    let effects = desktop.apply(Event::ConfigReset);
    assert_eq!(outcome(&effects), Some(&ConfigOutcome::Reset));
    assert!(
        effects
            .iter()
            .any(|found| matches!(found, Effect::Bindings(_)))
    );
    assert_eq!(*desktop.config(), Config::default());

    let parsed = Config::parse(&desktop.config_text()).expect("defaults serialize");
    assert_eq!(parsed, Config::default());
}

#[test]
fn config_text_survives_a_full_session_lifecycle() {
    let (mut desktop, _) = Desktop::new(Config::default(), vec![laptop()]);
    open(&mut desktop, 1, "app");
    desktop.apply(Event::WindowRequest {
        window: satuk::window::WindowId(1),
        request: satuk::event::Request::Minimize,
    });
    let parsed = Config::parse(&desktop.config_text()).expect("still valid");
    assert_eq!(parsed, *desktop.config());
    assert_eq!(
        desktop.workspace(WorkspaceId(1)).map(|found| found.len()),
        Some(1)
    );
    assert_eq!(
        desktop.output(OutputId(0)).map(|found| found.name.as_str()),
        Some("LVDS-1")
    );
}
