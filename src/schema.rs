use std::collections::BTreeMap;
use std::ops::Range;
use std::path::{Path, PathBuf};

use toml_edit::{ArrayOfTables, Document, Item, Key, Table, Value};

use crate::SCHEMA_VERSION;
use crate::bindings::{Action, Chord, ChordError};
use crate::config::{
    BatteryPolicy, Config, Edge, MAX_DURATION_MS, MAX_GAPS, MAX_MASTER, MAX_OUTER,
    MAX_PANEL_HEIGHT, MAX_RADIUS, MAX_WORKSPACES, MIN_MASTER, MIN_PANEL_HEIGHT, MIN_WORKSPACES,
    Module, Motion, Panel, Profile, Renderer, Rule,
};
use crate::diagnostic::{Diagnostic, Diagnostics};
use crate::layout::LayoutMode;
use crate::window::Kind;

const LAYOUTS: &str = "floating, master, split, hybrid";
const PROFILES: &str = "minimal, balanced, expressive";
const MOTIONS: &str = "none, system, full";
const RENDERERS: &str = "auto, gpu, software";
const BATTERY: &str = "adaptive, performance, power-save";
const EDGES: &str = "top, bottom, left, right";
const KINDS: &str = "normal, dialog, utility, toolbar, splash";
const MODULES: &str = "launcher, workspaces, window-title, taskbar, tray, network, volume, brightness, battery, bluetooth, clock, calendar, media, notifications, show-desktop, spacer";

pub fn parse(text: &str) -> Result<Config, Diagnostics> {
    let document = match Document::parse(text) {
        Ok(document) => document,
        Err(error) => return Err(vec![syntax(text, &error)]),
    };
    let mut state = State {
        source: text,
        problems: Vec::new(),
    };
    let mut config = Config::default();
    let mut claimed: BTreeMap<String, u32> = BTreeMap::new();
    let root = document.as_table();
    for (key, item) in root.iter() {
        match key {
            "version" => version(&mut state, item, &mut config),
            "desktop" => desktop(&mut state, item, &mut config),
            "workspaces" => workspaces(&mut state, item, &mut config),
            "panels" => panels(&mut state, item, &mut config, &mut claimed),
            "effects" => effects(&mut state, item, &mut config),
            "performance" => performance(&mut state, item, &mut config),
            "bindings" => bindings(&mut state, item, &mut config),
            "rules" => rules(&mut state, item, &mut config),
            "focus" => focus(&mut state, item, &mut config),
            "apps" => apps(&mut state, item, &mut config),
            other => {
                let line = root
                    .get_key_value(other)
                    .and_then(|(found, _)| key_line(text, found));
                state.fail(
                    Diagnostic::error(
                        "config.unknown-section",
                        "core.config.unknown-section",
                        Some(other.to_string()),
                        line,
                    )
                    .with("section", other),
                );
            }
        }
    }
    if state.problems.is_empty() {
        Ok(config)
    } else {
        Err(state.problems)
    }
}

fn syntax(source: &str, error: &toml_edit::TomlError) -> Diagnostic {
    let line = error.span().map(|span| line_at(source, span.start));
    Diagnostic::error("config.syntax", "core.config.syntax", None, line)
        .with("error", error.message())
}

struct State<'a> {
    source: &'a str,
    problems: Diagnostics,
}

