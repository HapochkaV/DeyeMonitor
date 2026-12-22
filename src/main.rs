#![cfg_attr(windows, windows_subsystem = "windows")]
mod config;
mod panel;
use panel::Notice;
mod engine;
mod model;
mod protocol;
mod style;
mod ui;
#[cfg(windows)]
mod win;
use crate::{
    config::Config,
    engine::{Engine, Event},
    protocol::Logger,
};

use std::{
    fs,
    io::Write,
    path::PathBuf,
    sync::{
        Arc, Mutex,
        mpsc::{self, Receiver, Sender},
    },
    thread,
    time::{Duration, Instant},
};

trait Platform {
    fn directory() -> PathBuf;
    fn wake();
    fn preview_font(name: &str) -> Option<Vec<u8>>;
    fn run(shared: Shared);
}
#[cfg(windows)]
use win::Windows as Host;

enum Command {
    Refresh,
    Reconnect,
    Stop,
}
struct State {
    config: Config,
    engine: Engine,
    epoch: Instant,
    events: Vec<Event>,
    dirty: Option<Instant>,
    worker: Sender<Command>,
    dialog: Sender<Notice>,
    editing: bool,
    quit: bool,
}
type Shared = Arc<Mutex<State>>;
impl State {
    fn now(&self) -> u64 {
        self.epoch.elapsed().as_secs()
    }
    fn changed(&mut self, old: &Config) {
        if self.config == *old {
            return;
        }
        self.config.normalize();
        self.dirty = Some(Instant::now());
        if old.connection != self.config.connection {
            let (a, b) = (&old.connection, &self.config.connection);
            if (a.demo, &a.ip, a.port, a.serial, a.slave)
                != (b.demo, &b.ip, b.port, b.serial, b.slave)
            {
                self.engine = Engine::default();
                self.events.clear();
            }
            let _ = self.worker.send(Command::Reconnect);
        }
        self.engine.configure(&self.config.battery);
        if old.battery != self.config.battery || old.connection != self.config.connection {
            self.signal(Notice::Sample);
        }
        Host::wake();
    }
    fn signal(&self, n: Notice) {
        if self.editing {
            let _ = self.dialog.send(n);
        }
    }
    fn open(&mut self, page: usize) {
        let _ = self.dialog.send(Notice::Open(page));
    }
    fn close(&mut self) {
        self.quit = true;
        let _ = self.worker.send(Command::Stop);
        let _ = self.dialog.send(Notice::Stop);
    }
}
fn log(msg: &str) {
    let dir = Host::directory();
    let path = dir.join("monitor.log");
    if fs::metadata(&path).is_ok_and(|m| m.len() > 256 * 1024) {
        let _ = fs::rename(&path, dir.join("monitor.log.1"));
    }
    if let Ok(mut f) = fs::OpenOptions::new().create(true).append(true).open(path) {
        let _ = writeln!(
            f,
            "{} {}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_secs(),
            msg
        );
    }
}
fn poll(shared: Shared, rx: Receiver<Command>) {
    let mut device = Logger::default();
    let mut failures = 0u32;
    let mut retry = false;
    let mut demo_start = Instant::now();
    let mut wait = Duration::ZERO;
    let mut earliest = Instant::now();
    loop {
        let command = if wait == Duration::MAX {
            rx.recv().map_err(|_| mpsc::RecvTimeoutError::Disconnected)
        } else {
            rx.recv_timeout(wait)
        };
        match command {
            Ok(Command::Stop) | Err(mpsc::RecvTimeoutError::Disconnected) => break,
            Ok(Command::Reconnect) => {
                device = Logger::default();
                failures = 0;
                retry = false;
                demo_start = Instant::now();
                wait = Duration::from_millis(350);
                continue;
            }
            _ => {}
        }
        // Collapse repeated refresh clicks and keep at least one second between poll starts.
        if earliest > Instant::now() {
            wait = earliest.saturating_duration_since(Instant::now());
            continue;
        }
        let start = Instant::now();
        earliest = start + Duration::from_secs(1);
        let c = shared.lock().unwrap().config.connection.clone();
        let data = if c.demo {
            engine::demo(demo_start.elapsed().as_secs())
        } else {
            device.read(&c)
        };
        let mut state = shared.lock().unwrap();
        if c != state.config.connection {
            wait = Duration::ZERO;
            continue;
        }
        // A single lost response should not create a false power event. Retry only
        // a receive timeout, once, on a new socket. Commands can cancel the wait.
        if let Err(ref e) = data
            && !retry
            && failures == 0
            && c.reconnect
            && !c.demo
            && protocol::timed_out(e)
        {
            log(&format!("{e}, retrying once"));
            retry = true;
            wait = Duration::from_millis(850);
            continue;
        }
        if retry && data.is_ok() {
            log("read recovered on retry");
        }
        retry = false;
        let now = state.now();
        if let Err(ref e) = data {
            if failures == 0 {
                log(&format!("poll failed: {e}"))
            }
            failures = failures.saturating_add(1);
        } else {
            if failures > 0 {
                log("connection restored")
            } else if state.engine.summary(now, c.interval).age.is_none() {
                log("first sample received")
            }
            failures = 0;
        }
        let State {
            config,
            engine,
            events,
            ..
        } = &mut *state;
        events.extend(engine.update(now, data, &config.battery, &config.alerts));
        state.signal(Notice::Sample);
        drop(state);
        Host::wake();
        wait = if failures == 0 || c.demo {
            Duration::from_secs(c.interval)
                .saturating_sub(start.elapsed())
                .max(Duration::from_millis(150))
        } else if !c.reconnect {
            Duration::MAX
        } else {
            Duration::from_secs(c.interval.max(1u64 << failures.min(6)).min(60))
        };
    }
}

#[cfg(windows)]
fn main() {
    if std::env::args().nth(1).as_deref() == Some("--panel") {
        panel::run();
        return;
    }
    let Some(_instance) = win::start() else {
        return;
    };
    let dir = Host::directory();
    let config = Config::load(&dir);
    if let Err(e) = config.store(&dir) {
        log(&format!("save: {e}"))
    }
    std::panic::set_hook(Box::new(|info| log(&format!("panic: {info}"))));
    let (worker, rx) = mpsc::channel();
    let (dialog, windows) = mpsc::channel();
    let shared = Arc::new(Mutex::new(State {
        config,
        engine: Engine::default(),
        epoch: Instant::now(),
        events: vec![],
        dirty: None,
        worker,
        dialog,
        editing: false,
        quit: false,
    }));
    let s = shared.clone();
    let reader = thread::spawn(move || poll(s, rx));
    let s = shared.clone();
    let widget = thread::spawn(move || Host::run(s));
    panel::serve(shared, windows);
    let _ = widget.join();
    let _ = reader.join();
}
