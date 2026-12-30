use std::error::Error;
use std::fmt;
use std::io::{ErrorKind, Read, Write};
use std::os::fd::{AsFd, AsRawFd, BorrowedFd, RawFd};
use std::os::unix::fs::{DirBuilderExt, FileTypeExt, MetadataExt, PermissionsExt};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};

use rustix::net::sockopt;
use rustix::process::getuid;

use crate::bindings::Action;
use crate::config::Config;
use crate::desktop::Desktop;
use crate::effect::{ConfigOutcome, Effect};
use crate::event::{Event, Request};
use crate::locale::Catalog;
use crate::protocol::{
    Body, Command, Frame, MAX_MESSAGE, Notice, Reply, Request as WireRequest, WindowOp,
};

pub const DIRECTORY_MODE: u32 = 0o700;
pub const SOCKET_MODE: u32 = 0o600;
const BACKPRESSURE_LIMIT: usize = MAX_MESSAGE * 4;

type Env = Box<dyn Fn(&str) -> Option<String>>;

#[derive(Debug)]
pub enum IpcError {
    Io(std::io::Error),
    NotOwner(PathBuf),
    Busy(PathBuf),
    Blocked(PathBuf),
    Closed,
    Overflow,
    Protocol { code: String, message: String },
}

impl fmt::Display for IpcError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            IpcError::Io(error) => write!(f, "{error}"),
            IpcError::NotOwner(path) => write!(f, "{} is owned by another user", path.display()),
            IpcError::Busy(path) => write!(f, "another session already serves {}", path.display()),
            IpcError::Blocked(path) => write!(f, "{} is not a socket", path.display()),
            IpcError::Closed => write!(f, "the session closed the connection"),
            IpcError::Overflow => write!(f, "the peer exceeded the message size limit"),
            IpcError::Protocol { code, message } => write!(f, "{code}: {message}"),
        }
    }
}

impl Error for IpcError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            IpcError::Io(error) => Some(error),
            _ => None,
        }
    }
}

impl From<std::io::Error> for IpcError {
    fn from(error: std::io::Error) -> Self {
        IpcError::Io(error)
    }
}

pub fn socket_path(get: impl Fn(&str) -> Option<String>) -> Option<PathBuf> {
    let root = get("XDG_RUNTIME_DIR").filter(|value| !value.is_empty())?;
    let namespace = if let Some(value) = get("SATUK_NAMESPACE").filter(|value| !value.is_empty()) {
        sanitize(&value)
    } else if let Some(value) = get("WAYLAND_DISPLAY").filter(|value| !value.is_empty()) {
        format!("wayland-{}", sanitize(&value))
    } else {
        let display = get("DISPLAY").filter(|value| !value.is_empty())?;
        format!("x11-{}", sanitize(&display))
    };
    if namespace.is_empty() {
        return None;
    }
    Some(
        Path::new(&root)
            .join("satuk-desktop")
            .join(format!("{namespace}.sock")),
    )
}

fn sanitize(text: &str) -> String {
    text.chars()
        .map(|found| {
            if found.is_ascii_lowercase() || found.is_ascii_digit() || found == '-' {
                found
            } else {
                '-'
            }
        })
        .collect()
}

fn current_uid() -> u32 {
    getuid().as_raw()
}

fn peer_uid(stream: &UnixStream) -> Option<u32> {
    sockopt::socket_peercred(stream)
        .ok()
        .map(|cred| cred.uid.as_raw())
}

