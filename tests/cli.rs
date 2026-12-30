mod support;

use std::collections::BTreeMap;
use std::io::Read;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

use satuk::cli::run;
use satuk::config::Config;
use satuk::desktop::Desktop;
use satuk::effect::Effect;
use satuk::event::Event;
use satuk::ipc::Server;
use satuk::window::Kind;

use support::{output, spec};

static ROOMS: AtomicU32 = AtomicU32::new(0);

fn envmap(pairs: &[(&str, &str)]) -> impl Fn(&str) -> Option<String> {
    let table: BTreeMap<String, String> = pairs
        .iter()
        .map(|(key, value)| (key.to_string(), value.to_string()))
        .collect();
    move |name: &str| table.get(name).cloned()
}

fn call(args: &[&str], env: &dyn Fn(&str) -> Option<String>) -> (i32, String, String) {
    let owned: Vec<String> = args.iter().map(|found| found.to_string()).collect();
    let mut out = Vec::new();
    let mut err = Vec::new();
    let code = run(&owned, env, &mut out, &mut err);
    (
        code,
        String::from_utf8(out).expect("stdout utf8"),
        String::from_utf8(err).expect("stderr utf8"),
    )
}

struct Room {
    root: PathBuf,
}

impl Room {
    fn fresh() -> Room {
        let root = std::env::temp_dir().join(format!(
            "satuk-cli-{}-{}",
            std::process::id(),
            ROOMS.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir_all(&root).expect("temporary room");
        Room { root }
    }

    fn write_config(&self, text: &str) -> PathBuf {
        let file = self
            .root
            .join("config")
            .join("satuk-desktop")
            .join("desktop.toml");
        std::fs::create_dir_all(file.parent().expect("directory")).expect("config directory");
        std::fs::write(&file, text).expect("config file");
        file
    }

    fn env(&self) -> impl Fn(&str) -> Option<String> {
        let root = self.root.clone();
        move |name: &str| match name {
            "XDG_CONFIG_HOME" => Some(root.join("config").display().to_string()),
            _ => None,
        }
    }
}

impl Drop for Room {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.root).ok();
    }
}

fn desktop() -> Desktop {
    let mut screen = output(0, "DP-1", satuk::geometry::Rect::new(0, 0, 1366, 768), 1.0);
    screen.primary = true;
    let (mut desktop, _) = Desktop::new(Config::default(), vec![screen]);
    desktop.apply(Event::WindowAdded(spec(
        1,
        "satuk-terminal",
        Kind::Normal,
        None,
    )));
    desktop
}

#[test]
fn version_prints_the_program_name() {
    let none = envmap(&[]);
    let (code, out, err) = call(&["version"], &none);
    assert_eq!(code, 0);
    assert_eq!(out, format!("{} {}\n", satuk::NAME, satuk::VERSION));
    assert!(err.is_empty());
}

#[test]
fn unknown_commands_print_a_localized_usage() {
    let none = envmap(&[]);
    let (code, out, err) = call(&["frobnicate"], &none);
    assert_eq!(code, 2);
    assert!(out.is_empty());
    assert!(err.contains("Usage:"), "{err}");
    assert!(err.contains("satuk-core"), "{err}");
}

#[test]
fn missing_arguments_print_a_localized_usage() {
    let none = envmap(&[]);
    let (code, _, err) = call(&["validate", "--file"], &none);
    assert_eq!(code, 2);
    assert!(err.contains("--file"), "{err}");
    let (code, _, err) = call(&["windows", "--nope"], &none);
    assert_eq!(code, 2);
    assert!(err.contains("--nope"), "{err}");
    let (code, _, err) = call(&["window", "abc", "close"], &none);
    assert_eq!(code, 2);
    assert!(err.contains("abc"), "{err}");
    let (code, _, err) = call(&["exec", "window.explode"], &none);
    assert_eq!(code, 2);
    assert!(err.contains("Supported actions:"), "{err}");
    let (code, _, _) = call(&[], &none);
    assert_eq!(code, 2);
}

#[test]
fn help_prints_the_usage_without_the_error_stream() {
    let none = envmap(&[]);
    let (code, out, err) = call(&["help"], &none);
    assert_eq!(code, 0);
    assert!(out.contains("Commands:"), "{out}");
    assert!(err.is_empty());
}

#[test]
fn config_print_emits_a_valid_document() {
    let none = envmap(&[]);
    let (code, out, err) = call(&["config", "print"], &none);
    assert_eq!(code, 0);
    assert!(err.is_empty());
    let parsed = Config::parse(&out).expect("printed defaults validate");
    assert_eq!(parsed, Config::default());
}

#[test]
fn validate_reads_the_default_file_from_the_environment() {
    let room = Room::fresh();
    room.write_config("[desktop]\ngaps = 8\n");
    let env = room.env();
    let (code, out, err) = call(&["validate"], &env);
    assert_eq!(code, 0, "{err}");
    assert!(out.contains("valid"), "{out}");

    room.write_config("[desktop]\ngaps = 999\n");
    let (code, _, err) = call(&["validate"], &env);
    assert_eq!(code, 1);
    assert!(err.contains("desktop.gaps"), "{err}");
    assert!(err.contains(":2:"), "{err}");
}

#[test]
fn validate_reports_unreadable_files_with_the_usage_exit_code() {
    let room = Room::fresh();
    let env = room.env();
    let (code, _, err) = call(&["validate", "--file", "/no/such/file.toml"], &env);
    assert_eq!(code, 2);
    assert!(err.contains("/no/such/file.toml"), "{err}");

    let none = envmap(&[]);
    let (code, _, err) = call(&["validate"], &none);
    assert_eq!(code, 2);
    assert!(err.contains("XDG_CONFIG_HOME"), "{err}");
}

