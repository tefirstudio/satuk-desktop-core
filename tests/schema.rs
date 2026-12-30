use satuk::bindings::{Action, Chord, Key, Modifiers};
use satuk::config::{
    BatteryPolicy, Config, Edge, MAX_DURATION_MS, MAX_GAPS, MAX_MASTER, MAX_OUTER,
    MAX_PANEL_HEIGHT, MAX_RADIUS, MAX_WORKSPACES, MIN_MASTER, MIN_PANEL_HEIGHT, MIN_WORKSPACES,
    Module, Motion, Profile, Renderer,
};
use satuk::diagnostic::Diagnostic;
use satuk::layout::LayoutMode;

const VALID: &str = r###"version = 1

[desktop]
layout = "hybrid"
profile = "balanced"
theme = "system"
gaps = 8
radius = 8

[workspaces]
initial = 4
dynamic = true
per-output = true

[[panels]]
id = "primary"
output = "primary"
edge = "top"
height = 32
floating = false
left = ["launcher", "workspaces"]
center = ["window-title"]
right = ["network", "volume", "battery", "clock"]

[effects]
motion = "system"
duration-ms = 120
blur = false
shadows = true

[performance]
renderer = "auto"
idle-redraw = false
battery-policy = "adaptive"

[bindings]
"Super+Space" = "launcher.toggle"
"Super+Return" = "terminal.open"
"Super+Tab" = "workspace.overview"
"Super+Shift+Space" = "window.toggle-floating"
"Super+Shift+R" = "config.reload"
"###;

fn one(text: &str) -> Diagnostic {
    let problems = Config::parse(text).expect_err("document must not validate");
    assert_eq!(problems.len(), 1, "{problems:?}");
    problems.into_iter().next().expect("one diagnostic")
}

#[test]
fn the_reference_document_validates() {
    let config = Config::parse(VALID).expect("valid document");
    assert_eq!(config.version, satuk::SCHEMA_VERSION);
    assert_eq!(config.desktop.layout, LayoutMode::Hybrid);
    assert_eq!(config.desktop.profile, Profile::Balanced);
    assert_eq!(config.desktop.theme, "system");
    assert_eq!(config.desktop.gaps, 8);
    assert_eq!(config.desktop.radius, 8);
    assert_eq!(config.desktop.outer, 0);
    assert_eq!(config.desktop.master, 0.5);
    assert_eq!(config.workspaces.initial, 4);
    assert!(config.workspaces.dynamic);
    assert!(config.workspaces.per_output);
    assert_eq!(config.panels.len(), 1);
    let panel = &config.panels[0];
    assert_eq!(panel.id, "primary");
    assert_eq!(panel.output, "primary");
    assert_eq!(panel.edge, Edge::Top);
    assert_eq!(panel.height, 32);
    assert!(!panel.floating);
    assert_eq!(panel.left, vec![Module::Launcher, Module::Workspaces]);
    assert_eq!(panel.center, vec![Module::WindowTitle]);
    assert_eq!(
        panel.right,
        vec![
            Module::Network,
            Module::Volume,
            Module::Battery,
            Module::Clock
        ]
    );
    assert_eq!(config.effects.motion, Motion::System);
    assert_eq!(config.effects.duration_ms, 120);
    assert!(!config.effects.blur);
    assert!(config.effects.shadows);
    assert_eq!(config.performance.renderer, Renderer::Auto);
    assert!(!config.performance.idle_redraw);
    assert_eq!(config.performance.battery_policy, BatteryPolicy::Adaptive);
    assert_eq!(
        config
            .bindings
            .get(Chord::parse("Super+Space").expect("chord")),
        Some(Action::LauncherToggle)
    );
    assert_eq!(
        config
            .bindings
            .get(Chord::parse("Super+Return").expect("chord")),
        Some(Action::TerminalOpen)
    );
    assert_eq!(
        config
            .bindings
            .get(Chord::parse("Super+Tab").expect("chord")),
        Some(Action::WorkspaceOverview)
    );
    assert_eq!(
        config
            .bindings
            .get(Chord::parse("Super+Shift+Space").expect("chord")),
        Some(Action::WindowToggleFloating)
    );
    assert_eq!(
        config
            .bindings
            .get(Chord::parse("Super+Shift+R").expect("chord")),
        Some(Action::ConfigReload)
    );
    assert_eq!(config.bindings.get(Chord::RESET), Some(Action::ConfigReset));
    assert_eq!(
        config.bindings.get(Chord::parse("Super+Q").expect("chord")),
        Some(Action::WindowClose)
    );
    assert_eq!(config.rules.len(), 0);
    assert!(!config.focus.follow_pointer);
    assert!(config.focus.new_windows);
    assert_eq!(config.apps.terminal.as_deref(), Some("satuk-terminal"));
}