impl State<'_> {
    fn fail(&mut self, diagnostic: Diagnostic) {
        self.problems.push(diagnostic);
    }

    fn wrong_type(&mut self, field: &str, item: &Item, key: &str) {
        let line = item_line(self.source, item);
        self.fail(Diagnostic::error(
            "config.type",
            key,
            Some(field.to_string()),
            line,
        ));
    }

    fn want_text<'a>(&mut self, item: &'a Item, field: &str) -> Option<&'a str> {
        let text = item.as_value().and_then(Value::as_str);
        if text.is_none() {
            self.wrong_type(field, item, "core.config.type-text");
        }
        text
    }

    fn want_flag(&mut self, item: &Item, field: &str) -> Option<bool> {
        let found = item.as_value().and_then(Value::as_bool);
        if found.is_none() {
            self.wrong_type(field, item, "core.config.type-boolean");
        }
        found
    }

    fn want_integer(&mut self, item: &Item, field: &str) -> Option<i64> {
        let found = item.as_value().and_then(Value::as_integer);
        if found.is_none() {
            self.wrong_type(field, item, "core.config.type-integer");
        }
        found
    }

    fn want_number(&mut self, item: &Item, field: &str) -> Option<f64> {
        let found = item.as_value().and_then(|value| {
            value
                .as_float()
                .or_else(|| value.as_integer().map(|found| found as f64))
        });
        if found.is_none() {
            self.wrong_type(field, item, "core.config.type-number");
        }
        found
    }

    fn bounded(&mut self, item: &Item, field: &str, minimum: i64, maximum: i64) -> Option<i64> {
        let found = self.want_integer(item, field)?;
        if found < minimum || found > maximum {
            let line = item_line(self.source, item);
            self.fail(
                Diagnostic::error(
                    "config.range",
                    "core.config.range",
                    Some(field.to_string()),
                    line,
                )
                .with("min", minimum)
                .with("max", maximum),
            );
            return None;
        }
        Some(found)
    }

    fn want_choice<T>(
        &mut self,
        item: &Item,
        field: &str,
        parse: fn(&str) -> Option<T>,
        values: &str,
    ) -> Option<T> {
        let text = self.want_text(item, field)?;
        let found = parse(text);
        if found.is_none() {
            let line = item_line(self.source, item);
            self.fail(
                Diagnostic::error(
                    "config.enum",
                    "core.config.enum",
                    Some(field.to_string()),
                    line,
                )
                .with("values", values),
            );
        }
        found
    }

    fn want_modules(&mut self, item: &Item, field: &str) -> Vec<Module> {
        let mut found = Vec::new();
        let Some(list) = item.as_value().and_then(Value::as_array) else {
            self.wrong_type(field, item, "core.config.type-list");
            return found;
        };
        for (index, value) in list.iter().enumerate() {
            let slot = format!("{field}[{index}]");
            match value.as_str().and_then(Module::parse) {
                Some(module) => found.push(module),
                None => {
                    let line = value_line(self.source, value);
                    let missing_text = value.as_str().is_none();
                    let key = if missing_text {
                        "core.config.type-text"
                    } else {
                        "core.config.module"
                    };
                    let mut diagnostic = Diagnostic::error("config.module", key, Some(slot), line);
                    if !missing_text {
                        diagnostic = diagnostic.with("values", MODULES);
                    }
                    self.fail(diagnostic);
                }
            }
        }
        found
    }

    fn want_names(&mut self, item: &Item, field: &str) -> Option<Vec<String>> {
        let list = item.as_value().and_then(Value::as_array);
        let Some(list) = list else {
            self.wrong_type(field, item, "core.config.type-list");
            return None;
        };
        let mut names = Vec::new();
        for (index, value) in list.iter().enumerate() {
            let slot = format!("{field}[{index}]");
            match value.as_str() {
                Some(text) if !text.is_empty() => names.push(text.to_string()),
                Some(_) => {
                    let line = value_line(self.source, value);
                    self.fail(Diagnostic::error(
                        "config.empty",
                        "core.config.empty",
                        Some(slot),
                        line,
                    ));
                }
                None => {
                    self.wrong_type(&slot, &Item::Value(value.clone()), "core.config.type-text")
                }
            }
        }
        Some(names)
    }

    fn want_identity(&mut self, item: &Item, field: &str) -> Option<String> {
        let text = self.want_text(item, field)?;
        if text.is_empty() {
            let line = item_line(self.source, item);
            self.fail(Diagnostic::error(
                "config.empty",
                "core.config.empty",
                Some(field.to_string()),
                line,
            ));
            return None;
        }
        Some(text.to_string())
    }

    fn want_app_id(&mut self, item: &Item, field: &str) -> Option<String> {
        let text = self.want_text(item, field)?;
        if !valid_app_id(text) {
            let line = item_line(self.source, item);
            self.fail(Diagnostic::error(
                "config.app-id",
                "core.config.app-id",
                Some(field.to_string()),
                line,
            ));
            return None;
        }
        Some(text.to_string())
    }
}

fn section<'a>(state: &mut State, item: &'a Item, field: &str) -> Option<&'a Table> {
    let table = item.as_table();
    if table.is_none() {
        state.wrong_type(field, item, "core.config.type-table");
    }
    table
}