fn listen(path: &Path) -> Result<UnixListener, IpcError> {
    let me = current_uid();
    let parent = path
        .parent()
        .filter(|found| !found.as_os_str().is_empty())
        .ok_or_else(|| IpcError::Blocked(path.to_path_buf()))?;
    match std::fs::metadata(parent) {
        Ok(found) => {
            if !found.is_dir() {
                return Err(IpcError::Blocked(parent.to_path_buf()));
            }
            if found.uid() != me {
                return Err(IpcError::NotOwner(parent.to_path_buf()));
            }
        }
        Err(_) => {
            std::fs::DirBuilder::new()
                .mode(DIRECTORY_MODE)
                .recursive(true)
                .create(parent)?;
        }
    }
    if let Ok(found) = std::fs::symlink_metadata(path) {
        if !found.file_type().is_socket() {
            return Err(IpcError::Blocked(path.to_path_buf()));
        }
        if found.uid() != me {
            return Err(IpcError::NotOwner(path.to_path_buf()));
        }
        match UnixStream::connect(path) {
            Ok(_) => return Err(IpcError::Busy(path.to_path_buf())),
            Err(_) => std::fs::remove_file(path)?,
        }
    }
    let listener = UnixListener::bind(path)?;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(SOCKET_MODE))?;
    Ok(listener)
}

struct Peer {
    stream: UnixStream,
    incoming: Vec<u8>,
    outgoing: Vec<u8>,
    subscribed: bool,
}

pub struct Server {
    listener: UnixListener,
    path: PathBuf,
    catalog: Catalog,
    env: Env,
    peers: Vec<Peer>,
    notices: Vec<Notice>,
}

impl Server {
    pub fn bind(path: &Path) -> Result<Server, IpcError> {
        Server::bind_with(path, |name| std::env::var(name).ok())
    }

    pub fn bind_with(
        path: &Path,
        get: impl Fn(&str) -> Option<String> + 'static,
    ) -> Result<Server, IpcError> {
        let listener = listen(path)?;
        listener.set_nonblocking(true)?;
        Ok(Server {
            catalog: Catalog::from_env(&get),
            env: Box::new(get),
            listener,
            path: path.to_path_buf(),
            peers: Vec::new(),
            notices: Vec::new(),
        })
    }

    pub fn socket(&self) -> &Path {
        &self.path
    }

    pub fn subscriber_count(&self) -> usize {
        self.peers.iter().filter(|peer| peer.subscribed).count()
    }

    pub fn notifications(&mut self) -> Vec<Notice> {
        std::mem::take(&mut self.notices)
    }

    pub fn poll(&mut self, desktop: &mut Desktop, events: &mut Vec<Event>) -> Vec<Effect> {
        self.accept_pending();
        let mut effects = Vec::new();
        let mut closed: Vec<usize> = Vec::new();
        for index in 0..self.peers.len() {
            let alive = {
                let peer = &mut self.peers[index];
                let mut alive = read_peer(
                    peer,
                    &self.catalog,
                    &self.env,
                    desktop,
                    events,
                    &mut effects,
                );
                alive &= flush(peer);
                alive
            };
            if !alive {
                closed.push(index);
            }
        }
        self.remove(&closed);
        effects
    }

    pub fn broadcast(&mut self, effects: &[Effect]) {
        if effects.is_empty() || self.subscriber_count() == 0 {
            return;
        }
        let notice = Frame::Notice(Notice::Effects(effects.to_vec()));
        let Ok(mut line) = serde_json::to_vec(&notice) else {
            return;
        };
        line.push(b'\n');
        let mut closed: Vec<usize> = Vec::new();
        for (index, peer) in self.peers.iter_mut().enumerate() {
            if !peer.subscribed {
                continue;
            }
            peer.outgoing.extend_from_slice(&line);
            if peer.outgoing.len() > BACKPRESSURE_LIMIT {
                if let Ok(mut notice) = serde_json::to_vec(&Frame::Notice(Notice::Closed)) {
                    notice.push(b'\n');
                    peer.outgoing.extend_from_slice(&notice);
                }
                let _ = flush(peer);
                closed.push(index);
            } else if !flush(peer) {
                closed.push(index);
            }
        }
        self.remove(&closed);
    }