#[test]
fn the_serialized_document_parses_back() {
    let config = Config::parse(VALID).expect("valid document");
    let again = Config::parse(&config.to_toml()).expect("serialized document");
    assert_eq!(again, config);
    let default = Config::default();
    let again = Config::parse(&default.to_toml()).expect("serialized defaults");
    assert_eq!(again, default);
}

#[test]
fn an_empty_file_keeps_the_defaults() {
    assert_eq!(Config::parse(""), Ok(Config::default()));
    assert_eq!(Config::parse("\n\n"), Ok(Config::default()));
    assert_eq!(Config::parse("# only a note\n"), Ok(Config::default()));
}

#[test]
fn every_type_error_names_its_field_and_line() {
    let cases: [(&str, &str, u32); 12] = [
        ("version = \"one\"\n", "version", 1),
        ("[desktop]\nlayout = 3\n", "desktop.layout", 2),
        (
            "[desktop]\nprofile = [\"balanced\"]\n",
            "desktop.profile",
            2,
        ),
        ("[desktop]\ntheme = 7\n", "desktop.theme", 2),
        ("[desktop]\ngaps = \"eight\"\n", "desktop.gaps", 2),
        ("[desktop]\nmaster = \"half\"\n", "desktop.master", 2),
        (
            "[workspaces]\ninitial = \"four\"\n",
            "workspaces.initial",
            2,
        ),
        ("[workspaces]\ndynamic = 1\n", "workspaces.dynamic", 2),
        ("[workspaces]\nnames = \"solo\"\n", "workspaces.names", 2),
        ("[effects]\nblur = \"yes\"\n", "effects.blur", 2),
        (
            "[performance]\nidle-redraw = \"off\"\n",
            "performance.idle-redraw",
            2,
        ),
        ("[apps]\nterminal = 5\n", "apps.terminal", 2),
    ];
    for (text, field, line) in cases {
        let diagnostic = one(text);
        assert_eq!(diagnostic.code, "config.type", "{text}");
        assert!(diagnostic.key.starts_with("core.config.type"), "{text}");
        assert_eq!(diagnostic.field.as_deref(), Some(field), "{text}");
        assert_eq!(diagnostic.line, Some(line), "{text}");
    }
    let panels = "[[panels]]\nheight = 8.5\n";
    let diagnostic = one(panels);
    assert_eq!(diagnostic.field.as_deref(), Some("panels[0].height"));
    assert_eq!(diagnostic.line, Some(2));
    let rules = "[[rules]]\nfloating = 1\n";
    let diagnostic = one(rules);
    assert_eq!(diagnostic.field.as_deref(), Some("rules[0].floating"));
    let rules = "[[rules]]\n[rules.match]\nkind = 3\n";
    let diagnostic = one(rules);
    assert_eq!(diagnostic.field.as_deref(), Some("rules[0].match.kind"));
    assert_eq!(diagnostic.line, Some(3));
}

#[test]
fn unknown_keys_and_sections_are_reported() {
    let diagnostic = one("[desktop]\nnope = 1\n");
    assert_eq!(diagnostic.code, "config.unknown-key");
    assert_eq!(diagnostic.field.as_deref(), Some("desktop.nope"));
    assert_eq!(diagnostic.line, Some(2));

    let diagnostic = one("[nope]\nkey = 1\n");
    assert_eq!(diagnostic.code, "config.unknown-section");
    assert_eq!(diagnostic.field.as_deref(), Some("nope"));

    let diagnostic = one("stray = true\n");
    assert_eq!(diagnostic.code, "config.unknown-section");
    assert_eq!(diagnostic.field.as_deref(), Some("stray"));

    let diagnostic = one("[[panels]]\nside = \"left\"\n");
    assert_eq!(diagnostic.field.as_deref(), Some("panels[0].side"));

    let problems =
        Config::parse("[effects]\nunknown = 1\n[desktop]\nstray = 2\n").expect_err("two problems");
    assert_eq!(problems.len(), 2, "{problems:?}");
    assert_eq!(problems[0].field.as_deref(), Some("effects.unknown"));
    assert_eq!(problems[1].field.as_deref(), Some("desktop.stray"));
}

