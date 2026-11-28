#![windows_subsystem = "windows"]
mod backup;
mod core;
mod diag;
mod focus;
mod pin;
mod store;
mod workers;

use serde_json::Value;
use tao::dpi::{LogicalSize, PhysicalPosition, PhysicalSize};
use tao::event::{Event, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoopBuilder};
use tao::platform::windows::WindowBuilderExtWindows;
use tao::window::{Window, WindowBuilder};
use tray_icon::menu::{Menu, MenuEvent, MenuItem};
use tray_icon::{Icon, TrayIconBuilder, TrayIconEvent};
use wry::{WebContext, WebView, WebViewBuilder};

#[derive(rust_embed::RustEmbed)]
#[folder = "web/export"]
struct Ui;

enum Ev {
    Ui(String),
    Open,
    Quit,
    Win(String),
    Toggle,
    I18n(std::collections::HashMap<String, String>),
    #[cfg(debug_assertions)]
    Eval(String),
}

fn lbl(map: &std::collections::HashMap<String, String>, s: &str) -> String {
    map.get(s).cloned().unwrap_or_else(|| s.to_string())
}

fn refresh_tray(
    v: &Value,
    labels: &std::collections::HashMap<String, String>,
    status_i: &MenuItem,
    toggle_i: &MenuItem,
    tray: &tray_icon::TrayIcon,
) {
    let running = v["running"].as_bool().unwrap_or(false);
    let logged = v["loggedIn"].as_bool().unwrap_or(false);
    let key = if !logged {
        if v["connecting"].as_bool().unwrap_or(false) { "Connectingâ€¦" } else { "Not signed in" }
    } else if !running {
        "Standby"
    } else {
        match v["pause"].as_str().unwrap_or("") {
            "focus" => "Steam is open â€” paused",
            "blocked" => "Game running â€” paused",
            "schedule" => "Outside schedule â€” paused",
            _ => "Farming hours",
        }
    };
    let text = lbl(labels, key);
    status_i.set_text(&text);
    toggle_i.set_text(lbl(labels, if running { "Stop" } else { "Start" }));
    toggle_i.set_enabled(logged);
    let _ = tray.set_tooltip(Some(format!("farmwhenIdontplay â€” {text}")));
}

/// Single-instance guard: returns false if another instance already runs (and pokes it to open).
fn single_instance() -> bool {
    use windows::core::w;
    use windows::Win32::Foundation::{GetLastError, ERROR_ALREADY_EXISTS};
    use windows::Win32::System::Threading::{CreateEventW, CreateMutexW, SetEvent};
    unsafe {
        let _ = CreateMutexW(None, true, w!("Local\\farmwhenIdontplay.mutex"));
        let dup = GetLastError() == ERROR_ALREADY_EXISTS;
        if let Ok(ev) = CreateEventW(None, false, false, w!("Local\\farmwhenIdontplay.show")) {
            if dup {
                let _ = SetEvent(ev);
            }
        }
        !dup
    }
}

/// Waits for "show" signals from a second launch and forwards them to the UI loop.
fn watch_show_signal(proxy: tao::event_loop::EventLoopProxy<Ev>) {
    use windows::core::w;
    use windows::Win32::System::Threading::{CreateEventW, WaitForSingleObject, INFINITE};
    std::thread::spawn(move || unsafe {
        if let Ok(ev) = CreateEventW(None, false, false, w!("Local\\farmwhenIdontplay.show")) {
            while WaitForSingleObject(ev, INFINITE).0 == 0 {
                let _ = proxy.send_event(Ev::Open);
            }
        }
    });
}

const ICON32: &[u8] = include_bytes!("../assets/icon32.rgba");

fn icon() -> Icon {
    Icon::from_rgba(ICON32.to_vec(), 32, 32).unwrap()
}

fn window_icon() -> tao::window::Icon {
    tao::window::Icon::from_rgba(ICON32.to_vec(), 32, 32).unwrap()
}