fn array_section<'a>(state: &mut State, item: &'a Item, field: &str) -> Option<&'a ArrayOfTables> {
    let tables = item.as_array_of_tables();
    if tables.is_none() {
        state.wrong_type(field, item, "core.config.type-list");
    }
    tables
}

fn line_at(source: &str, offset: usize) -> u32 {
    let bound = offset.min(source.len());
    let mut line = 1;
    for byte in &source.as_bytes()[..bound] {
        if *byte == b'\n' {
            line += 1;
        }
    }
    line
}

fn span_line(source: &str, span: Option<Range<usize>>) -> Option<u32> {
    span.map(|found| line_at(source, found.start))
}

fn item_line(source: &str, item: &Item) -> Option<u32> {
    span_line(source, item.span())
}

fn value_line(source: &str, value: &Value) -> Option<u32> {
    span_line(source, value.span())
}

fn key_line(source: &str, key: &Key) -> Option<u32> {
    span_line(source, key.span())
}

fn unknown_key(state: &mut State, table: &Table, key: &str, field: &str) {
    let line = table
        .get_key_value(key)
        .and_then(|(found, _)| key_line(state.source, found));
    state.fail(Diagnostic::error(
        "config.unknown-key",
        "core.config.unknown-key",
        Some(field.to_string()),
        line,
    ));
}

fn valid_theme(text: &str) -> bool {
    (1..=64).contains(&text.chars().count())
        && text
            .chars()
            .all(|found| found.is_ascii_lowercase() || found.is_ascii_digit() || found == '-')
}

fn valid_app_id(text: &str) -> bool {
    !text.is_empty()
        && text.split('.').all(|part| {
            !part.is_empty()
                && part
                    .chars()
                    .all(|found| found.is_ascii_alphanumeric() || found == '-')
        })
}

fn version(state: &mut State, item: &Item, config: &mut Config) {
    match item.as_value().and_then(Value::as_integer) {
        Some(found) if found == i64::from(SCHEMA_VERSION) => config.version = SCHEMA_VERSION,
        Some(found) => {
            let line = item_line(state.source, item);
            state.fail(
                Diagnostic::error(
                    "config.version",
                    "core.config.version",
                    Some("version".to_string()),
                    line,
                )
                .with("version", found),
            );
        }
        None => state.wrong_type("version", item, "core.config.type-integer"),
    }
}

fn desktop(state: &mut State, item: &Item, config: &mut Config) {
    let Some(table) = section(state, item, "desktop") else {
        return;
    };
    for (key, entry) in table.iter() {
        let field = format!("desktop.{key}");
        match key {
            "layout" => {
                if let Some(found) = state.want_choice(entry, &field, LayoutMode::parse, LAYOUTS) {
                    config.desktop.layout = found;
                }
            }
            "profile" => {
                if let Some(found) = state.want_choice(entry, &field, Profile::parse, PROFILES) {
                    config.desktop.profile = found;
                }
            }
            "theme" => {
                if let Some(found) = state.want_text(entry, &field) {
                    if valid_theme(found) {
                        config.desktop.theme = found.to_string();
                    } else {
                        let line = item_line(state.source, entry);
                        state.fail(Diagnostic::error(
                            "config.theme",
                            "core.config.theme",
                            Some(field.clone()),
                            line,
                        ));
                    }
                }
            }
            "gaps" => {
                if let Some(found) = state.bounded(entry, &field, 0, i64::from(MAX_GAPS)) {
                    config.desktop.gaps = found as i32;
                }
            }
            "radius" => {
                if let Some(found) = state.bounded(entry, &field, 0, i64::from(MAX_RADIUS)) {
                    config.desktop.radius = found as i32;
                }
            }
            "outer-gaps" => {
                if let Some(found) = state.bounded(entry, &field, 0, i64::from(MAX_OUTER)) {
                    config.desktop.outer = found as i32;
                }
            }
            "master" => {
                if let Some(found) = state.want_number(entry, &field) {
                    if (MIN_MASTER..=MAX_MASTER).contains(&found) {
                        config.desktop.master = found;
                    } else {
                        let line = item_line(state.source, entry);
                        state.fail(
                            Diagnostic::error(
                                "config.range",
                                "core.config.range",
                                Some(field.clone()),
                                line,
                            )
                            .with("min", MIN_MASTER)
                            .with("max", MAX_MASTER),
                        );
                    }
                }
            }
            other => unknown_key(state, table, other, &field),
        }
    }
}