#[test]
fn replay_prints_failures_and_exit_codes() {
    let room = Room::fresh();
    let none = envmap(&[]);

    let broken = room.root.join("broken.json");
    std::fs::write(&broken, "{not json").expect("trace file");
    let (code, _, err) = call(&["replay", broken.to_str().expect("path")], &none);
    assert_eq!(code, 2);
    assert!(err.contains("trace"), "{err}");

    let failing = room.root.join("failing.json");
    std::fs::write(
        &failing,
        r#"{"version":1,"outputs":[],"steps":[{"name":"none","event":{"WindowAdded":{"id":1}},"expect":{"focus":9}}]}"#,
    )
    .expect("trace file");
    let (code, _, err) = call(&["replay", failing.to_str().expect("path")], &none);
    assert_eq!(code, 1);
    assert!(err.contains("1 checks failed"), "{err}");
    assert!(err.contains("none:"), "{err}");

    let fixture = room.root.join("fixture.json");
    std::fs::write(&fixture, include_str!("fixtures/replay.json")).expect("trace file");
    let (code, _, err) = call(&["replay", fixture.to_str().expect("path")], &none);
    assert_eq!(code, 0, "{err}");
}

fn drive(server: &mut Server, child: &mut std::process::Child, state: &mut Desktop) {
    let mut events = Vec::new();
    for _ in 0..3000 {
        server.poll(state, &mut events);
        if child.try_wait().expect("child status").is_some() {
            return;
        }
        std::thread::sleep(Duration::from_millis(2));
    }
    panic!("the client did not finish");
}

fn binary() -> &'static str {
    env!("CARGO_BIN_EXE_satuk-core")
}

#[test]
fn the_binary_prints_the_version() {
    let done = Command::new(binary()).arg("version").output().expect("run");
    assert!(done.status.success());
    assert_eq!(
        String::from_utf8_lossy(&done.stdout),
        format!("{} {}\n", satuk::NAME, satuk::VERSION)
    );
}

#[test]
fn the_binary_prints_the_default_configuration() {
    let done = Command::new(binary())
        .args(["config", "print"])
        .output()
        .expect("run");
    assert!(done.status.success());
    let parsed = Config::parse(&String::from_utf8_lossy(&done.stdout)).expect("valid toml");
    assert_eq!(parsed, Config::default());
}

#[test]
fn the_binary_rejects_unknown_commands() {
    let done = Command::new(binary())
        .arg("frobnicate")
        .output()
        .expect("run");
    assert_eq!(done.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&done.stderr).contains("Usage:"));
}

#[test]
fn the_binary_queries_a_running_session() {
    let room = Room::fresh();
    let socket = room.root.join("session").join("satuk.sock");
    let root = room.root.clone();
    let mut server = Server::bind_with(&socket, move |name| match name {
        "XDG_RUNTIME_DIR" => Some(root.display().to_string()),
        _ => None,
    })
    .expect("server");
    let mut state = desktop();

    let mut child = Command::new(binary())
        .arg("windows")
        .env("SATUK_SOCKET", &socket)
        .env_remove("XDG_RUNTIME_DIR")
        .stdout(Stdio::piped())
        .spawn()
        .expect("spawn");
    drive(&mut server, &mut child, &mut state);
    let mut stdout = String::new();
    child
        .stdout
        .take()
        .expect("stdout")
        .read_to_string(&mut stdout)
        .expect("read");
    let status = child.wait().expect("wait");
    assert_eq!(status.code(), Some(0));
    assert!(stdout.contains("satuk-terminal"), "{stdout}");

    drop(server);
}

#[test]
fn the_binary_reports_a_missing_session() {
    let missing = std::env::temp_dir().join("satuk-cli-missing.sock");
    let _ = std::fs::remove_file(&missing);
    let done = Command::new(binary())
        .arg("windows")
        .env("SATUK_SOCKET", &missing)
        .output()
        .expect("run");
    assert_eq!(done.status.code(), Some(3));
}

#[test]
fn the_binary_subscribes_until_the_session_closes() {
    let room = Room::fresh();
    let socket = room.root.join("session").join("satuk.sock");
    let root = room.root.clone();
    let mut server = Server::bind_with(&socket, move |name| match name {
        "XDG_RUNTIME_DIR" => Some(root.display().to_string()),
        _ => None,
    })
    .expect("server");
    let mut state = desktop();

    let mut child = Command::new(binary())
        .arg("subscribe")
        .env("SATUK_SOCKET", &socket)
        .env_remove("XDG_RUNTIME_DIR")
        .stdout(Stdio::piped())
        .spawn()
        .expect("spawn");
    let mut events = Vec::new();
    let mut settled = false;
    for _ in 0..3000 {
        server.poll(&mut state, &mut events);
        if server.subscriber_count() > 0 {
            settled = true;
            break;
        }
        std::thread::sleep(Duration::from_millis(2));
    }
    assert!(settled, "the client never subscribed");

    server.broadcast(&[Effect::Reload]);
    drop(server);
    let done = child.wait_with_output().expect("wait");
    assert_eq!(done.status.code(), Some(0));
    let stdout = String::from_utf8_lossy(&done.stdout);
    assert!(stdout.contains("Effects"), "{stdout}");
}
