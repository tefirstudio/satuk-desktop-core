mod support;

use std::io::{Read, Write};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};

use satuk::bindings::Action;
use satuk::config::Config;
use satuk::desktop::Desktop;
use satuk::effect::Effect;
use satuk::event::Event;
use satuk::geometry::Rect;
use satuk::ipc::{Client, IpcError, Server, socket_path};
use satuk::protocol::{Body, Command, Frame, MAX_MESSAGE, Notice, Reply, WindowOp};
use satuk::window::{Kind, WindowId};
use satuk::workspace::WorkspaceId;
use satuk::{NAME, PROTOCOL_VERSION, SCHEMA_VERSION, VERSION};

use support::{output, spec};

static ROOMS: AtomicU32 = AtomicU32::new(0);

type Env = Box<dyn Fn(&str) -> Option<String>>;

struct Room {
    root: PathBuf,
}

impl Room {
    fn fresh() -> Room {
        let root = std::env::temp_dir().join(format!(
            "satuk-ipc-{}-{}",
            std::process::id(),
            ROOMS.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir_all(&root).expect("temporary room");
        Room { root }
    }

    fn env(&self) -> Env {
        let root = self.root.clone();
        Box::new(move |name: &str| match name {
            "XDG_RUNTIME_DIR" => Some(root.display().to_string()),
            "XDG_CONFIG_HOME" => Some(root.join("config").display().to_string()),
            _ => None,
        })
    }

    fn socket(&self) -> PathBuf {
        self.root.join("session").join("satuk.sock")
    }

    fn user_file(&self) -> PathBuf {
        self.root
            .join("config")
            .join("satuk-desktop")
            .join("desktop.toml")
    }
}

impl Drop for Room {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.root).ok();
    }
}

fn desktop() -> Desktop {
    let mut screen = output(0, "DP-1", Rect::new(0, 0, 1366, 768), 1.0);
    screen.primary = true;
    let (desktop, _) = Desktop::new(Config::default(), vec![screen]);
    desktop
}

fn server(room: &Room) -> Server {
    Server::bind_with(&room.socket(), room.env()).expect("server binds")
}

fn open(desktop: &mut Desktop, id: u64, app: &str) {
    desktop.apply(Event::WindowAdded(spec(id, app, Kind::Normal, None)));
}

#[test]
fn the_socket_path_follows_the_environment() {
    let values = |pairs: &[(&str, &str)]| {
        let table: std::collections::BTreeMap<String, String> = pairs
            .iter()
            .map(|(key, value)| (key.to_string(), value.to_string()))
            .collect();
        move |name: &str| table.get(name).cloned()
    };
    let runtime = values(&[
        ("XDG_RUNTIME_DIR", "/run/user/1000"),
        ("WAYLAND_DISPLAY", "wayland-0"),
    ]);
    let path = socket_path(&runtime).expect("a path");
    assert_eq!(
        path,
        PathBuf::from("/run/user/1000/satuk-desktop/wayland-wayland-0.sock")
    );
    let named = values(&[
        ("XDG_RUNTIME_DIR", "/run/user/1000"),
        ("SATUK_NAMESPACE", "Lap Top"),
    ]);
    assert_eq!(
        socket_path(&named),
        Some(PathBuf::from("/run/user/1000/satuk-desktop/-ap--op.sock"))
    );
    let x11 = values(&[("XDG_RUNTIME_DIR", "/run/user/1000"), ("DISPLAY", ":10")]);
    let path = socket_path(&x11).expect("x11 path");
    assert!(path.ends_with("x11--10.sock"), "{path:?}");
    let none = values(&[]);
    assert_eq!(socket_path(&none), None);
    let namespace_only = values(&[("SATUK_NAMESPACE", "wayland")]);
    assert_eq!(socket_path(&namespace_only), None);
}

#[test]
fn binding_creates_private_paths_and_rejects_conflicts() {
    let room = Room::fresh();
    let socket = room.socket();
    let server = server(&room);
    assert_eq!(server.socket(), socket.as_path());

    let directory_mode = std::fs::metadata(socket.parent().expect("directory"))
        .expect("directory metadata")
        .permissions()
        .mode();
    assert_eq!(directory_mode & 0o777, 0o700);
    let socket_mode = std::fs::metadata(&socket)
        .expect("socket metadata")
        .permissions()
        .mode();
    assert_eq!(socket_mode & 0o777, 0o600);

    match Server::bind_with(&socket, room.env()) {
        Err(IpcError::Busy(path)) => assert_eq!(path, socket),
        Err(other) => panic!("expected Busy, got {other:?}"),
        Ok(_) => panic!("a second bind unexpectedly succeeded"),
    }
    drop(server);
    assert!(!socket.exists(), "the socket is removed with the server");

    std::fs::write(&socket, b"not a socket").expect("regular file");
    assert!(matches!(
        Server::bind_with(&socket, room.env()),
        Err(IpcError::Blocked(_))
    ));
    std::fs::remove_file(&socket).expect("cleanup");
}