fn workspaces(state: &mut State, item: &Item, config: &mut Config) {
    let Some(table) = section(state, item, "workspaces") else {
        return;
    };
    for (key, entry) in table.iter() {
        let field = format!("workspaces.{key}");
        match key {
            "initial" => {
                if let Some(found) = state.bounded(
                    entry,
                    &field,
                    i64::from(MIN_WORKSPACES),
                    i64::from(MAX_WORKSPACES),
                ) {
                    config.workspaces.initial = found as u32;
                }
            }
            "dynamic" => {
                if let Some(found) = state.want_flag(entry, &field) {
                    config.workspaces.dynamic = found;
                }
            }
            "per-output" => {
                if let Some(found) = state.want_flag(entry, &field) {
                    config.workspaces.per_output = found;
                }
            }
            "names" => {
                if let Some(names) = state.want_names(entry, &field) {
                    if names.len() > config.workspaces.initial as usize {
                        let line = item_line(state.source, entry);
                        state.fail(
                            Diagnostic::error(
                                "config.names-count",
                                "core.config.names-count",
                                Some("workspaces.names".to_string()),
                                line,
                            )
                            .with("max", config.workspaces.initial),
                        );
                    }
                    config.workspaces.names = names;
                }
            }
            other => unknown_key(state, table, other, &field),
        }
    }
}

fn panels(
    state: &mut State,
    item: &Item,
    config: &mut Config,
    claimed: &mut BTreeMap<String, u32>,
) {
    let Some(tables) = array_section(state, item, "panels") else {
        return;
    };
    config.panels.clear();
    for (index, table) in tables.iter().enumerate() {
        let prefix = format!("panels[{index}]");
        let mut panel = Panel::default();
        for (key, entry) in table.iter() {
            let field = format!("{prefix}.{key}");
            match key {
                "id" => {
                    if let Some(found) = state.want_identity(entry, &field) {
                        let line = item_line(state.source, entry);
                        if let Some(other) = claimed.get(&found) {
                            state.fail(
                                Diagnostic::error(
                                    "config.panel-id",
                                    "core.config.panel-id",
                                    Some(field.clone()),
                                    line,
                                )
                                .with("id", found.clone())
                                .with("other", other),
                            );
                        } else {
                            claimed.insert(found.clone(), line.unwrap_or(0));
                            panel.id = found;
                        }
                    }
                }
                "output" => {
                    if let Some(found) = state.want_identity(entry, &field) {
                        panel.output = found;
                    }
                }
                "edge" => {
                    if let Some(found) = state.want_choice(entry, &field, Edge::parse, EDGES) {
                        panel.edge = found;
                    }
                }
                "height" => {
                    if let Some(found) = state.bounded(
                        entry,
                        &field,
                        i64::from(MIN_PANEL_HEIGHT),
                        i64::from(MAX_PANEL_HEIGHT),
                    ) {
                        panel.height = found as u32;
                    }
                }
                "floating" => {
                    if let Some(found) = state.want_flag(entry, &field) {
                        panel.floating = found;
                    }
                }
                "left" => panel.left = state.want_modules(entry, &field),
                "center" => panel.center = state.want_modules(entry, &field),
                "right" => panel.right = state.want_modules(entry, &field),
                other => unknown_key(state, table, other, &field),
            }
        }
        config.panels.push(panel);
    }
}

fn effects(state: &mut State, item: &Item, config: &mut Config) {
    let Some(table) = section(state, item, "effects") else {
        return;
    };
    for (key, entry) in table.iter() {
        let field = format!("effects.{key}");
        match key {
            "motion" => {
                if let Some(found) = state.want_choice(entry, &field, Motion::parse, MOTIONS) {
                    config.effects.motion = found;
                }
            }
            "duration-ms" => {
                if let Some(found) = state.bounded(entry, &field, 0, i64::from(MAX_DURATION_MS)) {
                    config.effects.duration_ms = found as u32;
                }
            }
            "blur" => {
                if let Some(found) = state.want_flag(entry, &field) {
                    config.effects.blur = found;
                }
            }
            "shadows" => {
                if let Some(found) = state.want_flag(entry, &field) {
                    config.effects.shadows = found;
                }
            }
            other => unknown_key(state, table, other, &field),
        }
    }
}