#[test]
fn every_range_bound_is_enforced() {
    let cases: [(&str, i64, i64, &str); 7] = [
        (
            "[desktop]\ngaps = {}\n",
            0,
            i64::from(MAX_GAPS),
            "desktop.gaps",
        ),
        (
            "[desktop]\nouter-gaps = {}\n",
            0,
            i64::from(MAX_OUTER),
            "desktop.outer-gaps",
        ),
        (
            "[desktop]\nradius = {}\n",
            0,
            i64::from(MAX_RADIUS),
            "desktop.radius",
        ),
        (
            "[workspaces]\ninitial = {}\n",
            i64::from(MIN_WORKSPACES),
            i64::from(MAX_WORKSPACES),
            "workspaces.initial",
        ),
        (
            "[[panels]]\nheight = {}\n",
            i64::from(MIN_PANEL_HEIGHT),
            i64::from(MAX_PANEL_HEIGHT),
            "panels[0].height",
        ),
        (
            "[effects]\nduration-ms = {}\n",
            0,
            i64::from(MAX_DURATION_MS),
            "effects.duration-ms",
        ),
        (
            "[[rules]]\nworkspace = {}\n",
            i64::from(MIN_WORKSPACES),
            i64::from(MAX_WORKSPACES),
            "rules[0].workspace",
        ),
    ];
    for (template, minimum, maximum, field) in cases {
        for value in [minimum - 1, minimum, maximum, maximum + 1] {
            let text = template.replace("{}", &value.to_string());
            if value < minimum || value > maximum {
                let diagnostic = one(&text);
                assert_eq!(diagnostic.code, "config.range", "{template} {value}");
                assert_eq!(
                    diagnostic.field.as_deref(),
                    Some(field),
                    "{template} {value}"
                );
                assert!(
                    diagnostic
                        .message(&satuk::locale::Catalog::english())
                        .contains(&minimum.to_string()),
                    "range message names the minimum: {template} {value}"
                );
            } else {
                assert!(
                    Config::parse(&text).is_ok(),
                    "{template} {value} must validate"
                );
            }
        }
    }
    for value in [-0.01, MIN_MASTER, MAX_MASTER, 0.91] {
        let text = format!("[desktop]\nmaster = {value}\n");
        if (MIN_MASTER..=MAX_MASTER).contains(&value) {
            assert!(Config::parse(&text).is_ok(), "master {value}");
        } else {
            let diagnostic = one(&text);
            assert_eq!(diagnostic.code, "config.range", "master {value}");
            assert_eq!(diagnostic.field.as_deref(), Some("desktop.master"));
        }
    }
}

#[test]
fn every_enum_accepts_its_names_and_rejects_others() {
    for name in ["floating", "master", "split", "hybrid"] {
        assert!(Config::parse(&format!("[desktop]\nlayout = \"{name}\"\n")).is_ok());
    }
    for name in ["minimal", "balanced", "expressive"] {
        assert!(Config::parse(&format!("[desktop]\nprofile = \"{name}\"\n")).is_ok());
    }
    for name in ["none", "system", "full"] {
        assert!(Config::parse(&format!("[effects]\nmotion = \"{name}\"\n")).is_ok());
    }
    for name in ["auto", "gpu", "software"] {
        assert!(Config::parse(&format!("[performance]\nrenderer = \"{name}\"\n")).is_ok());
    }
    for name in ["adaptive", "performance", "power-save"] {
        assert!(Config::parse(&format!("[performance]\nbattery-policy = \"{name}\"\n")).is_ok());
    }
    for name in ["top", "bottom", "left", "right"] {
        assert!(Config::parse(&format!("[[panels]]\nedge = \"{name}\"\n")).is_ok());
    }
    for name in ["normal", "dialog", "utility", "toolbar", "splash"] {
        assert!(Config::parse(&format!("[[rules]]\n[rules.match]\nkind = \"{name}\"\n")).is_ok());
    }
    let bad: [(&str, &str, &str); 7] = [
        (
            "[desktop]\nlayout = \"tiling\"\n",
            "desktop.layout",
            "config.enum",
        ),
        (
            "[desktop]\nprofile = \"gaming\"\n",
            "desktop.profile",
            "config.enum",
        ),
        (
            "[effects]\nmotion = \"all\"\n",
            "effects.motion",
            "config.enum",
        ),
        (
            "[performance]\nrenderer = \"cpu\"\n",
            "performance.renderer",
            "config.enum",
        ),
        (
            "[performance]\nbattery-policy = \"turbo\"\n",
            "performance.battery-policy",
            "config.enum",
        ),
        (
            "[[panels]]\nedge = \"middle\"\n",
            "panels[0].edge",
            "config.enum",
        ),
        (
            "[[rules]]\n[rules.match]\nkind = \"popup\"\n",
            "rules[0].match.kind",
            "config.enum",
        ),
    ];
    for (text, field, code) in bad {
        let diagnostic = one(text);
        assert_eq!(diagnostic.code, code, "{text}");
        assert_eq!(diagnostic.field.as_deref(), Some(field), "{text}");
    }
}