    fn accept_pending(&mut self) {
        loop {
            match self.listener.accept() {
                Ok((stream, _)) => {
                    let same_user = peer_uid(&stream) == Some(current_uid());
                    if !same_user {
                        continue;
                    }
                    if stream.set_nonblocking(true).is_err() {
                        continue;
                    }
                    self.peers.push(Peer {
                        stream,
                        incoming: Vec::new(),
                        outgoing: Vec::new(),
                        subscribed: false,
                    });
                }
                Err(ref error) if error.kind() == ErrorKind::WouldBlock => break,
                Err(ref error) if error.kind() == ErrorKind::Interrupted => continue,
                Err(_) => break,
            }
        }
    }

    fn remove(&mut self, indices: &[usize]) {
        for index in indices.iter().rev() {
            let peer = self.peers.remove(*index);
            if peer.subscribed {
                self.notices.push(Notice::Closed);
            }
        }
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        std::fs::remove_file(&self.path).ok();
    }
}

impl AsFd for Server {
    fn as_fd(&self) -> BorrowedFd<'_> {
        self.listener.as_fd()
    }
}

impl AsRawFd for Server {
    fn as_raw_fd(&self) -> RawFd {
        self.listener.as_raw_fd()
    }
}

fn read_peer(
    peer: &mut Peer,
    catalog: &Catalog,
    env: &dyn Fn(&str) -> Option<String>,
    desktop: &mut Desktop,
    events: &mut Vec<Event>,
    effects: &mut Vec<Effect>,
) -> bool {
    let mut buffer = [0u8; 4096];
    loop {
        match peer.stream.read(&mut buffer) {
            Ok(0) => return false,
            Ok(count) => {
                peer.incoming.extend_from_slice(&buffer[..count]);
                if !drain_lines(peer, catalog, env, desktop, events, effects) {
                    return false;
                }
            }
            Err(ref error) if error.kind() == ErrorKind::WouldBlock => return true,
            Err(ref error) if error.kind() == ErrorKind::Interrupted => continue,
            Err(_) => return false,
        }
    }
}

fn drain_lines(
    peer: &mut Peer,
    catalog: &Catalog,
    env: &dyn Fn(&str) -> Option<String>,
    desktop: &mut Desktop,
    events: &mut Vec<Event>,
    effects: &mut Vec<Effect>,
) -> bool {
    while let Some(position) = peer.incoming.iter().position(|found| *found == b'\n') {
        let mut line: Vec<u8> = peer.incoming.drain(..=position).collect();
        line.pop();
        if line.last() == Some(&b'\r') {
            line.pop();
        }
        if line.len() > MAX_MESSAGE {
            reply_error(
                peer,
                0,
                "protocol.too-large",
                catalog.text("core.ipc.too-large"),
            );
            return false;
        }
        handle_line(peer, catalog, env, desktop, events, effects, &line);
    }
    if peer.incoming.len() > MAX_MESSAGE {
        reply_error(
            peer,
            0,
            "protocol.too-large",
            catalog.text("core.ipc.too-large"),
        );
        return false;
    }
    true
}

fn handle_line(
    peer: &mut Peer,
    catalog: &Catalog,
    env: &dyn Fn(&str) -> Option<String>,
    desktop: &mut Desktop,
    events: &mut Vec<Event>,
    effects: &mut Vec<Effect>,
    line: &[u8],
) {
    let frame: Frame = match serde_json::from_slice(line) {
        Ok(frame) => frame,
        Err(_) => {
            reply_error(
                peer,
                0,
                "protocol.malformed",
                catalog.text("core.ipc.malformed"),
            );
            return;
        }
    };
    match frame {
        Frame::Request(request) => {
            let id = request.id;
            match answer(desktop, catalog, env, request.command) {
                Step::Reply(body) => reply_ok(peer, id, body),
                Step::Fail { code, message } => reply_error(peer, id, &code, message),
                Step::Subscribe => {
                    peer.subscribed = true;
                    reply_ok(peer, id, Body::Subscribed);
                }
                Step::Apply { event, decision } => {
                    let produced = desktop.apply(event.clone());
                    events.push(event);
                    effects.extend(produced.iter().cloned());
                    reply_ok(peer, id, decide(&produced, decision));
                }
            }
        }
        Frame::Reply(_) | Frame::Notice(_) => {
            reply_error(
                peer,
                0,
                "protocol.malformed",
                catalog.text("core.ipc.malformed"),
            );
        }
    }
}

