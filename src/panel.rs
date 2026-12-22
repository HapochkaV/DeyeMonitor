struct Dialog {
    inbox: Receiver<Message>,
    cfg: Config,
    snap: engine::Snapshot,
    received: Instant,
    history_offset: u64,
    view: ui::UiState,
    font: String,
}
impl eframe::App for Dialog {
    fn ui(&mut self, ui: &mut egui::Ui, _: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        loop {
            match self.inbox.try_recv() {
                Ok(Message::Init(mut cfg, profiles, page)) => {
                    cfg.profiles = profiles;
                    self.cfg = *cfg;
                    if let Some(page) = page {
                        self.view.page = page;
                        ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
                        ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
                    }
                }
                Ok(Message::Data(s)) => {
                    self.snap = *s;
                    self.received = Instant::now();
                    self.history_offset = 0;
                }
                Err(mpsc::TryRecvError::Empty) => break,
                Err(_) => {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    return;
                }
            }
        }
        let cfg = &mut self.cfg;
        let snap = &mut self.snap;
        let prev = cfg.clone();
        let theme = match cfg.theme {
            1 => egui::ThemePreference::Light,
            2 => egui::ThemePreference::Dark,
            _ => egui::ThemePreference::System,
        };
        if ctx.options(|o| o.theme_preference) != theme {
            ctx.set_theme(theme)
        }
        if self.font != cfg.profile().font {
            self.font = cfg.profile().font.clone();
            let mut fonts = egui::FontDefinitions::default();
            if let Some(bytes) = Host::preview_font("Segoe UI Symbol") {
                fonts.font_data.insert(
                    "symbols".into(),
                    Arc::new(egui::FontData::from_owned(bytes)),
                );
                for family in fonts.families.values_mut() {
                    family.push("symbols".into());
                }
            }
            let mut list = fonts.families[&egui::FontFamily::Proportional].clone();
            if let Some(bytes) = Host::preview_font(&self.font) {
                fonts
                    .font_data
                    .insert("custom".into(), Arc::new(egui::FontData::from_owned(bytes)));
                list.insert(0, "custom".into());
            }
            fonts
                .families
                .insert(egui::FontFamily::Name("preview".into()), list);
            ctx.set_fonts(fonts);
        }
        // Keep the time axis accurate when the next poll is delayed or disabled.
        let elapsed = self.received.elapsed().as_secs();
        if elapsed > self.history_offset {
            let delta = elapsed - self.history_offset;
            for (age, _) in &mut snap.history {
                *age = age.saturating_add(delta);
            }
            snap.history.retain(|(age, _)| *age <= 3600);
            self.history_offset = elapsed;
        }
        let age = snap.age;
        snap.age = age.map(|age| age + elapsed);
        if snap.online
            && snap
                .age
                .is_some_and(|a| a > (cfg.connection.interval * 3).max(10))
        {
            snap.online = false;
            snap.stale = true;
            snap.runtime = None;
            snap.charge_time = None;
            snap.remaining = None;
            snap.available = None;
        }
        let refresh = self.view.show(ui, cfg, snap);
        snap.age = age;
        if refresh || *cfg != prev {
            let _ = send(
                &mut std::io::stdout(),
                &(cfg.clone(), &cfg.profiles, refresh),
            );
        }
        if matches!(self.view.page, 0 | 2)
            || (matches!(self.view.page, 3 | 4 | 7)
                && cfg.profile().items.iter().any(|i| i.enabled && i.id == 18))
        {
            ctx.request_repaint_after(Duration::from_secs(1));
        }
    }
}
// The editor is the same executable with inherited anonymous pipes. The graphics
// driver and eframe release all their resources on exit, even after a GPU error.
use super::*;
use eframe::egui;
use serde::{Deserialize, Serialize};
use std::{
    io::{self, BufRead, BufReader},
    process::{Command as Spawn, Stdio},
};
use style::Profile;

