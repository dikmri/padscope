use std::collections::BTreeMap;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::net::Shutdown;
use std::os::fd::{AsFd, AsRawFd, RawFd};
use std::os::unix::fs::OpenOptionsExt;
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use evdev::{
    AbsoluteAxisCode as Abs, Device, EventSummary, FFEffect, FFEffectCode, FFEffectData,
    FFEffectKind, FFReplay, FFTrigger, KeyCode as Key,
};
use kargui::Waker;
use nix::libc;
use nix::sys::inotify::{AddWatchFlags, InitFlags, Inotify};

use crate::input::{Axis, Button, Code, Input, PadModel, controller_button};

const DEV: &str = "/dev/input";
const SYS: &str = "/sys/class/input";
pub(crate) const RUMBLE_MS: u16 = 350;

#[derive(Default, PartialEq, Eq)]
pub(crate) struct Nodes {
    pub(crate) event: Option<PathBuf>,
    pub(crate) joystick: Option<PathBuf>,
}

impl Nodes {
    fn path(&self, backend: Backend) -> Option<&Path> {
        match backend {
            Backend::Evdev => self.event.as_deref(),
            Backend::Joydev => self.joystick.as_deref(),
        }
    }
}

#[derive(Clone, Copy)]
pub(crate) enum Transport {
    Usb,
    Bluetooth,
    Virtual,
    I2c,
    Unknown,
}

pub(crate) struct Pad {
    pub(crate) id: u64,
    pub(crate) name: Option<String>,
    pub(crate) choice: String,
    pub(crate) transport: Transport,
    pub(crate) vid_pid: Option<(u16, u16)>,
    pub(crate) model: PadModel,
    pub(crate) driver: Option<String>,
    pub(crate) nodes: Nodes,
    pub(crate) event_error: Option<io::Error>,
    pub(crate) joystick_error: Option<io::Error>,
    pub(crate) read_error: Option<io::Error>,
    pub(crate) connected: Option<Connected>,
    sys: PathBuf,
}

impl Pad {
    fn new(id: u64, sys: PathBuf, nodes: Nodes) -> Self {
        let name = text(&sys.join("name"));
        let read_id = |key| u16::from_str_radix(&text(&sys.join("id").join(key))?, 16).ok();
        let transport = match read_id("bustype") {
            Some(0x03) => Transport::Usb,
            Some(0x05) => Transport::Bluetooth,
            Some(0x06) => Transport::Virtual,
            Some(0x18) => Transport::I2c,
            _ => Transport::Unknown,
        };
        let vid_pid = read_id("vendor").zip(read_id("product"));
        let driver = sys
            .ancestors()
            .take_while(|path| path.starts_with("/sys/devices"))
            .find_map(|path| {
                fs::read_link(path.join("driver"))
                    .ok()?
                    .file_name()?
                    .to_str()
                    .map(str::to_owned)
            });
        let mut pad = Self {
            id,
            name,
            choice: String::new(),
            transport,
            vid_pid,
            model: PadModel::identify(vid_pid),
            driver,
            nodes: Nodes::default(),
            event_error: None,
            joystick_error: None,
            read_error: None,
            connected: None,
            sys,
        };
        pad.refresh(nodes);
        pad
    }

    pub(crate) fn display_name(&self) -> Option<&str> {
        match self.model {
            PadModel::Generic => self.name.as_deref(),
            PadModel::TegenariaLite => Some("GameSir Tegenaria Lite"),
        }
    }