enum Decision {
    Accepted,
    FromConfigOutcome,
}

enum Step {
    Reply(Body),
    Fail { code: String, message: String },
    Subscribe,
    Apply { event: Event, decision: Decision },
}

fn decide(produced: &[Effect], decision: Decision) -> Body {
    match decision {
        Decision::Accepted => Body::Accepted,
        Decision::FromConfigOutcome => {
            for effect in produced {
                if let Effect::Config(outcome) = effect {
                    return match outcome {
                        ConfigOutcome::Rejected(diagnostics) => {
                            Body::Diagnostics(diagnostics.clone())
                        }
                        ConfigOutcome::Accepted | ConfigOutcome::Reset => Body::Accepted,
                    };
                }
            }
            Body::Accepted
        }
    }
}

fn answer(
    desktop: &mut Desktop,
    catalog: &Catalog,
    env: &dyn Fn(&str) -> Option<String>,
    command: Command,
) -> Step {
    match command {
        Command::Ping => Step::Reply(Body::Pong),
        Command::Version => Step::Reply(Body::Version {
            core: crate::VERSION.to_string(),
            protocol: crate::PROTOCOL_VERSION,
            schema: crate::SCHEMA_VERSION,
        }),
        Command::Inspect => Step::Reply(Body::Snapshot(desktop.snapshot())),
        Command::Windows => Step::Reply(Body::Windows(desktop.windows_info())),
        Command::Workspaces => Step::Reply(Body::Workspaces(desktop.workspaces_info())),
        Command::Outputs => Step::Reply(Body::Outputs(desktop.outputs_info())),
        Command::Focus => Step::Reply(Body::Focus(desktop.focus_id())),
        Command::Bindings => Step::Reply(Body::Bindings(desktop.bindings_info())),
        Command::Config => Step::Reply(Body::Config {
            text: desktop.config_text(),
        }),
        Command::ConfigValidate { text } => {
            Step::Reply(Body::Diagnostics(match Config::parse(&text) {
                Ok(_) => Vec::new(),
                Err(diagnostics) => diagnostics,
            }))
        }
        Command::ConfigReload { text } => match text {
            Some(text) => Step::Apply {
                event: Event::ConfigCandidate(text),
                decision: Decision::FromConfigOutcome,
            },
            None => match load_user_config(env) {
                Ok(text) => Step::Apply {
                    event: Event::ConfigCandidate(text),
                    decision: Decision::FromConfigOutcome,
                },
                Err(LoadError::Missing) => Step::Fail {
                    code: "config.unreadable".to_string(),
                    message: catalog.text("core.cli.no-config"),
                },
                Err(LoadError::TooLarge) => Step::Fail {
                    code: "config.too-large".to_string(),
                    message: catalog.text("core.ipc.too-large"),
                },
                Err(LoadError::Io(path)) => Step::Fail {
                    code: "config.unreadable".to_string(),
                    message: say(
                        catalog,
                        "core.cli.file-unreadable",
                        &[("path", &path.display().to_string())],
                    ),
                },
            },
        },
        Command::ConfigReset => Step::Apply {
            event: Event::ConfigReset,
            decision: Decision::FromConfigOutcome,
        },
        Command::ConfigRollback => Step::Apply {
            event: Event::ConfigRollback,
            decision: Decision::FromConfigOutcome,
        },
        Command::Execute { action } => Step::Apply {
            event: Event::Action(action),
            decision: Decision::Accepted,
        },
        Command::Window { window, op } => match op {
            WindowOp::Close => Step::Apply {
                event: Event::WindowRequest {
                    window,
                    request: Request::Close,
                },
                decision: Decision::Accepted,
            },
            WindowOp::Focus => Step::Apply {
                event: Event::WindowRequest {
                    window,
                    request: Request::Activate,
                },
                decision: Decision::Accepted,
            },
            WindowOp::Fullscreen(value) => Step::Apply {
                event: Event::WindowRequest {
                    window,
                    request: Request::Fullscreen(value),
                },
                decision: Decision::Accepted,
            },
            WindowOp::Maximize(value) => Step::Apply {
                event: Event::WindowRequest {
                    window,
                    request: Request::Maximize(value),
                },
                decision: Decision::Accepted,
            },
            WindowOp::Minimize => Step::Apply {
                event: Event::WindowRequest {
                    window,
                    request: Request::Minimize,
                },
                decision: Decision::Accepted,
            },
            WindowOp::Restore => Step::Apply {
                event: Event::WindowRequest {
                    window,
                    request: Request::Restore,
                },
                decision: Decision::Accepted,
            },
            WindowOp::ToggleFloating | WindowOp::MoveToWorkspace(_) => {
                if desktop.focus_id() != Some(window.0) {
                    Step::Fail {
                        code: "window.not-focused".to_string(),
                        message: say(
                            catalog,
                            "core.ipc.not-focused",
                            &[("id", &window.0.to_string())],
                        ),
                    }
                } else {
                    match op {
                        WindowOp::MoveToWorkspace(0) => Step::Fail {
                            code: "window.bad-workspace".to_string(),
                            message: catalog.text("core.ipc.bad-workspace"),
                        },
                        WindowOp::MoveToWorkspace(number) => Step::Apply {
                            event: Event::Action(Action::WorkspaceMoveWindow(number)),
                            decision: Decision::Accepted,
                        },
                        _ => Step::Apply {
                            event: Event::Action(Action::WindowToggleFloating),
                            decision: Decision::Accepted,
                        },
                    }
                }
            }
        },
        Command::Subscribe => Step::Subscribe,
    }
}