#[test]
fn a_stale_socket_is_reclaimed() {
    let room = Room::fresh();
    let socket = room.socket();
    std::fs::create_dir_all(socket.parent().expect("directory")).expect("directory");
    let listener = std::os::unix::net::UnixListener::bind(&socket).expect("stale listener");
    drop(listener);
    let mut server = server(&room);
    let mut client = Client::connect(&socket).expect("client connects");
    client.send(Command::Version).expect("send");
    let mut events = Vec::new();
    let mut state = desktop();
    let effects = server.poll(&mut state, &mut events);
    assert!(effects.is_empty());
    match client.receive().expect("reply") {
        Reply::Ok { body, .. } => assert!(matches!(body, Body::Version { .. })),
        other => panic!("expected version reply, got {other:?}"),
    }
}

#[test]
fn version_round_trips_over_the_socket() {
    let room = Room::fresh();
    let mut server = server(&room);
    let mut client = Client::connect(&room.socket()).expect("client");
    let id = client.send(Command::Version).expect("send");
    let mut events = Vec::new();
    let mut state = desktop();
    let effects = server.poll(&mut state, &mut events);
    assert!(effects.is_empty() && events.is_empty());
    match client.receive().expect("reply") {
        Reply::Ok { id: found, body } => {
            assert_eq!(found, id);
            assert_eq!(
                body,
                Body::Version {
                    core: VERSION.to_string(),
                    protocol: PROTOCOL_VERSION,
                    schema: SCHEMA_VERSION
                }
            );
        }
        other => panic!("expected version reply, got {other:?}"),
    }
    assert_eq!(NAME, "satuk-desktop-core");
}

#[test]
fn pipelined_requests_are_answered_in_order() {
    let room = Room::fresh();
    let mut server = server(&room);
    let mut client = Client::connect(&room.socket()).expect("client");
    client.send(Command::Version).expect("send");
    client.send(Command::Ping).expect("send");
    let mut events = Vec::new();
    let mut state = desktop();
    server.poll(&mut state, &mut events);
    match client.receive().expect("first") {
        Reply::Ok { body, .. } => assert!(matches!(body, Body::Version { .. })),
        other => panic!("unexpected {other:?}"),
    }
    match client.receive().expect("second") {
        Reply::Ok { body, .. } => assert_eq!(body, Body::Pong),
        other => panic!("unexpected {other:?}"),
    }
}

#[test]
fn queries_build_the_protocol_info_types() {
    let room = Room::fresh();
    let mut server = server(&room);
    let mut client = Client::connect(&room.socket()).expect("client");
    let mut state = desktop();
    open(&mut state, 1, "satuk-terminal");
    open(&mut state, 2, "satuk-files");

    client.send(Command::Windows).expect("send");
    client.send(Command::Workspaces).expect("send");
    client.send(Command::Focus).expect("send");
    client.send(Command::Bindings).expect("send");
    client.send(Command::Outputs).expect("send");
    let mut events = Vec::new();
    server.poll(&mut state, &mut events);
    assert!(events.is_empty(), "queries must not produce events");

    match client.receive().expect("windows") {
        Reply::Ok {
            body: Body::Windows(list),
            ..
        } => {
            assert_eq!(list.len(), 2);
            assert_eq!(list[0].id, 1);
            assert_eq!(list[0].app, "satuk-terminal");
            assert!(!list[0].focused);
            assert!(list[0].visible);
            assert_eq!(list[1].id, 2);
            assert!(list[1].focused);
        }
        other => panic!("unexpected {other:?}"),
    }
    match client.receive().expect("workspaces") {
        Reply::Ok {
            body: Body::Workspaces(list),
            ..
        } => {
            assert_eq!(list.len(), 4);
            assert_eq!(list[0].number, 1);
            assert!(list[0].visible);
            assert_eq!(list[0].windows, 2);
        }
        other => panic!("unexpected {other:?}"),
    }
    match client.receive().expect("focus") {
        Reply::Ok {
            body: Body::Focus(focus),
            ..
        } => assert_eq!(focus, Some(2)),
        other => panic!("unexpected {other:?}"),
    }
    match client.receive().expect("bindings") {
        Reply::Ok {
            body: Body::Bindings(list),
            ..
        } => {
            assert!(
                list.iter()
                    .any(|found| found.chord == "Super+Space" && found.action == "launcher.toggle")
            );
        }
        other => panic!("unexpected {other:?}"),
    }
    match client.receive().expect("outputs") {
        Reply::Ok {
            body: Body::Outputs(list),
            ..
        } => {
            assert_eq!(list.len(), 1);
            assert!(list[0].primary);
            assert!(list[0].active);
            assert_eq!(list[0].workspace, Some(1));
        }
        other => panic!("unexpected {other:?}"),
    }
}

