use satuk::bindings::{Action, BindingError, Bindings, Chord, ChordError, Key, Modifiers};

#[test]
fn chords_normalize_and_round_trip() {
    let chord = Chord::parse(" super + shift + r ").expect("parses");
    assert_eq!(chord.to_string(), "Super+Shift+R");
    assert_eq!(Chord::parse("Super+Shift+R"), Ok(chord));
    assert_eq!(Chord::parse("mod4+space"), Chord::parse("Super+Space"));
    assert_eq!(Chord::parse("ctrl+x"), Chord::parse("Control+X"));
    assert_eq!(Key::parse("Prior"), Some(Key::PageUp));
    assert_eq!(Key::parse("f5"), Some(Key::F(5)));
    assert_eq!(Key::parse("f"), Some(Key::Char('F')));
    assert_eq!(Key::parse("f0"), None);
    assert_eq!(Key::parse("f25"), None);
    assert_eq!(Key::parse("minus"), Some(Key::Char('-')));
}

#[test]
fn malformed_chords_are_rejected() {
    assert_eq!(Chord::parse("Shift"), Err(ChordError::MissingKey));
    assert_eq!(Chord::parse(""), Err(ChordError::Empty));
    assert_eq!(Chord::parse("Super+nope"), Err(ChordError::Unknown));
    assert_eq!(Chord::parse("A+B"), Err(ChordError::Unknown));
    assert_eq!(Chord::parse("Ctrl+Control+X"), Err(ChordError::Duplicate));
    assert_eq!(Chord::parse("Super+"), Err(ChordError::Empty));
    assert_eq!(
        Chord::invalid_token("Super+nope+R").as_deref(),
        Some("nope")
    );
    assert_eq!(Chord::invalid_token("Super+Shift+R"), None);
}

#[test]
fn action_identifiers_round_trip() {
    for action in Action::ALL {
        assert_eq!(
            Action::parse(&action.id()).as_ref(),
            Some(&action),
            "{}",
            action.id()
        );
    }
    assert_eq!(
        Action::parse("workspace.42"),
        Some(Action::WorkspaceSelect(42))
    );
    assert_eq!(Action::parse("workspace.0"), None);
    assert_eq!(Action::parse("workspace.100"), None);
    assert_eq!(Action::parse("window.explode"), None);
    assert_eq!(Action::parse("session.shutdown"), None);
    assert_eq!(Action::parse("terminal"), None);
    assert!(Action::parse("window.focus.sideways").is_none());
}

#[test]
fn the_reset_chord_is_reserved() {
    let mut bindings = Bindings::defaults();
    assert_eq!(bindings.get(Chord::RESET), Some(Action::ConfigReset));
    assert_eq!(
        bindings.insert(Chord::RESET, Action::WindowClose),
        Err(BindingError::Reserved)
    );
    assert_eq!(bindings.remove(Chord::RESET), None);
    assert_eq!(bindings.get(Chord::RESET), Some(Action::ConfigReset));
    let chord = Chord::parse("Super+Space").expect("known");
    assert_eq!(bindings.get(chord), Some(Action::LauncherToggle));
    bindings
        .insert(chord, Action::TerminalOpen)
        .expect("not reserved");
    assert_eq!(bindings.get(chord), Some(Action::TerminalOpen));
    assert_eq!(bindings.chord_for(&Action::ConfigReset), Some(Chord::RESET));
}

#[test]
fn default_bindings_are_unique_and_reachable() {
    let bindings = Bindings::defaults();
    let mut seen = std::collections::BTreeSet::new();
    for (chord, _) in bindings.iter() {
        assert!(seen.insert(chord), "duplicate default chord {chord}");
        assert_eq!(
            Chord::parse(&chord.to_string()),
            Ok(chord),
            "default chord {chord} does not round trip"
        );
    }
    assert_eq!(seen.len(), bindings.len());
    assert_eq!(
        bindings.get(Chord::new(Modifiers::NONE, Key::Char('Q'))),
        None,
        "unmodified keys stay free for applications"
    );
}
