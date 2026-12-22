mod area;
mod paint;
use super::*;
use std::{
    ffi::c_void,
    ptr::{null, null_mut},
    sync::atomic::{AtomicPtr, Ordering},
};
use windows_sys::{
    Win32::{
        Foundation::*,
        Graphics::Gdi::*,
        System::{LibraryLoader::*, Registry::*, Threading::*},
        UI::{HiDpi::*, Shell::*, WindowsAndMessaging::*},
    },
    core::w,
};
pub struct Windows;
// Explorer may raise the taskbar without changing the widget's visibility or
// geometry. Repair only that overlap, leaving menus and other apps alone.
fn covered_by_bar(widget: HWND, bar: HWND) -> bool {
    unsafe {
        let mut rect = RECT::default();
        if bar.is_null() || GetWindowRect(widget, &mut rect) == 0 {
            return false;
        }
        let hit = WindowFromPoint(POINT {
            x: rect.left + (rect.right - rect.left) / 2,
            y: rect.top + (rect.bottom - rect.top) / 2,
        });
        hit == bar || (!hit.is_null() && hit != widget && GetAncestor(hit, GA_ROOT) == bar)
    }
}

fn raise_widget(widget: HWND) -> bool {
    unsafe {
        SetWindowPos(
            widget,
            HWND_TOPMOST,
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW,
        ) != 0
    }
}
// The shell can move the entire taskbar above ordinary topmost windows
// during Start and Search. Keep a separate child surface inside that band.
// Our top-level window remains the stable tray owner across Explorer restarts.
#[derive(Default)]
struct Surface {
    child: HWND,
    retry: Option<Instant>,
}
impl Surface {
    fn detach(&mut self) {
        if !self.child.is_null() {
            unsafe {
                if IsWindow(self.child) != 0
                    && GetWindowThreadProcessId(self.child, null_mut()) == GetCurrentThreadId()
                {
                    DestroyWindow(self.child);
                }
            }
            self.child = null_mut();
        }
    }
    fn choose(&mut self, owner: HWND, bar: HWND) -> HWND {
        unsafe {
            if !self.child.is_null() {
                if !bar.is_null()
                    && IsWindow(self.child) != 0
                    && GetParent(self.child) == bar
                    && GetWindowThreadProcessId(self.child, null_mut()) == GetCurrentThreadId()
                {
                    return self.child;
                }
                self.detach();
                self.retry = None;
            }
            if bar.is_null() || self.retry.is_some_and(|due| Instant::now() < due) {
                return owner;
            }
            let h = CreateWindowExW(
                WS_EX_LAYERED | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW,
                CLASS,
                w!("DeyeMonitor.Widget"),
                WS_POPUP,
                0,
                0,
                1,
                1,
                null_mut(),
                null_mut(),
                GetModuleHandleW(null()),
                null(),
            );
            if !h.is_null() {
                SetWindowLongW(h, GWL_STYLE, WS_CHILD as i32);
                SetParent(h, bar);
                if GetParent(h) == bar {
                    self.child = h;
                    return h;
                }
                DestroyWindow(h);
            }
            self.retry = Some(Instant::now() + Duration::from_secs(5));
            owner
        }
    }
}
impl Drop for Surface {
    fn drop(&mut self) {
        self.detach();
    }
}