fn open_window(
    target: &tao::event_loop::EventLoopWindowTarget<Ev>,
    tx: &tokio::sync::mpsc::UnboundedSender<core::Cmd>,
    proxy: &tao::event_loop::EventLoopProxy<Ev>,
    mini: bool,
) -> (Window, WebView) {
    let cfg = store::Config::load();
    let mut wb = WindowBuilder::new()
        .with_title("farmwhenIdontplay")
        .with_window_icon(Some(window_icon()))
        .with_decorations(false)
        .with_undecorated_shadow(true);
    if mini {
        wb = wb
            .with_inner_size(LogicalSize::new(300.0, 128.0))
            .with_resizable(false)
            .with_always_on_top(true)
            .with_skip_taskbar(true);
        if let Some(m) = target.primary_monitor() {
            let (sz, sf) = (m.size(), m.scale_factor());
            wb = wb.with_position(PhysicalPosition::new(
                (sz.width as f64 - 330.0 * sf) as i32,
                (sz.height as f64 - 190.0 * sf) as i32,
            ));
        }
    } else {
        wb = wb.with_min_inner_size(LogicalSize::new(860.0, 560.0));
        if cfg.win_w >= 860 && cfg.win_h >= 560 && cfg.win_w < 8000 && cfg.win_h < 8000 {
            wb = wb.with_inner_size(PhysicalSize::new(cfg.win_w, cfg.win_h));
            if cfg.win_x > -4000 && cfg.win_x < 8000 && cfg.win_y > -4000 && cfg.win_y < 8000 {
                wb = wb.with_position(PhysicalPosition::new(cfg.win_x, cfg.win_y));
            }
            wb = wb.with_maximized(cfg.win_max);
        } else {
            wb = wb.with_inner_size(LogicalSize::new(1120.0, 720.0));
        }
    }
    let window = wb.build(target).unwrap();
    let tx = tx.clone();
    let proxy = proxy.clone();
    let mut ctx = WebContext::new(Some(store::dir().join("webview")));
    let wv = WebViewBuilder::new_with_web_context(&mut ctx)
        .with_custom_protocol("app".into(), |_id, req| {
            let mut path = req.uri().path().trim_start_matches('/').to_string();
            if path.is_empty() { path = "index.html".into(); }
            let file = Ui::get(&path).or_else(|| Ui::get(&format!("{path}.html")));
            match file {
                Some(f) => {
                    let ext = path.rsplit('.').next().unwrap_or("");
                    let mime = match ext {
                        "html" => "text/html; charset=utf-8", "js" => "text/javascript", "css" => "text/css",
                        "json" => "application/json", "svg" => "image/svg+xml", "woff2" => "font/woff2",
                        "png" => "image/png", "ico" => "image/x-icon", "txt" => "text/plain", _ => "application/octet-stream",
                    };
                    wry::http::Response::builder().header("Content-Type", mime).body(f.data).unwrap()
                }
                None => wry::http::Response::builder().status(404).body(std::borrow::Cow::Borrowed(&b""[..])).unwrap(),
            }
        })
        .with_url(if mini { "http://app.localhost/mini.html" } else { "http://app.localhost/index.html" })
        .with_ipc_handler(move |req| {
            let Ok(v) = serde_json::from_str::<Value>(req.body()) else { return };
            let s = |k: &str| v[k].as_str().unwrap_or("").to_string();
            let cmd = match v["c"].as_str().unwrap_or("") {
                "win" => {
                    let _ = proxy.send_event(Ev::Win(format!("{}{}", if mini { "m:" } else { "" }, s("a"))));
                    return;
                }
                "pin" => core::Cmd::Pin { op: s("op"), old: s("old"), pin: s("pin") },
                "unlock" => core::Cmd::Unlock(s("pin")),
                "backup" => core::Cmd::Backup(s("op")),
                "diag" => core::Cmd::Diag,
                "verify" => core::Cmd::Verify,
                "ready" => core::Cmd::Ready,
                "login" => core::Cmd::Login {
                    account: s("account"),
                    password: s("password"),
                    code: s("code"),
                    remember: v["remember"].as_bool().unwrap_or(false),
                },
                "logout" => core::Cmd::Logout,
                "addAccount" => core::Cmd::AddAccount,
                "switch" => core::Cmd::Switch(s("name")),
                "profile" => core::Cmd::Profile { op: s("op"), name: s("name") },
                "inventory" => core::Cmd::Inventory,
                "accountFarm" => core::Cmd::AccountFarm(s("name"), v["on"].as_bool().unwrap_or(true)),
                "removeAccount" => core::Cmd::RemoveAccount(s("name")),
                "i18n" => {
                    let map: std::collections::HashMap<String, String> = v["map"]
                        .as_object()
                        .map(|o| o.iter().filter_map(|(k, x)| Some((k.clone(), x.as_str()?.to_string()))).collect())
                        .unwrap_or_default();
                    let _ = proxy.send_event(Ev::I18n(map.clone()));
                    core::Cmd::I18n(s("lang"), map)
                }
                "qrStart" => core::Cmd::QrStart,
                "qrCancel" => core::Cmd::QrCancel,
                "start" => core::Cmd::Start(v["on"].as_bool().unwrap_or(false)),
                "settings" => core::Cmd::Settings(v["v"].clone()),
                "library" => core::Cmd::Library,
                "scanCards" => core::Cmd::ScanCards,
                "fetchFree" => core::Cmd::FetchFree,
                "activate" => core::Cmd::Activate(
                    v["ids"].as_array().map(|a| a.iter().filter_map(|x| x.as_u64()).map(|x| x as u32).collect()).unwrap_or_default(),
                ),
                "friends" => core::Cmd::AddFriends(
                    v["ids"].as_array().map(|a| a.iter().filter_map(|x| x.as_str()).map(String::from).collect()).unwrap_or_default(),
                ),
                _ => return,
            };
            let _ = tx.send(cmd);
        })
        .build(&window)
        .unwrap();
    (window, wv)
}

