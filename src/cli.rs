use std::collections::BTreeMap;
use std::io::Write;
use std::path::PathBuf;

use crate::bindings::Action;
use crate::config::Config;
use crate::ipc::{Client, IpcError, socket_path};
use crate::locale::Catalog;
use crate::protocol::{Body, Command, Reply, WindowOp};
use crate::trace;
use crate::window::WindowId;

pub const EXIT_OK: i32 = 0;
pub const EXIT_INVALID: i32 = 1;
pub const EXIT_USAGE: i32 = 2;
pub const EXIT_CONNECTION: i32 = 3;

pub fn run(
    args: &[String],
    env: &dyn Fn(&str) -> Option<String>,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> i32 {
    let catalog = Catalog::from_env(env);
    let Some(command) = args.first() else {
        usage(&catalog, err);
        return EXIT_USAGE;
    };
    let rest = &args[1..];
    match command.as_str() {
        "version" => {
            if !rest.is_empty() {
                return usage(&catalog, err);
            }
            let _ = writeln!(out, "{}", version_text());
            EXIT_OK
        }
        "help" => {
            if !rest.is_empty() {
                return usage(&catalog, err);
            }
            let _ = writeln!(out, "{}", catalog.text("core.cli.usage"));
            EXIT_OK
        }
        "validate" => validate(&catalog, env, rest, out, err, false),
        "config" => config_command(&catalog, env, rest, out, err),
        "replay" => replay(&catalog, rest, err),
        "windows" | "workspaces" | "outputs" | "focus" | "bindings" => {
            query(&catalog, env, rest, out, err, command.as_str())
        }
        "exec" => exec(&catalog, env, rest, err),
        "window" => window(&catalog, env, rest, err),
        "subscribe" => subscribe(&catalog, env, rest, out, err),
        other => {
            let _ = writeln!(
                err,
                "{}",
                say(&catalog, "core.cli.unknown-command", &[("command", other)])
            );
            usage(&catalog, err);
            EXIT_USAGE
        }
    }
}

fn version_text() -> String {
    format!("{} {}", crate::NAME, crate::VERSION)
}

fn usage(catalog: &Catalog, sink: &mut dyn Write) -> i32 {
    let _ = writeln!(sink, "{}", catalog.text("core.cli.usage"));
    EXIT_USAGE
}

fn say(catalog: &Catalog, key: &str, args: &[(&str, &str)]) -> String {
    let filled: BTreeMap<String, String> = args
        .iter()
        .map(|(name, value)| (name.to_string(), value.to_string()))
        .collect();
    catalog.format(key, &filled)
}

struct Options {
    file: Option<String>,
    socket: Option<String>,
    positionals: Vec<String>,
}

fn parse_options(
    catalog: &Catalog,
    args: &[String],
    err: &mut dyn Write,
    with_file: bool,
) -> Result<Options, i32> {
    let mut options = Options {
        file: None,
        socket: None,
        positionals: Vec::new(),
    };
    let mut index = 0;
    while index < args.len() {
        let argument = &args[index];
        if let Some(name) = argument.strip_prefix("--") {
            let (name, inline) = match name.split_once("=") {
                Some((head, tail)) => (head, Some(tail.to_string())),
                None => (name, None),
            };
            let takes_value = name == "socket" || (with_file && name == "file");
            if !takes_value {
                let _ = writeln!(
                    err,
                    "{}",
                    say(
                        catalog,
                        "core.cli.unknown-option",
                        &[("option", &format!("--{name}"))],
                    )
                );
                return Err(EXIT_USAGE);
            }
            let value = match inline {
                Some(value) => value,
                None => {
                    index += 1;
                    match args.get(index) {
                        Some(value) => value.clone(),
                        None => {
                            let _ = writeln!(
                                err,
                                "{}",
                                say(
                                    catalog,
                                    "core.cli.missing-value",
                                    &[("option", &format!("--{name}"))],
                                )
                            );
                            return Err(EXIT_USAGE);
                        }
                    }
                }
            };
            if name == "socket" {
                options.socket = Some(value);
            } else {
                options.file = Some(value);
            }
        } else {
            options.positionals.push(argument.clone());
        }
        index += 1;
    }
    Ok(options)
}

fn connect(
    catalog: &Catalog,
    env: &dyn Fn(&str) -> Option<String>,
    options: &Options,
    err: &mut dyn Write,
) -> Result<Client, i32> {
    let path = match &options.socket {
        Some(path) => PathBuf::from(path),
        None => match env("SATUK_SOCKET").filter(|found| !found.is_empty()) {
            Some(path) => PathBuf::from(path),
            None => match socket_path(env) {
                Some(path) => path,
                None => {
                    let _ = writeln!(err, "{}", catalog.text("core.cli.no-socket"));
                    return Err(EXIT_CONNECTION);
                }
            },
        },
    };
    Client::connect(&path).map_err(|error| {
        let detail = match &error {
            IpcError::Io(_) | IpcError::Closed | IpcError::Overflow => say(
                catalog,
                "core.cli.socket-unavailable",
                &[("path", &path.display().to_string())],
            ),
            IpcError::Busy(found) | IpcError::Blocked(found) | IpcError::NotOwner(found) => say(
                catalog,
                "core.cli.socket-unavailable",
                &[("path", &found.display().to_string())],
            ),
            IpcError::Protocol { .. } => catalog.text("core.cli.malformed-reply"),
        };
        let _ = writeln!(err, "{detail}");
        EXIT_CONNECTION
    })
}

fn exchange(
    catalog: &Catalog,
    client: &mut Client,
    command: Command,
    err: &mut dyn Write,
) -> Result<Body, i32> {
    match client.request(command) {
        Ok(Reply::Ok { body, .. }) => Ok(body),
        Ok(Reply::Error { message, .. }) => {
            let _ = writeln!(
                err,
                "{}",
                say(catalog, "core.cli.request-failed", &[("message", &message)])
            );
            Err(EXIT_INVALID)
        }
        Err(IpcError::Protocol { .. }) => {
            let _ = writeln!(err, "{}", catalog.text("core.cli.malformed-reply"));
            Err(EXIT_CONNECTION)
        }
        Err(_) => {
            let _ = writeln!(err, "{}", catalog.text("core.cli.connection-failed"));
            Err(EXIT_CONNECTION)
        }
    }
}

fn read_source(
    catalog: &Catalog,
    env: &dyn Fn(&str) -> Option<String>,
    file: &Option<String>,
    err: &mut dyn Write,
) -> Option<(String, String)> {
    let path = match file {
        Some(path) => PathBuf::from(path),
        None => match Config::user_path(env) {
            Some(path) => path,
            None => {
                let _ = writeln!(err, "{}", catalog.text("core.cli.no-config"));
                return None;
            }
        },
    };
    match std::fs::read_to_string(&path) {
        Ok(text) => Some((text, path.display().to_string())),
        Err(_) => {
            let _ = writeln!(
                err,
                "{}",
                say(
                    catalog,
                    "core.cli.file-unreadable",
                    &[("path", &path.display().to_string())]
                )
            );
            None
        }
    }
}

fn print_diagnostics(
    catalog: &Catalog,
    diagnostics: &[crate::diagnostic::Diagnostic],
    source: &str,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> i32 {
    if diagnostics.is_empty() {
        let _ = writeln!(out, "{}", catalog.text("core.cli.valid"));
        return EXIT_OK;
    }
    let _ = writeln!(err, "{}", catalog.text("core.cli.invalid"));
    for diagnostic in diagnostics {
        let _ = writeln!(err, "{}", diagnostic.render(catalog, source));
    }
    EXIT_INVALID
}

fn validate(
    catalog: &Catalog,
    env: &dyn Fn(&str) -> Option<String>,
    args: &[String],
    out: &mut dyn Write,
    err: &mut dyn Write,
    through_session: bool,
) -> i32 {
    let Ok(options) = parse_options(catalog, args, err, true) else {
        return EXIT_USAGE;
    };
    if !options.positionals.is_empty() {
        let _ = writeln!(
            err,
            "{}",
            say(
                catalog,
                "core.cli.unexpected",
                &[("argument", &options.positionals[0])]
            )
        );
        return EXIT_USAGE;
    }
    let Some((text, name)) = read_source(catalog, env, &options.file, err) else {
        return EXIT_USAGE;
    };
    if through_session {
        let Ok(mut client) = connect(catalog, env, &options, err) else {
            return EXIT_CONNECTION;
        };
        match exchange(catalog, &mut client, Command::ConfigValidate { text }, err) {
            Ok(Body::Diagnostics(list)) => print_diagnostics(catalog, &list, &name, out, err),
            Ok(_) => EXIT_OK,
            Err(code) => code,
        }
    } else {
        match Config::parse(&text) {
            Ok(_) => {
                let _ = writeln!(out, "{}", catalog.text("core.cli.valid"));
                EXIT_OK
            }
            Err(diagnostics) => {
                let _ = writeln!(err, "{}", catalog.text("core.cli.invalid"));
                for diagnostic in &diagnostics {
                    let _ = writeln!(err, "{}", diagnostic.render(catalog, &name));
                }
                EXIT_INVALID
            }
        }
    }
}

fn config_command(
    catalog: &Catalog,
    env: &dyn Fn(&str) -> Option<String>,
    args: &[String],
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> i32 {
    let Some(sub) = args.first() else {
        usage(catalog, err);
        return EXIT_USAGE;
    };
    let rest = &args[1..];
    match sub.as_str() {
        "print" => {
            let Ok(options) = parse_options(catalog, rest, err, false) else {
                return EXIT_USAGE;
            };
            if !options.positionals.is_empty() {
                return usage(catalog, err);
            }
            let _ = writeln!(out, "{}", Config::default().to_toml());
            EXIT_OK
        }
        "get" => {
            let Ok(options) = parse_options(catalog, rest, err, false) else {
                return EXIT_USAGE;
            };
            if !options.positionals.is_empty() {
                return usage(catalog, err);
            }
            let Ok(mut client) = connect(catalog, env, &options, err) else {
                return EXIT_CONNECTION;
            };
            match exchange(catalog, &mut client, Command::Config, err) {
                Ok(Body::Config { text }) => {
                    let _ = writeln!(out, "{text}");
                    EXIT_OK
                }
                Ok(_) => {
                    let _ = writeln!(err, "{}", catalog.text("core.cli.malformed-reply"));
                    EXIT_CONNECTION
                }
                Err(code) => code,
            }
        }
        "check" => validate(catalog, env, rest, out, err, true),
        "reload" => reload(catalog, env, rest, err),
        "reset" => simple(catalog, env, rest, err, Command::ConfigReset),
        "rollback" => simple(catalog, env, rest, err, Command::ConfigRollback),
        _ => usage(catalog, err),
    }
}

fn reload(
    catalog: &Catalog,
    env: &dyn Fn(&str) -> Option<String>,
    args: &[String],
    err: &mut dyn Write,
) -> i32 {
    let Ok(options) = parse_options(catalog, args, err, true) else {
        return EXIT_USAGE;
    };
    if !options.positionals.is_empty() {
        return usage(catalog, err);
    }
    let text = match &options.file {
        Some(path) => match std::fs::read_to_string(path) {
            Ok(text) => Some(text),
            Err(_) => {
                let _ = writeln!(
                    err,
                    "{}",
                    say(
                        catalog,
                        "core.cli.file-unreadable",
                        &[("path", path.as_str())]
                    )
                );
                return EXIT_USAGE;
            }
        },
        None => None,
    };
    let Ok(mut client) = connect(catalog, env, &options, err) else {
        return EXIT_CONNECTION;
    };
    match exchange(catalog, &mut client, Command::ConfigReload { text }, err) {
        Ok(Body::Accepted) => EXIT_OK,
        Ok(Body::Diagnostics(list)) => {
            let name = options.file.clone().unwrap_or_else(|| "config".to_string());
            let _ = writeln!(err, "{}", catalog.text("core.cli.invalid"));
            for diagnostic in &list {
                let _ = writeln!(err, "{}", diagnostic.render(catalog, &name));
            }
            EXIT_INVALID
        }
        Ok(_) => {
            let _ = writeln!(err, "{}", catalog.text("core.cli.malformed-reply"));
            EXIT_CONNECTION
        }
        Err(code) => code,
    }
}

fn simple(
    catalog: &Catalog,
    env: &dyn Fn(&str) -> Option<String>,
    args: &[String],
    err: &mut dyn Write,
    command: Command,
) -> i32 {
    let Ok(options) = parse_options(catalog, args, err, false) else {
        return EXIT_USAGE;
    };
    if !options.positionals.is_empty() {
        return usage(catalog, err);
    }
    let Ok(mut client) = connect(catalog, env, &options, err) else {
        return EXIT_CONNECTION;
    };
    match exchange(catalog, &mut client, command, err) {
        Ok(Body::Accepted) => EXIT_OK,
        Ok(_) => {
            let _ = writeln!(err, "{}", catalog.text("core.cli.malformed-reply"));
            EXIT_CONNECTION
        }
        Err(code) => code,
    }
}

fn replay(catalog: &Catalog, args: &[String], err: &mut dyn Write) -> i32 {
    let Ok(options) = parse_options(catalog, args, err, false) else {
        return EXIT_USAGE;
    };
    if options.positionals.len() != 1 {
        return usage(catalog, err);
    }
    let path = PathBuf::from(&options.positionals[0]);
    let text = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(_) => {
            let _ = writeln!(
                err,
                "{}",
                say(
                    catalog,
                    "core.cli.file-unreadable",
                    &[("path", &path.display().to_string())]
                )
            );
            return EXIT_USAGE;
        }
    };
    let parsed = match trace::load(&text) {
        Ok(parsed) => parsed,
        Err(error) => {
            let _ = writeln!(
                err,
                "{}",
                say(
                    catalog,
                    "core.cli.trace-invalid",
                    &[("error", &error.to_string())]
                )
            );
            return EXIT_USAGE;
        }
    };
    let report = trace::replay(&parsed);
    if report.failures.is_empty() {
        EXIT_OK
    } else {
        let count = report.failures.len().to_string();
        let _ = writeln!(
            err,
            "{}",
            say(catalog, "core.cli.replay-failures", &[("count", &count)])
        );
        for failure in &report.failures {
            let _ = writeln!(err, "{}: {}", failure.step, failure.detail);
        }
        EXIT_INVALID
    }
}

fn query(
    catalog: &Catalog,
    env: &dyn Fn(&str) -> Option<String>,
    args: &[String],
    out: &mut dyn Write,
    err: &mut dyn Write,
    name: &str,
) -> i32 {
    let Ok(options) = parse_options(catalog, args, err, false) else {
        return EXIT_USAGE;
    };
    if !options.positionals.is_empty() {
        return usage(catalog, err);
    }
    let Ok(mut client) = connect(catalog, env, &options, err) else {
        return EXIT_CONNECTION;
    };
    let command = match name {
        "windows" => Command::Windows,
        "workspaces" => Command::Workspaces,
        "outputs" => Command::Outputs,
        "focus" => Command::Focus,
        _ => Command::Bindings,
    };
    match exchange(catalog, &mut client, command, err) {
        Ok(Body::Windows(list)) => print_json(out, &list),
        Ok(Body::Workspaces(list)) => print_json(out, &list),
        Ok(Body::Outputs(list)) => print_json(out, &list),
        Ok(Body::Focus(focus)) => print_json(out, &focus),
        Ok(Body::Bindings(list)) => print_json(out, &list),
        Ok(_) => {
            let _ = writeln!(err, "{}", catalog.text("core.cli.malformed-reply"));
            return EXIT_CONNECTION;
        }
        Err(code) => return code,
    }
    EXIT_OK
}

fn print_json<T: serde::Serialize>(out: &mut dyn Write, value: &T) {
    if let Ok(line) = serde_json::to_string(value) {
        let _ = writeln!(out, "{line}");
    }
}

fn exec(
    catalog: &Catalog,
    env: &dyn Fn(&str) -> Option<String>,
    args: &[String],
    err: &mut dyn Write,
) -> i32 {
    let Ok(options) = parse_options(catalog, args, err, false) else {
        return EXIT_USAGE;
    };
    if options.positionals.len() != 1 {
        return usage(catalog, err);
    }
    let Some(action) = Action::parse(&options.positionals[0]) else {
        let diagnostic = crate::diagnostic::Diagnostic::error(
            "bindings.action",
            "core.config.action",
            None,
            None,
        )
        .with("action", &options.positionals[0])
        .hinted("core.hint.actions");
        let _ = writeln!(err, "{}", diagnostic.message(catalog));
        let _ = writeln!(err, "{}", catalog.text("core.hint.actions"));
        return EXIT_USAGE;
    };
    let Ok(mut client) = connect(catalog, env, &options, err) else {
        return EXIT_CONNECTION;
    };
    match exchange(catalog, &mut client, Command::Execute { action }, err) {
        Ok(Body::Accepted) => EXIT_OK,
        Ok(_) => {
            let _ = writeln!(err, "{}", catalog.text("core.cli.malformed-reply"));
            EXIT_CONNECTION
        }
        Err(code) => code,
    }
}

fn window(
    catalog: &Catalog,
    env: &dyn Fn(&str) -> Option<String>,
    args: &[String],
    err: &mut dyn Write,
) -> i32 {
    let Ok(options) = parse_options(catalog, args, err, false) else {
        return EXIT_USAGE;
    };
    if options.positionals.len() < 2 {
        return usage(catalog, err);
    }
    let Ok(id) = options.positionals[0].parse::<u64>() else {
        let _ = writeln!(
            err,
            "{}",
            say(
                catalog,
                "core.cli.bad-number",
                &[("value", &options.positionals[0])]
            )
        );
        return EXIT_USAGE;
    };
    let name = options.positionals[1].clone();
    let extra = options.positionals.get(2).cloned();
    if options.positionals.len() > 3 {
        let _ = writeln!(
            err,
            "{}",
            say(
                catalog,
                "core.cli.unexpected",
                &[("argument", &options.positionals[3])]
            )
        );
        return EXIT_USAGE;
    }
    let switch = |word: &str| -> Option<bool> {
        match word {
            "on" => Some(true),
            "off" => Some(false),
            _ => None,
        }
    };
    let op = match name.as_str() {
        "close" => WindowOp::Close,
        "focus" => WindowOp::Focus,
        "toggle-floating" => WindowOp::ToggleFloating,
        "fullscreen" => match extra.as_deref() {
            None => WindowOp::Fullscreen(true),
            Some(word) => match switch(word) {
                Some(value) => WindowOp::Fullscreen(value),
                None => return usage(catalog, err),
            },
        },
        "maximize" => match extra.as_deref() {
            None => WindowOp::Maximize(true),
            Some(word) => match switch(word) {
                Some(value) => WindowOp::Maximize(value),
                None => return usage(catalog, err),
            },
        },
        "minimize" => WindowOp::Minimize,
        "restore" => WindowOp::Restore,
        "move" => match extra.as_deref().and_then(|word| word.parse::<u32>().ok()) {
            Some(number) if number >= 1 => WindowOp::MoveToWorkspace(number),
            Some(_) | None => {
                let word = extra.unwrap_or_default();
                let _ = writeln!(
                    err,
                    "{}",
                    say(catalog, "core.cli.bad-number", &[("value", &word)])
                );
                return EXIT_USAGE;
            }
        },
        _ => return usage(catalog, err),
    };
    let Ok(mut client) = connect(catalog, env, &options, err) else {
        return EXIT_CONNECTION;
    };
    match exchange(
        catalog,
        &mut client,
        Command::Window {
            window: WindowId(id),
            op,
        },
        err,
    ) {
        Ok(Body::Accepted) => EXIT_OK,
        Ok(_) => {
            let _ = writeln!(err, "{}", catalog.text("core.cli.malformed-reply"));
            EXIT_CONNECTION
        }
        Err(code) => code,
    }
}

fn subscribe(
    catalog: &Catalog,
    env: &dyn Fn(&str) -> Option<String>,
    args: &[String],
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> i32 {
    let Ok(options) = parse_options(catalog, args, err, false) else {
        return EXIT_USAGE;
    };
    if !options.positionals.is_empty() {
        return usage(catalog, err);
    }
    let Ok(mut client) = connect(catalog, env, &options, err) else {
        return EXIT_CONNECTION;
    };
    if let Err(error) = client.subscribe() {
        return report_transport(catalog, &error, err);
    }
    loop {
        match client.next_notice() {
            Ok(Some(notice)) => print_json(out, &notice),
            Ok(None) => return EXIT_OK,
            Err(error) => return report_transport(catalog, &error, err),
        }
    }
}

fn report_transport(catalog: &Catalog, error: &IpcError, err: &mut dyn Write) -> i32 {
    let _ = writeln!(err, "{}", catalog.text("core.cli.connection-failed"));
    let _ = writeln!(err, "{error}");
    EXIT_CONNECTION
}