#[test]
fn every_binding_failure_class_is_reported() {
    let diagnostic = one("[bindings]\n\"Super+Nope\" = \"launcher.toggle\"\n");
    assert_eq!(diagnostic.code, "bindings.chord");
    assert_eq!(diagnostic.key, "core.config.chord");
    assert_eq!(
        diagnostic.args.get("token").map(String::as_str),
        Some("Nope")
    );
    assert_eq!(diagnostic.line, Some(2));
    assert_eq!(diagnostic.hint.as_deref(), Some("core.hint.chord"));

    let diagnostic = one("[bindings]\n\"Super+X\" = \"window.explode\"\n");
    assert_eq!(diagnostic.code, "bindings.action");
    assert_eq!(
        diagnostic.hint.as_deref(),
        Some("core.hint.actions"),
        "unknown actions name the supported list"
    );

    let text =
        "[bindings]\n\"Super+Space\" = \"launcher.toggle\"\n\"Super+space\" = \"terminal.open\"\n";
    let problems = Config::parse(text).expect_err("conflict");
    assert_eq!(problems.len(), 1, "{problems:?}");
    let diagnostic = &problems[0];
    assert_eq!(diagnostic.code, "bindings.conflict");
    assert_eq!(diagnostic.line, Some(3));
    assert_eq!(diagnostic.args.get("other").map(String::as_str), Some("2"));

    let diagnostic = one("[bindings]\n\"Super+Shift+Escape\" = \"window.close\"\n");
    assert_eq!(diagnostic.code, "bindings.reserved");

    let diagnostic = one("[bindings]\n\"Super\" = \"launcher.toggle\"\n");
    assert_eq!(diagnostic.key, "core.config.chord-key");

    let diagnostic = one("[bindings]\n\"Ctrl+Control+X\" = \"window.close\"\n");
    assert_eq!(diagnostic.key, "core.config.chord-repeat");
}

#[test]
fn user_bindings_override_defaults_and_keep_the_rest() {
    let config =
        Config::parse("[bindings]\n\"Super+Space\" = \"terminal.open\"\n").expect("valid bindings");
    assert_eq!(
        config
            .bindings
            .get(Chord::parse("Super+Space").expect("chord")),
        Some(Action::TerminalOpen)
    );
    assert_eq!(
        config.bindings.get(Chord::parse("Super+Q").expect("chord")),
        Some(Action::WindowClose)
    );
    assert_eq!(
        config
            .bindings
            .get(Chord::new(Modifiers::SUPER, Key::Char('1'))),
        Some(Action::WorkspaceSelect(1))
    );
    assert_eq!(config.bindings.get(Chord::RESET), Some(Action::ConfigReset));
}