fn save_geom(w: &Window, tx: &tokio::sync::mpsc::UnboundedSender<core::Cmd>) {
    diag::log(&format!(
        "save_geom: minimized={} maximized={} pos={:?} size={:?}",
        w.is_minimized(),
        w.is_maximized(),
        w.outer_position().ok(),
        w.inner_size()
    ));
    if w.is_minimized() {
        return;
    }
    if w.is_maximized() {
        // keep the previous restored size, only remember the maximized flag
        let c = store::Config::load();
        let _ = tx.send(core::Cmd::Geom(c.win_x, c.win_y, c.win_w, c.win_h, true));
        return;
    }
    let (p, s) = (w.outer_position().unwrap_or_default(), w.inner_size());
    if s.width < 400 || s.height < 300 || p.x < -4000 || p.y < -4000 {
        return; // never persist a bogus size/position
    }
    let _ = tx.send(core::Cmd::Geom(p.x, p.y, s.width, s.height, false));
}

fn main() {
    if !single_instance() {
        return;
    }
    let event_loop = EventLoopBuilder::<Ev>::with_user_event().build();
    let proxy = event_loop.create_proxy();

    let (tx, rx) = tokio::sync::mpsc::unbounded_channel::<core::Cmd>();
    {
        let p = proxy.clone();
        std::thread::Builder::new()
            .name("core".into())
            .stack_size(1 << 20)
            .spawn(move || {
                core::run(rx, Box::new(move |v| {
                    let _ = p.send_event(Ev::Ui(v.to_string()));
                }))
            })
            .unwrap();
    }

    let menu = Menu::new();
    let saved = store::Config::load().i18n;
    let status_i = MenuItem::new(lbl(&saved, "Connectingâ€¦"), false, None);
    let toggle_i = MenuItem::new(lbl(&saved, "Start"), true, None);
    let open_i = MenuItem::new(lbl(&saved, "Open"), true, None);
    let quit_i = MenuItem::new(lbl(&saved, "Quit"), true, None);
    let _ = menu.append_items(&[&status_i, &toggle_i, &open_i, &quit_i]);
    let (open_id, quit_id, toggle_id) = (open_i.id().clone(), quit_i.id().clone(), toggle_i.id().clone());
    let tray = TrayIconBuilder::new()
        .with_menu(Box::new(menu))
        .with_menu_on_left_click(false)
        .with_tooltip("farmwhenIdontplay")
        .with_icon(icon())
        .build()
        .unwrap();
    {
        let p = proxy.clone();
        MenuEvent::set_event_handler(Some(std::sync::Arc::new(move |e: MenuEvent| {
            if e.id == open_id {
                let _ = p.send_event(Ev::Open);
            } else if e.id == toggle_id {
                let _ = p.send_event(Ev::Toggle);
            } else if e.id == quit_id {
                let _ = p.send_event(Ev::Quit);
            }
        })));
        let p = proxy.clone();
        TrayIconEvent::set_event_handler(Some(move |e: TrayIconEvent| {
            if let TrayIconEvent::DoubleClick { .. } | TrayIconEvent::Click { button: tray_icon::MouseButton::Left, button_state: tray_icon::MouseButtonState::Up, .. } = e {
                let _ = p.send_event(Ev::Open);
            }
        }));
    }

    // Global hotkey Ctrl+Alt+F toggles start/stop (ignored when disabled in settings).
    let _hk_manager = {
        use global_hotkey::hotkey::{Code, HotKey, Modifiers};
        use global_hotkey::{GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState};
        let m = GlobalHotKeyManager::new().ok();
        if let Some(m) = &m {
            let _ = m.register(HotKey::new(Some(Modifiers::CONTROL | Modifiers::ALT), Code::KeyF));
        }
        let p = proxy.clone();
        GlobalHotKeyEvent::set_event_handler(Some(move |e: GlobalHotKeyEvent| {
            if e.state == HotKeyState::Pressed && !store::Config::load().hotkey_off {
                let _ = p.send_event(Ev::Toggle);
            }
        }));
        m
    };
    watch_show_signal(proxy.clone());
    // Debug-only test hook: when FWIDP_EVAL is set, JS dropped into "<FWIDP_EVAL>.in" is run in the real
    // WebView and the JSON result is written to "<FWIDP_EVAL>.out". Not compiled into release builds.
    #[cfg(debug_assertions)]
    if let Ok(base) = std::env::var("FWIDP_EVAL") {
        let p = proxy.clone();
        std::thread::spawn(move || loop {
            let inp = format!("{base}.in");
            if let Ok(js) = std::fs::read_to_string(&inp) {
                let _ = std::fs::remove_file(&inp);
                let _ = p.send_event(Ev::Eval(js));
            }
            std::thread::sleep(std::time::Duration::from_millis(80));
        });
    }
    let mut running = false;
    let mut last_state: Option<Value> = None;
    let mut labels: std::collections::HashMap<String, String> = store::Config::load().i18n;
    let mut win: Option<(Window, WebView)> = None;
    let mut mini: Option<(Window, WebView)> = None;
    let started_hidden = std::env::args().any(|a| a == "--tray");
    let mut first = !started_hidden;

    event_loop.run(move |event, target, flow| {
        *flow = ControlFlow::Wait;
        if first {
            first = false;
            win = Some(open_window(target, &tx, &proxy, false));
        }
        match event {
            Event::UserEvent(Ev::Open) => match &win {
                Some((w, _)) => {
                    w.set_minimized(false);
                    w.set_focus();
                }
                None => win = Some(open_window(target, &tx, &proxy, false)),
            },
            Event::UserEvent(Ev::Win(a)) if a.starts_with("m:") => match &a[2..] {
                "drag" => {
                    if let Some((w, _)) = &mini {
                        let _ = w.drag_window();
                    }
                }
                "miniclose" => mini = None,
                "open" => match &win {
                    Some((w, _)) => {
                        w.set_minimized(false);
                        w.set_focus();
                    }
                    None => win = Some(open_window(target, &tx, &proxy, false)),
                },
                _ => {}
            },
            Event::UserEvent(Ev::Win(a)) if a == "mini" => {
                if mini.is_none() {
                    mini = Some(open_window(target, &tx, &proxy, true));
                }
            }
            Event::UserEvent(Ev::Win(a)) => {
                let mut close = false;
                if let Some((w, _)) = &win {
                    match a.as_str() {
                        "min" => w.set_minimized(true),
                        "max" => w.set_maximized(!w.is_maximized()),
                        "drag" => {
                            let _ = w.drag_window();
                        }
                        "close" => close = true,
                        "miniclose" => mini = None,
                        "quit" => *flow = ControlFlow::Exit,
                        _ => {}
                    }
                }
                if close {
                    if let Some((w, _)) = &win {
                        save_geom(w, &tx);
                    }
                    win = None;
                    if store::Config::load().exit_on_close {
                        *flow = ControlFlow::Exit;
                    }
                }
            }
            Event::WindowEvent { event: WindowEvent::Resized(sz), window_id, .. } if win.as_ref().map(|(w, _)| w.id() == window_id).unwrap_or(false) => {
                if let Some((w, wv)) = &win {
                    // Undecorated windows are not clamped by the OS: enforce the minimum size ourselves.
                    let sf = w.scale_factor();
                    let (min_w, min_h) = ((860.0 * sf) as u32, (560.0 * sf) as u32);
                    if sz.width > 0 && sz.height > 0 && !w.is_maximized() && !w.is_minimized() && (sz.width < min_w || sz.height < min_h) {
                        w.set_inner_size(PhysicalSize::new(sz.width.max(min_w), sz.height.max(min_h)));
                    }
                    let _ = wv.evaluate_script(&format!(
                        "window.onCore&&window.onCore({{t:'win',max:{}}})",
                        w.is_maximized()
                    ));
                }
            }
            Event::UserEvent(Ev::Quit) => *flow = ControlFlow::Exit,
            #[cfg(debug_assertions)]
            Event::UserEvent(Ev::Eval(js)) => {
                let out = format!("{}.out", std::env::var("FWIDP_EVAL").unwrap_or_default());
                let (target, code) = match js.strip_prefix("mini:") {
                    Some(c) => (mini.as_ref().map(|(_, wv)| wv), c.to_string()),
                    None => (win.as_ref().map(|(_, wv)| wv), js.clone()),
                };
                if js == "!targets" {
                    let t = format!("{{\"main\":{},\"mini\":{}}}", win.is_some(), mini.is_some());
                    let _ = std::fs::write(&out, t);
                } else if let Some(wv) = target {
                    let o = out.clone();
                    let _ = wv.evaluate_script_with_callback(&code, move |r| {
                        let _ = std::fs::write(&o, r);
                    });
                } else {
                    let _ = std::fs::write(&out, "\"NO_WINDOW\"");
                }
            }
            Event::UserEvent(Ev::Toggle) => {
                let _ = tx.send(core::Cmd::Start(!running));
            }
            Event::UserEvent(Ev::I18n(map)) => {
                labels = map;
                open_i.set_text(lbl(&labels, "Open"));
                quit_i.set_text(lbl(&labels, "Quit"));
                if let Some(v) = last_state.clone() {
                    refresh_tray(&v, &labels, &status_i, &toggle_i, &tray);
                } else {
                    toggle_i.set_text(lbl(&labels, "Start"));
                }
            }
            Event::UserEvent(Ev::Ui(json)) => {
                if json.contains("\"t\":\"state\"") {
                    if let Ok(v) = serde_json::from_str::<Value>(&json) {
                        running = v["running"].as_bool().unwrap_or(false);
                        refresh_tray(&v, &labels, &status_i, &toggle_i, &tray);
                        last_state = Some(v);
                    }
                }
                if let Some((_, wv)) = &win {
                    let _ = wv.evaluate_script(&format!("window.onCore&&window.onCore({json})"));
                }
                if let Some((_, wv)) = &mini {
                    let _ = wv.evaluate_script(&format!("window.onCore&&window.onCore({json})"));
                }
            }
            // Closing the window destroys the WebView so the WebView2 processes exit (min RAM).
            Event::WindowEvent { event: WindowEvent::CloseRequested, window_id, .. } if mini.as_ref().map(|(w, _)| w.id() == window_id).unwrap_or(false) => {
                mini = None;
            }
            Event::WindowEvent { event: WindowEvent::CloseRequested, .. } => {
                if let Some((w, _)) = &win {
                    save_geom(w, &tx);
                }
                win = None;
                if store::Config::load().exit_on_close {
                    *flow = ControlFlow::Exit;
                }
            }
            _ => {}
        }
    });
}