fn performance(state: &mut State, item: &Item, config: &mut Config) {
    let Some(table) = section(state, item, "performance") else {
        return;
    };
    for (key, entry) in table.iter() {
        let field = format!("performance.{key}");
        match key {
            "renderer" => {
                if let Some(found) = state.want_choice(entry, &field, Renderer::parse, RENDERERS) {
                    config.performance.renderer = found;
                }
            }
            "idle-redraw" => {
                if let Some(found) = state.want_flag(entry, &field) {
                    config.performance.idle_redraw = found;
                }
            }
            "battery-policy" => {
                if let Some(found) = state.want_choice(entry, &field, BatteryPolicy::parse, BATTERY)
                {
                    config.performance.battery_policy = found;
                }
            }
            other => unknown_key(state, table, other, &field),
        }
    }
}

fn bindings(state: &mut State, item: &Item, config: &mut Config) {
    let Some(table) = section(state, item, "bindings") else {
        return;
    };
    let mut seen: BTreeMap<Chord, Option<u32>> = BTreeMap::new();
    for (key, entry) in table.iter() {
        let field = format!("bindings.{key}");
        let line = table
            .get_key_value(key)
            .and_then(|(found, _)| key_line(state.source, found));
        match Chord::parse(key) {
            Ok(chord) => {
                if chord == Chord::RESET {
                    state.fail(
                        Diagnostic::error(
                            "bindings.reserved",
                            "core.config.reserved",
                            Some(field.clone()),
                            line,
                        )
                        .with("chord", key)
                        .hinted("core.hint.chord"),
                    );
                    continue;
                }
                if let Some(other) = seen.get(&chord) {
                    state.fail(
                        Diagnostic::error(
                            "bindings.conflict",
                            "core.config.conflict",
                            Some(field.clone()),
                            line,
                        )
                        .with("chord", key)
                        .with("other", other.unwrap_or(0)),
                    );
                    continue;
                }
                seen.insert(chord, line);
                let action = state.want_text(entry, &field).and_then(|text| {
                    let found = Action::parse(text);
                    if found.is_none() {
                        let place = item_line(state.source, entry);
                        state.fail(
                            Diagnostic::error(
                                "bindings.action",
                                "core.config.action",
                                Some(field.clone()),
                                place,
                            )
                            .with("action", text)
                            .hinted("core.hint.actions"),
                        );
                    }
                    found
                });
                if let Some(action) = action {
                    let _ = config.bindings.insert(chord, action);
                }
            }
            Err(ChordError::MissingKey) => state.fail(
                Diagnostic::error("bindings.chord", "core.config.chord-key", Some(field), line)
                    .with("chord", key)
                    .hinted("core.hint.chord"),
            ),
            Err(ChordError::Duplicate) => state.fail(
                Diagnostic::error(
                    "bindings.chord",
                    "core.config.chord-repeat",
                    Some(field),
                    line,
                )
                .with("chord", key)
                .hinted("core.hint.chord"),
            ),
            Err(_) => {
                let token = Chord::invalid_token(key).unwrap_or_default();
                state.fail(
                    Diagnostic::error("bindings.chord", "core.config.chord", Some(field), line)
                        .with("chord", key)
                        .with("token", token)
                        .hinted("core.hint.chord"),
                )
            }
        }
    }
}