enum LoadError {
    Missing,
    TooLarge,
    Io(PathBuf),
}

fn load_user_config(env: &dyn Fn(&str) -> Option<String>) -> Result<String, LoadError> {
    let path = Config::user_path(env).ok_or(LoadError::Missing)?;
    let metadata = std::fs::metadata(&path).map_err(|_| LoadError::Io(path.clone()))?;
    if metadata.len() > MAX_MESSAGE as u64 {
        return Err(LoadError::TooLarge);
    }
    std::fs::read_to_string(&path).map_err(|_| LoadError::Io(path))
}

fn say(catalog: &Catalog, key: &str, args: &[(&str, &str)]) -> String {
    let filled: std::collections::BTreeMap<String, String> = args
        .iter()
        .map(|(name, value)| (name.to_string(), value.to_string()))
        .collect();
    catalog.format(key, &filled)
}

fn push_frame(peer: &mut Peer, frame: &Frame) {
    if let Ok(mut bytes) = serde_json::to_vec(frame) {
        bytes.push(b'\n');
        peer.outgoing.extend_from_slice(&bytes);
    }
}

fn reply_ok(peer: &mut Peer, id: u64, body: Body) {
    push_frame(peer, &Frame::Reply(Reply::Ok { id, body }));
}

fn reply_error(peer: &mut Peer, id: u64, code: &str, message: String) {
    push_frame(
        peer,
        &Frame::Reply(Reply::Error {
            id,
            code: code.to_string(),
            message,
        }),
    );
}

fn flush(peer: &mut Peer) -> bool {
    while !peer.outgoing.is_empty() {
        match peer.stream.write(&peer.outgoing) {
            Ok(0) => return true,
            Ok(count) => {
                peer.outgoing.drain(..count);
            }
            Err(ref error) if error.kind() == ErrorKind::WouldBlock => return true,
            Err(ref error) if error.kind() == ErrorKind::Interrupted => continue,
            Err(_) => return false,
        }
    }
    true
}