#[test]
fn value_formats_are_enforced() {
    let diagnostic = one("[desktop]\ntheme = \"System\"\n");
    assert_eq!(diagnostic.code, "config.theme");
    assert!(Config::parse("[desktop]\ntheme = \"dark-2026\"\n").is_ok());

    let diagnostic = one("[apps]\nterminal = \"bad_app\"\n");
    assert_eq!(diagnostic.code, "config.app-id");
    assert!(Config::parse("[apps]\nterminal = \"org.satuk.Files\"\n").is_ok());
    assert!(Config::parse("[apps]\nfiles = \"files\"\n").is_ok());

    let diagnostic = one("[[panels]]\nid = \"a\"\n[[panels]]\nid = \"a\"\n");
    assert_eq!(diagnostic.code, "config.panel-id");
    assert_eq!(diagnostic.args.get("other").map(String::as_str), Some("2"));

    let diagnostic = one("[[panels]]\noutput = \"\"\n");
    assert_eq!(diagnostic.code, "config.empty");
    assert!(Config::parse("[[panels]]\noutput = \"*\"\n").is_ok());
    assert!(Config::parse("[[panels]]\noutput = \"DP-3\"\n").is_ok());

    let diagnostic = one("[workspaces]\nnames = [\"first\", \"\"]\n");
    assert_eq!(diagnostic.field.as_deref(), Some("workspaces.names[1]"));

    let diagnostic = one("[workspaces]\ninitial = 2\nnames = [\"a\", \"b\", \"c\"]\n");
    assert_eq!(diagnostic.code, "config.names-count");
    assert!(Config::parse("[workspaces]\ninitial = 2\nnames = [\"a\", \"b\"]\n").is_ok());
}

#[test]
fn syntax_errors_carry_the_line() {
    let diagnostic = one("version = 1\n[broken\n");
    assert_eq!(diagnostic.code, "config.syntax");
    assert_eq!(diagnostic.line, Some(2));
}

#[test]
fn truncating_the_document_never_panics() {
    for end in 0..=VALID.len() {
        if !VALID.is_char_boundary(end) {
            continue;
        }
        let _ = Config::parse(&VALID[..end]);
    }
    let mut scrambled = VALID.to_string();
    scrambled.insert_str(0, "]}}");
    let _ = Config::parse(&scrambled);
    let _ = Config::parse(&format!("{VALID}[nope]\nx = [1,\n"));
}

#[test]
fn every_field_of_every_section_rejects_a_wrong_type() {
    let numeric = [
        "gaps",
        "radius",
        "outer-gaps",
        "master",
        "initial",
        "height",
        "duration-ms",
    ];
    let flags = [
        "dynamic",
        "per-output",
        "floating",
        "blur",
        "shadows",
        "idle-redraw",
        "follow-pointer",
        "new-windows",
        "urgent",
    ];
    let lists = ["names", "left"];
    let textish = [
        "version",
        "theme",
        "terminal",
        "layout",
        "profile",
        "edge",
        "motion",
        "renderer",
        "battery-policy",
    ];
    let cases: Vec<(String, String)> = numeric
        .iter()
        .chain(lists.iter())
        .chain(flags.iter())
        .chain(textish.iter())
        .map(|probe| {
            let value = if numeric.contains(probe) {
                "\"wrong\"".to_string()
            } else if flags.contains(probe) {
                "42".to_string()
            } else if lists.contains(probe) {
                "\"text\"".to_string()
            } else {
                "[1]".to_string()
            };
            let place = if section_of(probe) == "panels" {
                format!("panels[0].{probe}")
            } else if *probe == "version" {
                "version".to_string()
            } else {
                format!("{}.{}", section_of(probe), probe)
            };
            let text = if *probe == "version" {
                format!("version = {value}\n")
            } else if section_of(probe) == "panels" {
                format!("[[panels]]\n{probe} = {value}\n")
            } else {
                format!("[{}]\n{probe} = {value}\n", section_of(probe))
            };
            (text, place)
        })
        .collect();
    assert_eq!(cases.len(), 27);
    for (text, field) in cases {
        let diagnostic = one(&text);
        assert_eq!(
            diagnostic.code, "config.type",
            "probe {field} produced {diagnostic:?}"
        );
        assert_eq!(diagnostic.field.as_deref(), Some(field.as_str()));
    }
}

fn section_of(key: &str) -> &str {
    match key {
        "version" => "top",
        "layout" | "profile" | "theme" | "gaps" | "radius" | "outer-gaps" | "master" => "desktop",
        "initial" | "dynamic" | "per-output" | "names" => "workspaces",
        "edge" | "height" | "floating" | "left" => "panels",
        "motion" | "duration-ms" | "blur" | "shadows" => "effects",
        "renderer" | "idle-redraw" | "battery-policy" => "performance",
        "follow-pointer" | "new-windows" | "urgent" => "focus",
        _ => "apps",
    }
}