    fn refresh(&mut self, nodes: Nodes) {
        if self.nodes != nodes {
            if self
                .connected
                .as_ref()
                .is_some_and(|c| self.nodes.path(c.backend()) != nodes.path(c.backend()))
            {
                self.connected = None;
            }
            let suffix = nodes
                .event
                .as_ref()
                .or(nodes.joystick.as_ref())
                .and_then(|p| p.file_name())
                .and_then(|s| s.to_str())
                .unwrap_or("");
            self.choice = match self.display_name() {
                Some(name) => format!("{name}  ·  {suffix}"),
                None => suffix.to_owned(),
            };
            self.nodes = nodes;
        }
        if let Some(connected) = self.connected.as_mut()
            && connected.backend() == Backend::Evdev
        {
            if let Some(path) = self.nodes.event.as_deref() {
                connected.refresh_rumble(path, &self.sys);
            }
            return;
        }
        self.event_error = None;
        if let Some(path) = self.nodes.event.as_deref() {
            match Connected::evdev(path, &self.sys) {
                Ok(connected) => {
                    self.connected = Some(connected);
                    self.joystick_error = None;
                    self.read_error = None;
                    return;
                }
                Err(err) => self.event_error = Some(err),
            }
        }
        self.joystick_error = None;
        if self.connected.is_none()
            && let Some(path) = self.nodes.joystick.as_deref()
        {
            match Connected::joydev(path, &self.sys) {
                Ok(connected) => {
                    self.connected = Some(connected);
                    self.read_error = None;
                }
                Err(err) => self.joystick_error = Some(err),
            }
        }
    }
}

fn text(path: &Path) -> Option<String> {
    let mut value = fs::read_to_string(path).ok()?;
    value.truncate(value.trim_end().len());
    (!value.is_empty()).then_some(value)
}

fn parent(node: &Path) -> io::Result<PathBuf> {
    let name = node.file_name().ok_or(io::ErrorKind::InvalidInput)?;
    fs::canonicalize(Path::new(SYS).join(name).join("device"))
}

fn pad_bitmap(bitmap: &str) -> bool {
    // sysfs prints kernel unsigned-long words, most significant word first.
    let mut game_button = false;
    let mut typing = 0;
    for (word, hex) in bitmap.split_ascii_whitespace().rev().enumerate() {
        let Ok(mut bits) = usize::from_str_radix(hex, 16) else {
            return false;
        };
        while bits != 0 {
            let code = word * usize::BITS as usize + bits.trailing_zeros() as usize;
            match Key(code as u16) {
                Key::KEY_A => typing |= 1,
                Key::KEY_Z => typing |= 2,
                Key::KEY_ENTER => typing |= 4,
                Key::KEY_SPACE => typing |= 8,
                _ => game_button |= matches!(code, 0x120..=0x13f | 0x150..=0x151 | 0x220..=0x223),
            }
            bits &= bits - 1;
        }
        // Broad virtual keyboard devices can advertise the BTN_GAMEPAD range too.
        if typing == 15 {
            return false;
        }
    }
    game_button
}

fn discover() -> io::Result<BTreeMap<PathBuf, Nodes>> {
    let entries = match fs::read_dir(DEV) {
        Ok(entries) => entries,
        Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(BTreeMap::new()),
        Err(err) => return Err(err),
    };
    let mut found = BTreeMap::<_, Nodes>::new();
    for entry in entries {
        let entry = entry?;
        let filename = entry.file_name();
        let Some(name) = filename.to_str() else {
            continue;
        };
        let numbered = |prefix| {
            name.strip_prefix(prefix)
                .is_some_and(|t| !t.is_empty() && t.bytes().all(|b| b.is_ascii_digit()))
        };
        let event = numbered("event");
        if !event && !numbered("js") {
            continue;
        }
        let node = entry.path();
        let Ok(sys) = parent(&node) else { continue };
        let nodes = found.entry(sys).or_default();
        if event {
            nodes.event = Some(node);
        } else {
            nodes.joystick = Some(node);
        }
    }
    // joydev identifies legacy pads too; capability bits identify evdev-only pads even when opening is denied.
    found.retain(|sys, nodes| {
        nodes.joystick.is_some()
            || text(&sys.join("capabilities/key")).is_some_and(|bits| pad_bitmap(&bits))
    });
    Ok(found)
}