#[test]
fn config_get_returns_the_serialized_document() {
    let room = Room::fresh();
    let mut server = server(&room);
    let mut client = Client::connect(&room.socket()).expect("client");
    let mut state = desktop();
    client.send(Command::Config).expect("send");
    let mut events = Vec::new();
    server.poll(&mut state, &mut events);
    match client.receive().expect("config") {
        Reply::Ok {
            body: Body::Config { text },
            ..
        } => {
            let parsed = Config::parse(&text).expect("serialized config parses");
            assert_eq!(parsed.desktop.gaps, 0);
            assert_eq!(parsed.bindings.len(), state.config().bindings.len());
        }
        other => panic!("unexpected {other:?}"),
    }
}

#[test]
fn subscribe_receives_broadcasts_and_closure_notices() {
    let room = Room::fresh();
    let mut server = server(&room);
    let mut watcher = Client::connect(&room.socket()).expect("watcher");
    let mut plain = Client::connect(&room.socket()).expect("plain");
    let mut state = desktop();

    watcher.send(Command::Subscribe).expect("send");
    server.poll(&mut state, &mut Vec::new());
    assert_eq!(server.subscriber_count(), 1);

    server.broadcast(&[Effect::Reload]);
    let notice = watcher.next_notice().expect("notice");
    assert!(
        matches!(notice, Some(Notice::Effects(_))),
        "the subscriber receives the effects notice"
    );

    plain.send(Command::Version).expect("send");
    server.poll(&mut state, &mut Vec::new());
    assert!(matches!(
        plain.receive().expect("reply"),
        Reply::Ok {
            body: Body::Version { .. },
            ..
        }
    ));

    drop(watcher);
    server.poll(&mut state, &mut Vec::new());
    assert_eq!(server.subscriber_count(), 0);
    assert_eq!(server.notifications(), vec![Notice::Closed]);
}

#[test]
fn broadcast_without_subscribers_is_quiet() {
    let room = Room::fresh();
    let mut server = server(&room);
    let mut client = Client::connect(&room.socket()).expect("client");
    let mut state = desktop();
    client.send(Command::Version).expect("send");
    server.poll(&mut state, &mut Vec::new());
    client.receive().expect("reply");
    server.broadcast(&[Effect::Reload]);
    assert!(server.notifications().is_empty());
}

#[test]
fn oversized_frames_reject_and_close() {
    let room = Room::fresh();
    let mut server = server(&room);
    let mut stream = UnixStream::connect(room.socket()).expect("raw client");
    let mut line = vec![b'x'; MAX_MESSAGE + 10];
    line.push(b'\n');
    stream.write_all(&line).expect("oversized write");
    let mut events = Vec::new();
    let mut state = desktop();
    server.poll(&mut state, &mut events);

    let mut answer = String::new();
    stream.read_to_string(&mut answer).expect("reads to end");
    let frame: Frame = serde_json::from_str(answer.trim()).expect("one reply");
    match frame {
        Frame::Reply(Reply::Error { id, code, .. }) => {
            assert_eq!(id, 0);
            assert_eq!(code, "protocol.too-large");
        }
        other => panic!("expected error reply, got {other:?}"),
    }
}