const CLASS: *const u16 = w!("DeyeMonitor.Taskbar.1");
const RUN: *const u16 = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
const CALLBACK: u32 = WM_APP + 1;
const ACTION: u32 = WM_APP + 2;
const WAKE: u32 = WM_APP + 3;
static HWND_APP: AtomicPtr<c_void> = AtomicPtr::new(null_mut());
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
fn label<const N: usize>(s: &str) -> [u16; N] {
    let mut out = [0; N];
    for (to, from) in out[..N - 1].iter_mut().zip(s.encode_utf16()) {
        *to = from
    }
    out
}
pub struct Instance(HANDLE);
impl Drop for Instance {
    fn drop(&mut self) {
        unsafe {
            CloseHandle(self.0);
        }
    }
}
pub fn start() -> Option<Instance> {
    unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let guard = CreateMutexW(null(), 0, w!("Local\\DeyeMonitor.Single"));
        let found = GetLastError() == ERROR_ALREADY_EXISTS;
        if guard.is_null() {
            return None;
        }
        let guard = Instance(guard);
        if found {
            let target = FindWindowW(CLASS, null());
            if !target.is_null() {
                PostMessageW(
                    target,
                    ACTION,
                    match std::env::args().nth(1).as_deref() {
                        Some("--exit") => 9,
                        Some("--stats") => 1,
                        _ => 2,
                    },
                    0,
                );
            }
            return None;
        }
        if std::env::args().nth(1).as_deref() == Some("--exit") {
            return None;
        }
        Some(guard)
    }
}
fn startup(enable: bool) -> bool {
    unsafe {
        if enable {
            let Ok(path) = std::env::current_exe() else {
                return false;
            };
            let data = wide(&format!("\"{}\"", path.display()));
            RegSetKeyValueW(
                HKEY_CURRENT_USER,
                RUN,
                w!("DeyeMonitor"),
                REG_SZ,
                data.as_ptr().cast(),
                (data.len() * 2) as _,
            ) == 0
        } else {
            matches!(
                RegDeleteKeyValueW(HKEY_CURRENT_USER, RUN, w!("DeyeMonitor")),
                0 | ERROR_FILE_NOT_FOUND
            )
        }
    }
}
fn dark() -> bool {
    unsafe {
        let mut light = 0u32;
        let mut n = 4;
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"),
            w!("SystemUsesLightTheme"),
            RRF_RT_REG_DWORD,
            null_mut(),
            (&mut light as *mut u32).cast(),
            &mut n,
        );
        light == 0
    }
}
unsafe extern "system" fn proc(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        match msg {
            WM_MOUSEACTIVATE => MA_NOACTIVATE as _,
            WM_LBUTTONUP | WM_RBUTTONUP | CALLBACK => {
                let m = if msg == CALLBACK { l as u32 } else { msg };
                if matches!(m, WM_LBUTTONUP | WM_RBUTTONUP) {
                    PostMessageW(hwnd, ACTION, if m == WM_LBUTTONUP { 1 } else { 0 }, 0);
                }
                0
            }
            WM_DISPLAYCHANGE | WM_DPICHANGED | WM_POWERBROADCAST | WM_SETTINGCHANGE
            | WM_THEMECHANGED => {
                PostMessageW(
                    hwnd,
                    WAKE,
                    if msg == WM_POWERBROADCAST && matches!(w, 7 | 18) {
                        2
                    } else {
                        1
                    },
                    0,
                );
                1
            }
            WM_CLOSE | WM_DESTROY if hwnd != HWND_APP.load(Ordering::Relaxed) => {
                if msg == WM_CLOSE {
                    DestroyWindow(hwnd);
                }
                Windows::wake();
                0
            }
            WM_CLOSE => {
                PostMessageW(hwnd, ACTION, 9, 0);
                0
            }
            WM_DESTROY => {
                PostQuitMessage(0);
                0
            }
            _ => DefWindowProcW(hwnd, msg, w, l),
        }
    }
}
fn menu(hwnd: HWND, c: &Config) -> usize {
    unsafe {
        let root = CreatePopupMenu();
        let profiles = CreatePopupMenu();
        let items = CreatePopupMenu();
        let add = |m, id, s: &str, checked| {
            AppendMenuW(
                m,
                if checked { MF_CHECKED } else { MF_STRING },
                id,
                wide(s).as_ptr(),
            );
        };
        let t = |ru: &'static str, en: &'static str| if c.english { en } else { ru };
        add(root, 1, t("Статистика", "Statistics"), false);
        add(root, 2, t("Настройки", "Settings"), false);
        for (n, p) in c.profiles.iter().enumerate() {
            add(profiles, 100 + n, &p.name.replace('&', "&&"), c.active == n)
        }
        for i in &c.profile().items {
            add(items, 200 + i.id, style::title(i.id, c.english), i.enabled)
        }
        AppendMenuW(
            root,
            MF_POPUP,
            profiles as _,
            wide(t("Профили", "Profiles")).as_ptr(),
        );
        AppendMenuW(
            root,
            MF_POPUP,
            items as _,
            wide(t("Показатели", "Metrics")).as_ptr(),
        );
        AppendMenuW(root, MF_SEPARATOR, 0, null());
        add(root, 5, t("Обновить", "Refresh"), false);
        add(root, 6, t("Переподключиться", "Reconnect"), false);
        add(root, 7, t("Автозапуск", "Start at login"), c.autostart);
        add(
            root,
            8,
            if c.hidden {
                t("Показать виджет", "Show widget")
            } else {
                t("Скрыть виджет", "Hide widget")
            },
            false,
        );
        AppendMenuW(root, MF_SEPARATOR, 0, null());
        add(root, 9, t("Выход", "Exit"), false);
        let mut point = POINT::default();
        GetCursorPos(&mut point);
        SetForegroundWindow(hwnd);
        let selected = TrackPopupMenu(
            root,
            TPM_RETURNCMD | TPM_RIGHTBUTTON | TPM_BOTTOMALIGN,
            point.x,
            point.y,
            0,
            hwnd,
            null(),
        );
        PostMessageW(hwnd, WM_NULL, 0, 0);
        DestroyMenu(root);
        selected as usize
    }
}
fn notify(event: Event, en: bool) -> &'static str {
    let (a, b) = match event {
        Event::GridOff => ("Городская сеть отключена", "Grid lost"),
        Event::GridOn => ("Сеть восстановлена", "Grid restored"),
        Event::Full => ("Достигнут целевой заряд", "Target charge reached"),
        Event::Low => ("Низкий заряд батареи", "Low battery"),
        Event::Lost => ("Нет связи с логгером", "Logger offline"),
        Event::Restored => ("Связь восстановлена", "Connection restored"),
    };
    if en { b } else { a }
}
struct Tray {
    icon: NOTIFYICONDATAW,
    active: bool,
    until: Instant,
}
impl Tray {
    fn update(&mut self, needed: bool, tip: &str, events: Vec<Event>, c: &Config) {
        unsafe {
            if needed || !events.is_empty() || self.until > Instant::now() {
                self.icon.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
                let tip = label(tip);
                if !self.active || self.icon.szTip != tip {
                    self.icon.szTip = tip;
                    self.active = Shell_NotifyIconW(
                        if self.active { NIM_MODIFY } else { NIM_ADD },
                        &self.icon,
                    ) != 0;
                }
                for event in events {
                    self.icon.uFlags = NIF_INFO;
                    self.icon.dwInfoFlags = NIIF_INFO;
                    self.icon.szInfoTitle = label(if c.connection.demo {
                        "DeyeMonitor · DEMO"
                    } else {
                        "DeyeMonitor"
                    });
                    self.icon.szInfo = label(notify(event, c.english));
                    Shell_NotifyIconW(NIM_MODIFY, &self.icon);
                    self.until = Instant::now() + Duration::from_secs(12);
                }
            } else if self.active {
                Shell_NotifyIconW(NIM_DELETE, &self.icon);
                self.active = false
            }
        }
    }
}
impl Platform for Windows {
    fn directory() -> PathBuf {
        let home = std::env::current_exe().unwrap();
        let parent = home.parent().unwrap();
        if parent.join("portable.txt").is_file() {
            parent.join("data")
        } else {
            PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_default()).join("DeyeMonitor")
        }
    }
    fn wake() {
        let hwnd = HWND_APP.load(Ordering::Relaxed);
        if !hwnd.is_null() {
            unsafe {
                PostMessageW(hwnd, WAKE, 0, 0);
            }
        }
    }
    fn preview_font(name: &str) -> Option<Vec<u8>> {
        paint::read_font(name)
    }
    fn run(shared: Shared) {
        unsafe {
            let module = GetModuleHandleW(null());
            let ico = LoadIconW(module, 1 as _);
            let class = WNDCLASSW {
                lpfnWndProc: Some(proc),
                hInstance: module,
                hIcon: ico,
                hCursor: LoadCursorW(null_mut(), IDC_HAND),
                lpszClassName: CLASS,
                ..Default::default()
            };
            RegisterClassW(&class);
            let hwnd = CreateWindowExW(
                WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_LAYERED | WS_EX_TOPMOST,
                CLASS,
                w!("DeyeMonitor"),
                WS_POPUP,
                0,
                0,
                1,
                1,
                null_mut(),
                null_mut(),
                module,
                null(),
            );
            if hwnd.is_null() {
                log("window creation failed");
                shared.lock().unwrap().close();
                return;
            }
            HWND_APP.store(hwnd, Ordering::Relaxed);
            let mut tray = Tray {
                icon: NOTIFYICONDATAW {
                    cbSize: size_of::<NOTIFYICONDATAW>() as _,
                    hWnd: hwnd,
                    uID: 1,
                    uCallbackMessage: CALLBACK,
                    hIcon: ico,
                    ..Default::default()
                },
                active: false,
                until: Instant::now(),
            };
            let created = RegisterWindowMessageW(w!("TaskbarCreated"));
            let mut saved = shared.lock().unwrap().config.clone();
            let mut autostart = saved.autostart;
            match std::env::args().nth(1).as_deref() {
                Some("--settings") => shared.lock().unwrap().open(1),
                Some("--stats") => shared.lock().unwrap().open(0),
                _ if saved.connection.ip.is_empty() && !saved.connection.demo => {
                    shared.lock().unwrap().open(2)
                }
                _ => {}
            }
            SetTimer(hwnd, 1, 1000, None);
            Self::wake();
            // UI Automation can call back into the child via WM_GETOBJECT.
            // Never wait for it on the thread pumping the taskbar messages.
            let (request, reader) = mpsc::sync_channel::<(usize, area::Area, usize)>(1);
            let (result, updates) = mpsc::channel();
            let geometry = thread::spawn(move || {
                let layout = area::Layout::new();
                while let Ok((id, b, child)) = reader.recv() {
                    let measured = layout.measure(id as HWND, b, child as HWND);
                    if result.send((id, b, measured)).is_err() {
                        break;
                    }
                    Windows::wake();
                }
            });
            let mut measured_for = None;
            let mut region = None;
            let mut last_bar = None;
            let mut next = Instant::now();
            let mut last = None;
            let mut visible = false;
            let mut surface = Surface::default();
            let mut target = hwnd;
            let mut last_good = Instant::now();
            let mut msg = MSG::default();
            while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
                if msg.message == created {
                    tray.active = false;
                    last_bar = None;
                } else if msg.message == ACTION {
                    let action = if msg.wParam == 0 {
                        let cfg = shared.lock().unwrap().config.clone();
                        menu(hwnd, &cfg)
                    } else {
                        msg.wParam
                    };
                    let mut state = shared.lock().unwrap();
                    let old = state.config.clone();
                    match action {
                        1 | 2 => state.open(action - 1),
                        5 | 6 => {
                            let _ = state.worker.send(if action == 5 {
                                Command::Refresh
                            } else {
                                Command::Reconnect
                            });
                        }
                        7 => state.config.autostart = !old.autostart,
                        8 => state.config.hidden = !old.hidden,
                        9 => break,
                        100..=163 if action - 100 < old.profiles.len() => {
                            state.config.active = action - 100
                        }
                        200..=218 => {
                            if let Some(item) = state
                                .config
                                .profile_mut()
                                .items
                                .iter_mut()
                                .find(|i| i.id == action - 200)
                            {
                                item.enabled = !item.enabled
                            }
                        }
                        _ => {}
                    }
                    state.changed(&old);
                    if state.config != old {
                        state.signal(Notice::Config)
                    }
                } else if msg.message != WM_TIMER && msg.message != WAKE {
                    TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                    continue;
                }
                if msg.message == WAKE && msg.wParam != 0 {
                    if msg.wParam == 2 {
                        let _ = shared.lock().unwrap().worker.send(Command::Reconnect);
                    }
                    last_bar = None;
                }
                let mut state = shared.lock().unwrap();
                let snap = state
                    .engine
                    .summary(state.now(), state.config.connection.interval);
                let c = state.config.clone();
                let events = std::mem::take(&mut state.events);
                let save = state
                    .dirty
                    .is_some_and(|at| at.elapsed() >= Duration::from_millis(400));
                if save {
                    state.dirty = None
                }
                drop(state);
                if save && saved != c {
                    match c.store(&Self::directory()) {
                        Ok(()) => saved = c.clone(),
                        Err(e) => log(&format!("save: {e}")),
                    }
                }
                if autostart != c.autostart {
                    if !startup(c.autostart) {
                        log("failed to update startup registration")
                    }
                    autostart = c.autostart;
                }
                let bar = area::bar(c.monitor);
                let bounds = area::bounds(bar);
                let selected = surface.choose(hwnd, bar);
                if selected != target {
                    if target == hwnd {
                        ShowWindow(hwnd, SW_HIDE);
                    }
                    target = selected;
                    last = None;
                    last_bar = None;
                    visible = false;
                }
                let fg = GetForegroundWindow();
                let key = (bar, bounds, fg);
                if measured_for != Some((bar, bounds)) {
                    region = None;
                    measured_for = Some((bar, bounds));
                    last_bar = None;
                }
                while let Ok((id, b, measured)) = updates.try_recv() {
                    if id != bar as usize || Some(b) != bounds {
                        continue;
                    }
                    if measured.is_some() {
                        region = measured;
                        last_good = Instant::now();
                    } else {
                        // Tolerate a single missing UIA snapshot during a shell animation.
                        if last_good.elapsed() > Duration::from_secs(7) {
                            region = None
                        }
                        next = Instant::now() + Duration::from_secs(1);
                    }
                }
                if (last_bar != Some(key) || Instant::now() >= next)
                    && let Some(b) = bounds
                    && request
                        .try_send((bar as usize, b, surface.child as usize))
                        .is_ok()
                {
                    last_bar = Some(key);
                    next = Instant::now() + Duration::from_secs(5);
                }
                let is_dark = match c.theme {
                    1 => false,
                    2 => true,
                    _ => dark(),
                };
                let cells = style::render(&c, &snap, is_dark);
                let tip = if cells.is_empty() {
                    "DeyeMonitor".into()
                } else {
                    format!(
                        "DeyeMonitor · {}",
                        cells
                            .iter()
                            .map(|x| x.parts.join(" ").trim().to_owned())
                            .collect::<Vec<_>>()
                            .join("  ")
                    )
                };
                let new = (
                    region,
                    cells,
                    c.active,
                    c.x,
                    c.y,
                    c.left,
                    c.hidden,
                    c.profile().clone(),
                );
                if last.as_ref() != Some(&new) {
                    let mut show = false;
                    if let Some(free) = region
                        && !c.hidden
                        && !new.1.is_empty()
                    {
                        show = paint::show(target, &c, &new.1, free);
                        if !show && target != hwnd {
                            surface.detach();
                            surface.retry = Some(Instant::now() + Duration::from_secs(15));
                            target = hwnd;
                            last_bar = None;
                            show = paint::show(hwnd, &c, &new.1, free);
                        }
                    }
                    if !show {
                        ShowWindow(target, SW_HIDE);
                    }
                    visible = show;
                    last = Some(new);
                }
                if visible {
                    let restore = if target == hwnd {
                        (IsWindowVisible(target) == 0 || covered_by_bar(target, bar))
                            && !raise_widget(target)
                    } else {
                        (IsWindowVisible(target) == 0 || !GetWindow(target, GW_HWNDPREV).is_null())
                            && SetWindowPos(
                                target,
                                HWND_TOP,
                                0,
                                0,
                                0,
                                0,
                                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW,
                            ) == 0
                    };
                    if restore {
                        visible = false;
                        last = None;
                    }
                }
                let had_icon = tray.active;
                tray.update(c.tray || !visible, &tip, events, &c);
                if had_icon != tray.active {
                    last_bar = None;
                }
            }
            drop(request);
            drop(updates);
            surface.detach();
            if geometry.is_finished() {
                let _ = geometry.join();
            }
            HWND_APP.store(null_mut(), Ordering::Relaxed);
            if tray.active {
                Shell_NotifyIconW(NIM_DELETE, &tray.icon);
            }
            DestroyWindow(hwnd);
            let mut state = shared.lock().unwrap();
            state.close();
            if state.config != saved {
                let _ = state.config.store(&Self::directory());
            }
        }
    }
}