fn open_node(path: &Path, sys: &Path, write: bool) -> io::Result<File> {
    let file = OpenOptions::new()
        .read(true)
        .write(write)
        .custom_flags(libc::O_NONBLOCK)
        .open(path)?;
    // The event number can be reused after unplugging. Keep the opened fd only for the discovered device.
    if parent(path)? != sys {
        return Err(io::ErrorKind::NotFound.into());
    }
    Ok(file)
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Backend {
    Evdev,
    Joydev,
}

impl Backend {
    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::Evdev => "EVDEV",
            Self::Joydev => "JOYDEV",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Rumble {
    Ready,
    Unsupported,
    ReadOnly,
    Legacy,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Motors {
    Both,
    Strong,
    Weak,
}

impl Motors {
    pub(crate) const ALL: [Self; 3] = [Self::Both, Self::Strong, Self::Weak];

    fn effect(self) -> FFEffectData {
        FFEffectData {
            direction: 0,
            trigger: FFTrigger::default(),
            replay: FFReplay {
                length: RUMBLE_MS,
                delay: 0,
            },
            kind: FFEffectKind::Rumble {
                strong_magnitude: if self == Self::Weak { 0 } else { 0x8000 },
                weak_magnitude: if self == Self::Strong { 0 } else { 0x6500 },
            },
        }
    }
}

pub(crate) struct Connected {
    pub(crate) input: Input,
    pub(crate) rumble: Rumble,
    pub(crate) feedback: Option<(Motors, io::Result<()>)>,
    reader: Reader,
}

enum Reader {
    Evdev {
        device: Device,
        effect: Option<(Motors, FFEffect)>,
    },
    Joydev(Joystick),
}

impl Connected {
    fn evdev(path: &Path, sys: &Path) -> io::Result<Self> {
        let device = Device::from_fd(open_node(path, sys, false)?.into())?;
        let mut buttons = Vec::new();
        if let Some(keys) = device.supported_keys() {
            let pressed = device.get_key_state()?;
            buttons.extend(
                keys.iter()
                    .filter(|key| controller_button(key.0))
                    .map(|code| Button {
                        code,
                        down: pressed.contains(code),
                        tested: false,
                    }),
            );
        }
        let axes = device
            .get_absinfo()?
            .map(|(code, info)| Axis::new(code, info.minimum(), info.maximum(), Some(info.value())))
            .collect();
        let rumble = if device
            .supported_ff()
            .is_some_and(|ff| ff.contains(FFEffectCode::FF_RUMBLE))
        {
            Rumble::ReadOnly
        } else {
            Rumble::Unsupported
        };
        let mut connected = Self {
            input: Input::new(buttons, axes, Instant::now()),
            rumble,
            feedback: None,
            reader: Reader::Evdev {
                device,
                effect: None,
            },
        };
        connected.refresh_rumble(path, sys);
        Ok(connected)
    }

    fn joydev(path: &Path, sys: &Path) -> io::Result<Self> {
        let joystick = Joystick::open(open_node(path, sys, false)?)?;
        let buttons = joystick
            .buttons
            .iter()
            .copied()
            .filter(|&code| controller_button(code))
            .map(|code| Button {
                code: Key(code),
                down: false,
                tested: false,
            })
            .collect();
        let axes = joystick
            .axes
            .iter()
            .map(|&code| Axis::new(Abs(u16::from(code)), -32767, 32767, None))
            .collect();
        let now = Instant::now();
        let mut connected = Self {
            input: Input::new(buttons, axes, now),
            rumble: Rumble::Legacy,
            feedback: None,
            reader: Reader::Joydev(joystick),
        };
        connected.pump(now)?;
        Ok(connected)
    }

    pub(crate) fn backend(&self) -> Backend {
        match self.reader {
            Reader::Evdev { .. } => Backend::Evdev,
            Reader::Joydev(_) => Backend::Joydev,
        }
    }

    fn fd(&self) -> RawFd {
        match &self.reader {
            Reader::Evdev { device, .. } => device.as_raw_fd(),
            Reader::Joydev(joystick) => joystick.file.as_raw_fd(),
        }
    }

    fn pump(&mut self, now: Instant) -> io::Result<bool> {
        let input = &mut self.input;
        match &mut self.reader {
            Reader::Joydev(joystick) => joystick.pump(input, now),
            Reader::Evdev { device, .. } => {
                let mut changed = false;
                match device.fetch_events() {
                    Ok(events) => {
                        for event in events {
                            let (code, value) = match event.destructure() {
                                EventSummary::Key(_, code, value) => (Code::Button(code), value),
                                EventSummary::AbsoluteAxis(_, code, value) => {
                                    (Code::Axis(code), value)
                                }
                                _ => continue,
                            };
                            changed |= input.update(code, value, true, now);
                        }
                    }
                    Err(err)
                        if matches!(
                            err.kind(),
                            io::ErrorKind::WouldBlock | io::ErrorKind::Interrupted
                        ) => {}
                    Err(err) => return Err(err),
                }
                Ok(changed)
            }
        }
    }

    fn refresh_rumble(&mut self, path: &Path, sys: &Path) {
        if !matches!(self.rumble, Rumble::Ready | Rumble::ReadOnly) {
            return;
        }
        // Keep the read stream and observations when udev adds or removes its write ACL.
        let next = if open_node(path, sys, true).is_ok() {
            Rumble::Ready
        } else {
            Rumble::ReadOnly
        };
        if next != self.rumble {
            self.rumble = next;
            self.feedback = None;
            if next == Rumble::ReadOnly
                && let Reader::Evdev { effect, .. } = &mut self.reader
            {
                *effect = None;
            }
        }
    }

    fn vibrate(&mut self, path: &Path, sys: &Path, motors: Motors) -> io::Result<()> {
        if self.rumble != Rumble::Ready {
            return Err(io::ErrorKind::Unsupported.into());
        }
        let Reader::Evdev { effect, .. } = &mut self.reader else {
            return Err(io::ErrorKind::Unsupported.into());
        };
        let (last, effect) = match effect {
            Some(effect) => effect,
            slot @ None => {
                // FFEffect owns a duplicate of this writable fd; the input fd remains read-only.
                let mut device = Device::from_fd(open_node(path, sys, true)?.into())?;
                slot.insert((motors, device.upload_ff_effect(motors.effect())?))
            }
        };
        if *last != motors {
            effect.update(motors.effect())?;
            *last = motors;
        }
        effect.play(1)
    }
}

// From linux/joystick.h; the map ioctls use fixed-size arrays, not the number of active controls.
const JS_ABS_MAP: usize = 0x40;
const JS_KEY_MAP: usize = 0x200;
nix::ioctl_read!(js_axes, b'j', 0x11, u8);
nix::ioctl_read!(js_buttons, b'j', 0x12, u8);
nix::ioctl_read!(js_axis_map, b'j', 0x32, [u8; JS_ABS_MAP]);
nix::ioctl_read!(js_button_map, b'j', 0x34, [u16; JS_KEY_MAP]);

struct Joystick {
    file: File,
    axes: Vec<u8>,
    buttons: Vec<u16>,
}

impl Joystick {
    fn open(file: File) -> io::Result<Self> {
        let mut na = 0;
        let mut nb = 0;
        let mut axes = [0; JS_ABS_MAP];
        let mut buttons = [0; JS_KEY_MAP];
        let fd = file.as_raw_fd();
        // SAFETY: Each ioctl receives a live joydev fd and writable storage of its encoded size.
        unsafe {
            js_axes(fd, &mut na)?;
            js_buttons(fd, &mut nb)?;
            js_axis_map(fd, &mut axes)?;
            js_button_map(fd, &mut buttons)?;
        }
        let axes = axes
            .get(..usize::from(na))
            .ok_or(io::ErrorKind::InvalidData)?
            .to_vec();
        let buttons = buttons[..usize::from(nb)].to_vec();
        Ok(Self {
            file,
            axes,
            buttons,
        })
    }

    fn pump(&mut self, input: &mut Input, now: Instant) -> io::Result<bool> {
        let mut buf = [0; 8 * 64];
        let mut changed = false;
        for _ in 0..6 {
            let len = match self.file.read(&mut buf) {
                Ok(0) => return Err(io::ErrorKind::UnexpectedEof.into()),
                Ok(len) if len % 8 == 0 => len,
                Ok(_) => return Err(io::ErrorKind::InvalidData.into()),
                Err(err) if err.kind() == io::ErrorKind::WouldBlock => break,
                Err(err) if err.kind() == io::ErrorKind::Interrupted => continue,
                Err(err) => return Err(err),
            };
            for record in buf[..len].chunks_exact(8) {
                if let Some((code, value, live)) = joystick_event(record, &self.axes, &self.buttons)
                {
                    changed |= input.update(code, value, live, now);
                }
            }
        }
        Ok(changed)
    }
}

fn joystick_event(record: &[u8], axes: &[u8], buttons: &[u16]) -> Option<(Code, i32, bool)> {
    let index = usize::from(record[7]);
    let kind = record[6];
    let code = match kind & !0x80 {
        0x01 => Code::Button(Key(*buttons.get(index)?)),
        0x02 => Code::Axis(Abs(u16::from(*axes.get(index)?))),
        _ => return None,
    };
    let value = i32::from(i16::from_ne_bytes([record[4], record[5]]));
    Some((code, value, kind & 0x80 == 0))
}

#[derive(Default)]
pub(crate) struct Monitor {
    pub(crate) pads: Vec<Pad>,
    pub(crate) scanned: bool,
    pub(crate) found: u64,
    pub(crate) removed: u64,
    pub(crate) scan_error: Option<io::Error>,
    pub(crate) fatal: Option<io::Error>,
    requests: Requests,
}

impl Monitor {
    fn scan(&mut self) {
        self.scanned = true;
        let found = match discover() {
            Ok(found) => found,
            Err(error) => {
                self.scan_error = Some(error);
                return;
            }
        };
        self.scan_error = None;
        let previous = self.pads.len();
        self.pads.retain(|pad| found.contains_key(&pad.sys));
        self.removed += (previous - self.pads.len()) as u64;
        for (sys, nodes) in found {
            if let Some(pad) = self.pads.iter_mut().find(|p| p.sys == sys) {
                pad.refresh(nodes);
            } else {
                self.found += 1;
                self.pads.push(Pad::new(self.found, sys, nodes));
            }
        }
    }
}

pub(crate) enum Command {
    Scan,
    Rumble(u64, Motors),
}

#[derive(Default)]
struct Requests {
    scan: bool,
    rumble: Option<(u64, Motors)>,
}

pub(crate) struct Worker {
    state: Arc<Mutex<Monitor>>,
    control: UnixStream,
    thread: Option<JoinHandle<()>>,
}

impl Worker {
    pub(crate) fn start(waker: Waker) -> io::Result<Self> {
        let (control, peer) = UnixStream::pair()?;
        control.set_nonblocking(true)?;
        peer.set_nonblocking(true)?;
        let state = Arc::new(Mutex::new(Monitor::default()));
        let shared = Arc::clone(&state);
        let thread = thread::Builder::new()
            .name("gamepad-input".into())
            .spawn(move || {
                if let Err(err) = run_worker(peer, &shared, &waker) {
                    let mut monitor = shared.lock().unwrap();
                    for pad in &mut monitor.pads {
                        pad.connected = None;
                    }
                    monitor.fatal = Some(err);
                    drop(monitor);
                    waker.wake();
                }
            })?;
        Ok(Self {
            state,
            control,
            thread: Some(thread),
        })
    }

    pub(crate) fn monitor(&self) -> MutexGuard<'_, Monitor> {
        self.state.lock().unwrap()
    }

    pub(crate) fn request(&self, command: Command) {
        let mut state = self.monitor();
        match command {
            Command::Scan => state.requests.scan = true,
            Command::Rumble(id, motors) => state.requests.rumble = Some((id, motors)),
        }
        drop(state);
        // A full socket already has a pending wake. The commands themselves live under the mutex.
        let _ = (&self.control).write(&[1]);
    }
}

impl Drop for Worker {
    fn drop(&mut self) {
        let _ = self.control.shutdown(Shutdown::Both);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

fn watch_nodes() -> nix::Result<Inotify> {
    let watch = Inotify::init(InitFlags::IN_CLOEXEC | InitFlags::IN_NONBLOCK)?;
    watch.add_watch(
        DEV,
        AddWatchFlags::IN_CREATE
            | AddWatchFlags::IN_DELETE
            | AddWatchFlags::IN_MOVED_FROM
            | AddWatchFlags::IN_MOVED_TO
            | AddWatchFlags::IN_ATTRIB
            | AddWatchFlags::IN_DELETE_SELF
            | AddWatchFlags::IN_MOVE_SELF,
    )?;
    Ok(watch)
}

fn interest(fd: RawFd) -> libc::pollfd {
    libc::pollfd {
        fd,
        events: libc::POLLIN,
        revents: 0,
    }
}

fn run_worker(mut control: UnixStream, state: &Mutex<Monitor>, waker: &Waker) -> io::Result<()> {
    const FRAME: Duration = Duration::from_millis(16);
    const FALLBACK_SCAN: Duration = Duration::from_secs(1);
    const LOST: i16 = libc::POLLERR | libc::POLLHUP | libc::POLLNVAL;
    let mut watch = None;
    let mut fds = Vec::new();
    let mut scan = true;
    let mut rebuild = true;
    let mut dirty = false;
    let mut draw_at = Instant::now();
    let mut retry_at = draw_at;
    loop {
        let now = Instant::now();
        if scan || (watch.is_none() && now >= retry_at) {
            if watch.is_none() {
                watch = watch_nodes().ok();
            }
            retry_at = now + FALLBACK_SCAN;
            state.lock().unwrap().scan();
            rebuild = true;
            scan = false;
            dirty = true;
        }
        if rebuild {
            fds.clear();
            fds.push(interest(control.as_raw_fd()));
            fds.push(interest(
                watch.as_ref().map_or(-1, |w| w.as_fd().as_raw_fd()),
            ));
            fds.extend(
                state
                    .lock()
                    .unwrap()
                    .pads
                    .iter()
                    .map(|pad| interest(pad.connected.as_ref().map_or(-1, Connected::fd))),
            );
            rebuild = false;
        }
        if dirty && now >= draw_at {
            waker.wake();
            draw_at = now + FRAME;
            dirty = false;
        }
        let deadline = [
            dirty.then_some(draw_at),
            watch.is_none().then_some(retry_at),
        ]
        .into_iter()
        .flatten()
        .min();
        let timeout = deadline.map_or(-1, |d| {
            (d.saturating_duration_since(Instant::now()).as_millis() + 1) as i32
        });
        // SAFETY: poll borrows the initialized array for this call. Only this thread replaces device fds.
        let ready = unsafe { libc::poll(fds.as_mut_ptr(), fds.len() as libc::nfds_t, timeout) };
        if ready < 0 {
            let error = io::Error::last_os_error();
            if error.kind() == io::ErrorKind::Interrupted {
                continue;
            }
            return Err(error);
        }
        if ready == 0 {
            continue;
        }
        if fds[0].revents & LOST != 0 {
            return Ok(());
        }
        let control_ready = fds[0].revents & libc::POLLIN != 0;
        if control_ready && matches!(control.read(&mut [0; 32]), Ok(0)) {
            return Ok(());
        }
        if fds[1].revents != 0
            && let Some(source) = &watch
        {
            use AddWatchFlags as F;
            let lost = match source.read_events() {
                Ok(events) => {
                    scan = true;
                    events.iter().any(|event| {
                        event
                            .mask
                            .intersects(F::IN_IGNORED | F::IN_DELETE_SELF | F::IN_MOVE_SELF)
                    })
                }
                Err(nix::errno::Errno::EAGAIN) => false,
                Err(_) => true,
            };
            if lost || fds[1].revents & LOST != 0 {
                watch = None;
                scan = true;
            }
        }
        if control_ready || fds[2..].iter().any(|fd| fd.revents != 0) {
            let mut monitor = state.lock().unwrap();
            let now = Instant::now();
            for (fd, pad) in fds[2..].iter().zip(&mut monitor.pads) {
                let Some(connected) = pad.connected.as_mut() else {
                    continue;
                };
                let result = if fd.revents & LOST != 0 {
                    Err(io::Error::from_raw_os_error(libc::ENODEV))
                } else if fd.revents & libc::POLLIN != 0 {
                    connected.pump(now)
                } else {
                    continue;
                };
                match result {
                    Ok(changed) => dirty |= changed,
                    Err(err) => {
                        pad.read_error = Some(err);
                        pad.connected = None;
                        rebuild = true;
                        dirty = true;
                    }
                }
            }
            if control_ready {
                let requests = std::mem::take(&mut monitor.requests);
                scan |= requests.scan;
                if let Some((id, motors)) = requests.rumble
                    && let Some(pad) = monitor.pads.iter_mut().find(|pad| pad.id == id)
                    && let Some(connected) = pad.connected.as_mut()
                    && let Some(path) = pad.nodes.event.as_deref()
                {
                    connected.feedback = Some((motors, connected.vibrate(path, &pad.sys, motors)));
                    dirty = true;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn motor_tests_do_not_drive_the_other_motor() {
        for motors in Motors::ALL {
            let effect = motors.effect();
            let FFEffectKind::Rumble {
                strong_magnitude,
                weak_magnitude,
            } = effect.kind
            else {
                panic!("not a rumble effect");
            };
            assert!(effect.replay.length > 0 && effect.replay.length <= 500);
            match motors {
                Motors::Both => assert!(strong_magnitude > 0 && weak_magnitude > 0),
                Motors::Strong => assert!(strong_magnitude > 0 && weak_magnitude == 0),
                Motors::Weak => assert!(strong_magnitude == 0 && weak_magnitude > 0),
            }
        }
    }

    #[test]
    fn event_only_pads_do_not_include_full_keyboards_with_gamepad_codes() {
        let bitmap = |codes: &[Key]| {
            let word_bits = usize::BITS as usize;
            let mut words = vec![0usize; 1 + usize::from(Key::BTN_SOUTH.0) / word_bits];
            for &Key(code) in codes {
                let code = usize::from(code);
                words[code / word_bits] |= 1 << (code % word_bits);
            }
            words
                .iter()
                .rev()
                .map(|word| format!("{word:x}"))
                .collect::<Vec<_>>()
                .join(" ")
        };
        assert!(pad_bitmap(&bitmap(&[Key::BTN_SOUTH, Key::BTN_EAST])));
        assert!(!pad_bitmap(&bitmap(&[
            Key::BTN_SOUTH,
            Key::KEY_A,
            Key::KEY_Z,
            Key::KEY_ENTER,
            Key::KEY_SPACE,
        ])));
    }

    #[test]
    fn joydev_uses_kernel_axis_and_button_codes_not_record_indices() {
        let mut record = [0; 8];
        record[4..6].copy_from_slice(&(-32767_i16).to_ne_bytes());
        record[6] = 0x82; // JS_EVENT_INIT | JS_EVENT_AXIS
        record[7] = 1;
        let axis_map = [Abs::ABS_X.0 as u8, Abs::ABS_HAT0Y.0 as u8];
        let button_map = [Key::BTN_MODE.0, Key::BTN_EAST.0];
        assert!(matches!(
            joystick_event(&record, &axis_map, &button_map),
            Some((Code::Axis(Abs::ABS_HAT0Y), -32767, false))
        ));
        record[4..6].copy_from_slice(&1_i16.to_ne_bytes());
        record[6] = 0x01;
        assert!(matches!(
            joystick_event(&record, &axis_map, &button_map),
            Some((Code::Button(Key::BTN_EAST), 1, true))
        ));
        record[7] = 2;
        assert!(joystick_event(&record, &axis_map, &button_map).is_none());
    }
}