#[test]
fn malformed_lines_answer_without_closing() {
    let room = Room::fresh();
    let mut server = server(&room);
    let mut stream = UnixStream::connect(room.socket()).expect("raw client");
    let mut state = desktop();

    stream.write_all(b"definitely not json\n").expect("write");
    server.poll(&mut state, &mut Vec::new());
    let mut buffer = vec![0u8; 4096];
    let count = stream.read(&mut buffer).expect("reply");
    let frame: Frame = serde_json::from_slice(&buffer[..count]).expect("reply frame");
    match frame {
        Frame::Reply(Reply::Error { id, code, .. }) => {
            assert_eq!(id, 0);
            assert_eq!(code, "protocol.malformed");
        }
        other => panic!("expected error reply, got {other:?}"),
    }

    stream
        .write_all(b"{\"Request\":{\"id\":9,\"command\":\"Ping\"}}\n")
        .expect("write");
    server.poll(&mut state, &mut Vec::new());
    let count = stream.read(&mut buffer).expect("reply");
    let frame: Frame = serde_json::from_slice(&buffer[..count]).expect("reply frame");
    match frame {
        Frame::Reply(Reply::Ok { id, body }) => {
            assert_eq!(id, 9);
            assert_eq!(body, Body::Pong);
        }
        other => panic!("expected pong, got {other:?}"),
    }

    stream
        .write_all(b"{\"Request\":{\"id\":\"not-a-number\",\"command\":\"Ping\"}}\n")
        .expect("write");
    server.poll(&mut state, &mut Vec::new());
    let count = stream.read(&mut buffer).expect("reply");
    let frame: Frame = serde_json::from_slice(&buffer[..count]).expect("reply frame");
    match frame {
        Frame::Reply(Reply::Error { code, .. }) => assert_eq!(code, "protocol.malformed"),
        other => panic!("expected error reply, got {other:?}"),
    }

    stream
        .write_all(b"{\"Reply\":{\"Ok\":{\"id\":1,\"body\":\"Pong\"}}}\n")
        .expect("write");
    server.poll(&mut state, &mut Vec::new());
    let count = stream.read(&mut buffer).expect("reply");
    let frame: Frame = serde_json::from_slice(&buffer[..count]).expect("reply frame");
    match frame {
        Frame::Reply(Reply::Error { code, .. }) => assert_eq!(code, "protocol.malformed"),
        other => panic!("expected error reply, got {other:?}"),
    }
}

#[test]
fn validation_leaves_the_desktop_untouched() {
    let room = Room::fresh();
    let mut server = server(&room);
    let mut client = Client::connect(&room.socket()).expect("client");
    let mut state = desktop();
    open(&mut state, 1, "app");

    client
        .send(Command::ConfigValidate {
            text: "[desktop]\ngaps = 9999\n".to_string(),
        })
        .expect("send");
    client
        .send(Command::ConfigValidate {
            text: "[desktop]\ngaps = 12\n".to_string(),
        })
        .expect("send");
    let mut events = Vec::new();
    let effects = server.poll(&mut state, &mut events);
    assert!(effects.is_empty() && events.is_empty());

    match client.receive().expect("invalid") {
        Reply::Ok {
            body: Body::Diagnostics(list),
            ..
        } => assert_eq!(list.len(), 1),
        other => panic!("unexpected {other:?}"),
    }
    match client.receive().expect("valid") {
        Reply::Ok {
            body: Body::Diagnostics(list),
            ..
        } => assert!(list.is_empty()),
        other => panic!("unexpected {other:?}"),
    }
    assert_eq!(state.config().desktop.gaps, 0);
    assert_eq!(state.windows().count(), 1);
}

#[test]
fn reload_reads_the_user_file_and_reports_problems() {
    let room = Room::fresh();
    let mut server = server(&room);
    let mut client = Client::connect(&room.socket()).expect("client");
    let mut state = desktop();
    open(&mut state, 1, "app");
    let before = state.snapshot();

    let file = room.user_file();
    std::fs::create_dir_all(file.parent().expect("directory")).expect("config directory");
    std::fs::write(&file, "[desktop]\ngaps = 6\n").expect("config file");

    client
        .send(Command::ConfigReload { text: None })
        .expect("send");
    let mut events = Vec::new();
    let effects = server.poll(&mut state, &mut events);
    assert!(matches!(events.as_slice(), [Event::ConfigCandidate(_)]));
    assert!(effects.iter().any(|found| matches!(
        found,
        Effect::Config(satuk::effect::ConfigOutcome::Accepted)
    )));
    match client.receive().expect("reload") {
        Reply::Ok {
            body: Body::Accepted,
            ..
        } => {}
        other => panic!("unexpected {other:?}"),
    }
    assert_eq!(state.config().desktop.gaps, 6);
    assert_eq!(state.windows().count(), 1);

    std::fs::remove_file(&file).expect("remove config");
    client
        .send(Command::ConfigReload { text: None })
        .expect("send");
    server.poll(&mut state, &mut Vec::new());
    match client.receive().expect("missing file") {
        Reply::Error { code, .. } => assert_eq!(code, "config.unreadable"),
        other => panic!("unexpected {other:?}"),
    }
    assert_eq!(state.config().desktop.gaps, 6);
    assert_eq!(state.snapshot(), before, "a failed reload preserves state");
}