fn rules(state: &mut State, item: &Item, config: &mut Config) {
    let Some(tables) = array_section(state, item, "rules") else {
        return;
    };
    config.rules.clear();
    for (index, table) in tables.iter().enumerate() {
        let prefix = format!("rules[{index}]");
        let mut rule = Rule::default();
        for (key, entry) in table.iter() {
            let field = format!("{prefix}.{key}");
            match key {
                "match" => {
                    let Some(matcher) = section(state, entry, &field) else {
                        continue;
                    };
                    for (inner, found) in matcher.iter() {
                        let inner_field = format!("{field}.{inner}");
                        match inner {
                            "app" => {
                                rule.matcher.app = state.want_identity(found, &inner_field);
                            }
                            "title" => {
                                rule.matcher.title =
                                    state.want_text(found, &inner_field).map(str::to_string);
                            }
                            "kind" => {
                                rule.matcher.kind =
                                    state.want_choice(found, &inner_field, Kind::parse, KINDS);
                            }
                            other => unknown_key(state, matcher, other, &inner_field),
                        }
                    }
                }
                "floating" => {
                    if let Some(found) = state.want_flag(entry, &field) {
                        rule.floating = Some(found);
                    }
                }
                "workspace" => {
                    if let Some(found) = state.bounded(
                        entry,
                        &field,
                        i64::from(MIN_WORKSPACES),
                        i64::from(MAX_WORKSPACES),
                    ) {
                        rule.workspace = Some(found as u32);
                    }
                }
                "output" => {
                    rule.output = state.want_identity(entry, &field);
                }
                "sticky" => {
                    if let Some(found) = state.want_flag(entry, &field) {
                        rule.sticky = Some(found);
                    }
                }
                "focus" => {
                    if let Some(found) = state.want_flag(entry, &field) {
                        rule.focus = Some(found);
                    }
                }
                other => unknown_key(state, table, other, &field),
            }
        }
        config.rules.push(rule);
    }
}

fn focus(state: &mut State, item: &Item, config: &mut Config) {
    let Some(table) = section(state, item, "focus") else {
        return;
    };
    for (key, entry) in table.iter() {
        let field = format!("focus.{key}");
        match key {
            "follow-pointer" => {
                if let Some(found) = state.want_flag(entry, &field) {
                    config.focus.follow_pointer = found;
                }
            }
            "new-windows" => {
                if let Some(found) = state.want_flag(entry, &field) {
                    config.focus.new_windows = found;
                }
            }
            "urgent" => {
                if let Some(found) = state.want_flag(entry, &field) {
                    config.focus.urgent = found;
                }
            }
            other => unknown_key(state, table, other, &field),
        }
    }
}

fn apps(state: &mut State, item: &Item, config: &mut Config) {
    let Some(table) = section(state, item, "apps") else {
        return;
    };
    for (key, entry) in table.iter() {
        let field = format!("apps.{key}");
        match key {
            "terminal" => config.apps.terminal = state.want_app_id(entry, &field),
            "files" => config.apps.files = state.want_app_id(entry, &field),
            "browser" => config.apps.browser = state.want_app_id(entry, &field),
            other => unknown_key(state, table, other, &field),
        }
    }
}

fn bare_key(key: &str) -> bool {
    !key.is_empty()
        && key
            .chars()
            .all(|found| found.is_ascii_alphanumeric() || found == '_' || found == '-')
}

fn quoted(out: &mut String, value: &str) {
    out.push('"');
    for letter in value.chars() {
        match letter {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            other if (other as u32) < 0x20 => {
                out.push_str(&format!("\\u{:04X}", other as u32));
            }
            other => out.push(other),
        }
    }
    out.push('"');
}

fn push_key(out: &mut String, key: &str) {
    if bare_key(key) {
        out.push_str(key);
    } else {
        quoted(out, key);
    }
}

fn text_line(out: &mut String, key: &str, value: &str) {
    push_key(out, key);
    out.push_str(" = ");
    quoted(out, value);
    out.push('\n');
}

fn number_line(out: &mut String, key: &str, value: impl std::fmt::Display) {
    push_key(out, key);
    out.push_str(&format!(" = {value}\n"));
}

fn flag_line(out: &mut String, key: &str, value: bool) {
    number_line(out, key, value);
}

fn list_line(out: &mut String, key: &str, values: &[String]) {
    let joined = values
        .iter()
        .map(|value| {
            let mut piece = String::new();
            quoted(&mut piece, value);
            piece
        })
        .collect::<Vec<_>>()
        .join(", ");
    push_key(out, key);
    out.push_str(&format!(" = [{joined}]\n"));
}

fn module_names(modules: &[Module]) -> Vec<String> {
    modules
        .iter()
        .map(|found| found.name().to_string())
        .collect()
}