pub enum Notice {
    Open(usize),
    Config,
    Sample,
    Stop,
}
#[derive(Serialize, Deserialize)]
enum Message {
    Init(Box<Config>, Vec<Profile>, Option<usize>),
    Data(Box<engine::Snapshot>),
}
fn send(w: &mut impl Write, data: &impl Serialize) -> io::Result<()> {
    let mut bytes = serde_json::to_vec(data)?;
    bytes.push(b'\n');
    w.write_all(&bytes)?;
    w.flush()
}
fn session(shared: &Shared, rx: &Receiver<Notice>, page: usize) -> io::Result<()> {
    let mut child = Spawn::new(std::env::current_exe()?)
        .arg("--panel")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()?;
    let mut input = child.stdin.take().unwrap();
    let output = child.stdout.take().unwrap();
    let s = shared.clone();
    let reader = thread::spawn(move || {
        for line in BufReader::new(output).lines().map_while(Result::ok) {
            let Ok((mut cfg, profiles, refresh)) =
                serde_json::from_str::<(Config, Vec<Profile>, bool)>(&line)
            else {
                continue;
            };
            cfg.profiles = profiles;
            cfg.normalize();
            let mut state = s.lock().unwrap();
            let old = std::mem::replace(&mut state.config, cfg);
            state.changed(&old);
            if refresh {
                let _ = state.worker.send(Command::Refresh);
            }
        }
    });
    let mut next = Notice::Open(page);
    shared.lock().unwrap().editing = true;
    loop {
        let state = shared.lock().unwrap();
        if state.quit {
            break;
        }
        let msg = match next {
            Notice::Open(page) => Message::Init(
                Box::new(state.config.clone()),
                state.config.profiles.clone(),
                Some(page),
            ),
            Notice::Config => Message::Init(
                Box::new(state.config.clone()),
                state.config.profiles.clone(),
                None,
            ),
            Notice::Sample => Message::Data(Box::new(
                state
                    .engine
                    .snapshot(state.now(), state.config.connection.interval),
            )),
            Notice::Stop => break,
        };
        drop(state);
        if send(&mut input, &msg).is_err() {
            break;
        }
        if matches!(next, Notice::Open(_)) {
            next = Notice::Sample;
            continue;
        }
        loop {
            match rx.recv_timeout(Duration::from_millis(300)) {
                Ok(n) => {
                    next = n;
                    break;
                }
                Err(mpsc::RecvTimeoutError::Timeout) if child.try_wait()?.is_none() => {}
                _ => {
                    next = Notice::Stop;
                    break;
                }
            }
        }
    }
    drop(input);
    shared.lock().unwrap().editing = false;
    let status = child.wait()?;
    let _ = reader.join();
    if !status.success() {
        log(&format!("settings process: {status}"))
    }
    Ok(())
}
pub fn serve(shared: Shared, rx: Receiver<Notice>) {
    while !shared.lock().unwrap().quit {
        match rx.recv() {
            Ok(Notice::Open(page)) => {
                if let Err(e) = session(&shared, &rx, page) {
                    log(&format!("editor: {e}"))
                }
            }
            Ok(Notice::Stop) | Err(_) => break,
            _ => {}
        }
    }
}
pub fn run() {
    // Use the 256px PNG frame of the bundled multi-resolution Windows icon.
    let ico = include_bytes!("../assets/DeyeMonitor.ico");
    let index = 6 + 16 * (ico[4] as usize - 1) + 12;
    let png = u32::from_le_bytes(ico[index..index + 4].try_into().unwrap()) as usize;
    let mut options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([844., 640.])
            .with_min_inner_size([660., 460.])
            .with_active(true),
        ..Default::default()
    };
    if let Ok(icon) = eframe::icon_data::from_png_bytes(&ico[png..]) {
        options.viewport = options.viewport.with_icon(icon);
    }
    let result = eframe::run_native(
        "DeyeMonitor",
        options,
        Box::new(|cc| {
            let ctx = cc.egui_ctx.clone();
            let (tx, inbox) = mpsc::channel();
            thread::spawn(move || {
                for line in io::stdin().lock().lines().map_while(Result::ok) {
                    if let Ok(msg) = serde_json::from_str(&line) {
                        if tx.send(msg).is_err() {
                            return;
                        }
                        ctx.request_repaint();
                    }
                }
                drop(tx);
                ctx.request_repaint();
            });
            Ok(Box::new(Dialog {
                inbox,
                cfg: Config::default(),
                snap: Default::default(),
                received: Instant::now(),
                history_offset: 0,
                view: ui::UiState::default(),
                font: String::new(),
            }))
        }),
    );
    if let Err(e) = result {
        log(&format!("settings: {e}"))
    }
}