#[test]
fn inline_candidates_change_the_running_desktop() {
    let room = Room::fresh();
    let mut server = server(&room);
    let mut client = Client::connect(&room.socket()).expect("client");
    let mut state = desktop();
    open(&mut state, 1, "app");

    client
        .send(Command::ConfigReload {
            text: Some("[desktop]\ngaps = 10\n".to_string()),
        })
        .expect("send");
    client
        .send(Command::ConfigReload {
            text: Some("[bindings]\n\"Super+Space\" = \"window.explode\"\n".to_string()),
        })
        .expect("send");
    let mut events = Vec::new();
    server.poll(&mut state, &mut events);
    assert_eq!(events.len(), 2);

    match client.receive().expect("accepted") {
        Reply::Ok {
            body: Body::Accepted,
            ..
        } => {}
        other => panic!("unexpected {other:?}"),
    }
    match client.receive().expect("rejected") {
        Reply::Ok {
            body: Body::Diagnostics(list),
            ..
        } => assert_eq!(list.len(), 1),
        other => panic!("unexpected {other:?}"),
    }
    assert_eq!(state.config().desktop.gaps, 10);
}

#[test]
fn reset_and_rollback_run_through_the_socket() {
    let room = Room::fresh();
    let mut server = server(&room);
    let mut client = Client::connect(&room.socket()).expect("client");
    let mut state = desktop();

    client
        .send(Command::ConfigReload {
            text: Some("[desktop]\ngaps = 9\n".to_string()),
        })
        .expect("send");
    client.send(Command::ConfigRollback).expect("send");
    client.send(Command::ConfigReset).expect("send");
    let mut events = Vec::new();
    let effects = server.poll(&mut state, &mut events);
    assert_eq!(events.len(), 3);
    assert!(
        effects
            .iter()
            .any(|found| matches!(found, Effect::Config(satuk::effect::ConfigOutcome::Reset)))
    );

    for _ in 0..3 {
        match client.receive().expect("reply") {
            Reply::Ok { body, .. } => {
                assert!(matches!(body, Body::Accepted | Body::Diagnostics(_)))
            }
            other => panic!("unexpected {other:?}"),
        }
    }
    assert_eq!(state.config().desktop.gaps, 0);
}

#[test]
fn execute_and_window_commands_produce_events_and_effects() {
    let room = Room::fresh();
    let mut server = server(&room);
    let mut client = Client::connect(&room.socket()).expect("client");
    let mut state = desktop();
    open(&mut state, 1, "app");
    open(&mut state, 2, "other");

    client
        .send(Command::Execute {
            action: Action::parse("terminal.open").expect("known action"),
        })
        .expect("send");
    client
        .send(Command::Window {
            window: WindowId(2),
            op: WindowOp::Close,
        })
        .expect("send");
    client
        .send(Command::Window {
            window: WindowId(1),
            op: WindowOp::ToggleFloating,
        })
        .expect("send");
    client
        .send(Command::Window {
            window: WindowId(2),
            op: WindowOp::MoveToWorkspace(2),
        })
        .expect("send");
    let mut events = Vec::new();
    let effects = server.poll(&mut state, &mut events);
    assert_eq!(events.len(), 3, "the refused op produces no event");

    assert!(
        effects
            .iter()
            .any(|found| matches!(found, Effect::Launch(satuk::effect::App::Terminal)))
    );
    assert!(effects.iter().any(|found| matches!(
        found,
        Effect::Close {
            window: WindowId(2)
        }
    )));

    match client.receive().expect("exec") {
        Reply::Ok {
            body: Body::Accepted,
            ..
        } => {}
        other => panic!("unexpected {other:?}"),
    }
    match client.receive().expect("close") {
        Reply::Ok {
            body: Body::Accepted,
            ..
        } => {}
        other => panic!("unexpected {other:?}"),
    }
    match client.receive().expect("toggle-floating unfocused") {
        Reply::Error { code, .. } => assert_eq!(code, "window.not-focused"),
        other => panic!("unexpected {other:?}"),
    }
    match client.receive().expect("move") {
        Reply::Ok {
            body: Body::Accepted,
            ..
        } => {}
        other => panic!("unexpected {other:?}"),
    }
    assert_eq!(
        state.window(WindowId(2)).map(|found| found.workspace),
        Some(WorkspaceId(2))
    );
}

#[test]
fn poll_returns_immediately_when_nothing_is_pending() {
    let room = Room::fresh();
    let mut server = server(&room);
    let mut state = desktop();
    let _client = Client::connect(&room.socket()).expect("client");
    let started = Instant::now();
    let mut events = Vec::new();
    server.poll(&mut state, &mut events);
    assert!(
        started.elapsed() < Duration::from_millis(50),
        "idle poll took {:?}",
        started.elapsed()
    );
}