pub struct Client {
    stream: UnixStream,
    incoming: Vec<u8>,
    next_id: u64,
}

impl Client {
    pub fn connect(path: &Path) -> Result<Client, IpcError> {
        let stream = UnixStream::connect(path)?;
        Ok(Client {
            stream,
            incoming: Vec::new(),
            next_id: 1,
        })
    }

    pub fn send(&mut self, command: Command) -> Result<u64, IpcError> {
        let id = self.next_id;
        self.next_id += 1;
        self.send_frame(&Frame::Request(WireRequest { id, command }))?;
        Ok(id)
    }

    pub fn receive(&mut self) -> Result<Reply, IpcError> {
        loop {
            match self.read_frame()? {
                Some(Frame::Reply(reply)) => return Ok(reply),
                Some(Frame::Notice(_)) | Some(Frame::Request(_)) => continue,
                None => return Err(IpcError::Closed),
            }
        }
    }

    pub fn request(&mut self, command: Command) -> Result<Reply, IpcError> {
        self.send(command)?;
        self.receive()
    }

    pub fn subscribe(&mut self) -> Result<(), IpcError> {
        let id = self.send(Command::Subscribe)?;
        loop {
            match self.read_frame()? {
                Some(Frame::Reply(Reply::Ok { id: found, body })) if found == id => {
                    if matches!(body, Body::Subscribed) {
                        return Ok(());
                    }
                    return Err(IpcError::Closed);
                }
                Some(Frame::Reply(Reply::Error { code, message, .. })) => {
                    return Err(IpcError::Protocol { code, message });
                }
                Some(_) => continue,
                None => return Err(IpcError::Closed),
            }
        }
    }

    pub fn next_notice(&mut self) -> Result<Option<Notice>, IpcError> {
        loop {
            match self.read_frame()? {
                Some(Frame::Notice(notice)) => return Ok(Some(notice)),
                Some(Frame::Reply(Reply::Error { code, message, .. })) => {
                    return Err(IpcError::Protocol { code, message });
                }
                Some(_) => continue,
                None => return Ok(None),
            }
        }
    }

    fn send_frame(&mut self, frame: &Frame) -> Result<(), IpcError> {
        let mut bytes = serde_json::to_vec(frame).map_err(|error| IpcError::Io(error.into()))?;
        bytes.push(b'\n');
        self.stream.write_all(&bytes)?;
        self.stream.flush()?;
        Ok(())
    }

    fn read_frame(&mut self) -> Result<Option<Frame>, IpcError> {
        loop {
            if let Some(position) = self.incoming.iter().position(|found| *found == b'\n') {
                let mut line: Vec<u8> = self.incoming.drain(..=position).collect();
                line.pop();
                if line.last() == Some(&b'\r') {
                    line.pop();
                }
                let frame: Frame =
                    serde_json::from_slice(&line).map_err(|_| IpcError::Protocol {
                        code: "protocol.malformed".to_string(),
                        message: String::new(),
                    })?;
                return Ok(Some(frame));
            }
            if self.incoming.len() > BACKPRESSURE_LIMIT {
                return Err(IpcError::Overflow);
            }
            let mut buffer = [0u8; 4096];
            match self.stream.read(&mut buffer) {
                Ok(0) => return Ok(None),
                Ok(count) => self.incoming.extend_from_slice(&buffer[..count]),
                Err(ref error) if error.kind() == ErrorKind::Interrupted => continue,
                Err(error) => return Err(IpcError::Io(error)),
            }
        }
    }
}

impl AsFd for Client {
    fn as_fd(&self) -> BorrowedFd<'_> {
        self.stream.as_fd()
    }
}

impl AsRawFd for Client {
    fn as_raw_fd(&self) -> RawFd {
        self.stream.as_raw_fd()
    }
}