pub fn to_toml(config: &Config) -> String {
    let mut out = String::new();
    number_line(&mut out, "version", config.version);
    out.push_str("\n[desktop]\n");
    text_line(&mut out, "layout", config.desktop.layout.name());
    text_line(&mut out, "profile", config.desktop.profile.name());
    text_line(&mut out, "theme", &config.desktop.theme);
    number_line(&mut out, "gaps", config.desktop.gaps);
    number_line(&mut out, "outer-gaps", config.desktop.outer);
    number_line(&mut out, "radius", config.desktop.radius);
    number_line(&mut out, "master", config.desktop.master);
    out.push_str("\n[workspaces]\n");
    number_line(&mut out, "initial", config.workspaces.initial);
    flag_line(&mut out, "dynamic", config.workspaces.dynamic);
    flag_line(&mut out, "per-output", config.workspaces.per_output);
    if !config.workspaces.names.is_empty() {
        list_line(&mut out, "names", &config.workspaces.names);
    }
    for panel in &config.panels {
        out.push_str("\n[[panels]]\n");
        text_line(&mut out, "id", &panel.id);
        text_line(&mut out, "output", &panel.output);
        text_line(&mut out, "edge", panel.edge.name());
        number_line(&mut out, "height", panel.height);
        flag_line(&mut out, "floating", panel.floating);
        list_line(&mut out, "left", &module_names(&panel.left));
        list_line(&mut out, "center", &module_names(&panel.center));
        list_line(&mut out, "right", &module_names(&panel.right));
    }
    out.push_str("\n[effects]\n");
    text_line(&mut out, "motion", config.effects.motion.name());
    number_line(&mut out, "duration-ms", config.effects.duration_ms);
    flag_line(&mut out, "blur", config.effects.blur);
    flag_line(&mut out, "shadows", config.effects.shadows);
    out.push_str("\n[performance]\n");
    text_line(&mut out, "renderer", config.performance.renderer.name());
    flag_line(&mut out, "idle-redraw", config.performance.idle_redraw);
    text_line(
        &mut out,
        "battery-policy",
        config.performance.battery_policy.name(),
    );
    out.push_str("\n[bindings]\n");
    for (chord, action) in config.bindings.iter() {
        if chord != Chord::RESET {
            text_line(&mut out, &chord.to_string(), &action.id());
        }
    }
    for rule in &config.rules {
        out.push_str("\n[[rules]]\n");
        if let Some(found) = rule.floating {
            flag_line(&mut out, "floating", found);
        }
        if let Some(found) = rule.workspace {
            number_line(&mut out, "workspace", found);
        }
        if let Some(found) = &rule.output {
            text_line(&mut out, "output", found);
        }
        if let Some(found) = rule.sticky {
            flag_line(&mut out, "sticky", found);
        }
        if let Some(found) = rule.focus {
            flag_line(&mut out, "focus", found);
        }
        let matcher = &rule.matcher;
        if matcher.app.is_some() || matcher.title.is_some() || matcher.kind.is_some() {
            out.push_str("[rules.match]\n");
            if let Some(found) = &matcher.app {
                text_line(&mut out, "app", found);
            }
            if let Some(found) = &matcher.title {
                text_line(&mut out, "title", found);
            }
            if let Some(found) = matcher.kind {
                text_line(&mut out, "kind", found.name());
            }
        }
    }
    out.push_str("\n[focus]\n");
    flag_line(&mut out, "follow-pointer", config.focus.follow_pointer);
    flag_line(&mut out, "new-windows", config.focus.new_windows);
    flag_line(&mut out, "urgent", config.focus.urgent);
    out.push_str("\n[apps]\n");
    if let Some(found) = &config.apps.terminal {
        text_line(&mut out, "terminal", found);
    }
    if let Some(found) = &config.apps.files {
        text_line(&mut out, "files", found);
    }
    if let Some(found) = &config.apps.browser {
        text_line(&mut out, "browser", found);
    }
    out
}

pub fn user_path(get: impl Fn(&str) -> Option<String>) -> Option<PathBuf> {
    let base = match get("XDG_CONFIG_HOME") {
        Some(found) if !found.is_empty() && Path::new(&found).is_absolute() => PathBuf::from(found),
        _ => {
            let home = get("HOME").filter(|found| !found.is_empty())?;
            PathBuf::from(home).join(".config")
        }
    };
    Some(base.join("satuk-desktop").join("desktop.toml"))
}
