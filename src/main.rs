#![windows_subsystem = "windows"]
use serde_json::json;
use std::path::PathBuf;
use tao::dpi::LogicalSize;
use tao::event::{Event, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoopBuilder, EventLoopProxy};
use tao::window::{Window, WindowBuilder};
use wry::dpi::{LogicalPosition, LogicalSize as LS};
use wry::WebViewBuilderExtWindows;
use wry::{Rect, WebContext, WebView, WebViewBuilder};

const ARGS: &str = "--ignore-gpu-blocklist --enable-gpu-rasterization --enable-zero-copy --disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection";
const BAR: f64 = 88.0;
const UI: &str = include_str!("ui.html");
const NEWTAB: &str = include_str!("newtab.html");

enum Ev {
    Ipc(String),
    Title(u32, String),
    Url(u32, String, bool),
}

struct Tab {
    id: u32,
    wv: WebView,
    title: String,
    url: String,
    loading: bool,
}

fn rect(x: f64, y: f64, w: f64, h: f64) -> Rect {
    Rect {
        position: LogicalPosition::new(x, y).into(),
        size: LS::new(w.max(1.0), h.max(1.0)).into(),
    }
}

fn enc(s: &str) -> String {
    s.bytes()
        .map(|b| {
            if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) {
                (b as char).to_string()
            } else {
                format!("%{:02X}", b)
            }
        })
        .collect()
}

fn norm(s: &str) -> String {
    let s = s.trim();
    if s.starts_with("http://") || s.starts_with("https://") || s.starts_with("file://") {
        return s.into();
    }
    if !s.contains(' ') && (s.contains('.') || s.starts_with("localhost")) {
        return format!("https://{s}");
    }
    format!("https://duckduckgo.com/?q={}", enc(s))
}

fn make_tab(
    win: &Window,
    ctx: &mut WebContext,
    id: u32,
    url: Option<&str>,
    p: &EventLoopProxy<Ev>,
    w: f64,
    h: f64,
) -> WebView {
    let (p1, p2, p3) = (p.clone(), p.clone(), p.clone());
    let b = WebViewBuilder::with_web_context(ctx)
        .with_additional_browser_args(ARGS)
        .with_bounds(rect(0.0, BAR, w, h - BAR))
        .with_new_window_req_handler(move |u| {
            let _ = p1.send_event(Ev::Ipc(format!("open:{u}")));
            false
        })
        .with_document_title_changed_handler(move |t| {
            let _ = p2.send_event(Ev::Title(id, t));
        })
        .with_on_page_load_handler(move |ev, u| {
            let started = matches!(ev, wry::PageLoadEvent::Started);
            let _ = p3.send_event(Ev::Url(id, u, started));
        });
    let b = match url {
        Some(u) => b.with_url(u),
        None => b.with_html(NEWTAB),
    };
    b.build_as_child(win).expect("webview")
}

fn layout(win: &Window, ui: &WebView, tabs: &[Tab]) {
    let s = win.inner_size().to_logical::<f64>(win.scale_factor());
    let _ = ui.set_bounds(rect(0.0, 0.0, s.width, BAR));
    for t in tabs {
        let _ = t.wv.set_bounds(rect(0.0, BAR, s.width, s.height - BAR));
    }
}

fn sync(win: &Window, ui: &WebView, tabs: &[Tab], active: usize, focus: bool) {
    for (i, t) in tabs.iter().enumerate() {
        let _ = t.wv.set_visible(i == active);
    }
    let list: Vec<_> = tabs
        .iter()
        .map(|t| json!({"id": t.id, "title": t.title, "url": t.url, "loading": t.loading}))
        .collect();
    let st = json!({"tabs": list, "active": tabs[active].id});
    let _ = ui.evaluate_script(&format!("setState({},{})", st, focus));
    win.set_title(&format!("{} - Astra", tabs[active].title));
}

fn main() {
    let el = EventLoopBuilder::<Ev>::with_user_event().build();
    let proxy = el.create_proxy();
    let win = WindowBuilder::new()
        .with_title("Astra")
        .with_inner_size(LogicalSize::new(1280.0, 800.0))
        .with_min_inner_size(LogicalSize::new(640.0, 420.0))
        .build(&el)
        .unwrap();
    let data = std::env::var("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|_| std::env::temp_dir())
        .join("Astra");
    let mut ctx = WebContext::new(Some(data));
    let sz = win.inner_size().to_logical::<f64>(win.scale_factor());
    let pu = proxy.clone();
    let ui = WebViewBuilder::with_web_context(&mut ctx)
        .with_additional_browser_args(ARGS)
        .with_bounds(rect(0.0, 0.0, sz.width, BAR))
        .with_html(UI)
        .with_ipc_handler(move |r| {
            let _ = pu.send_event(Ev::Ipc(r.body().clone()));
        })
        .build_as_child(&win)
        .unwrap();

    let mut nid = 1u32;
    let mut tabs: Vec<Tab> = vec![Tab {
        id: nid,
        wv: make_tab(&win, &mut ctx, nid, None, &proxy, sz.width, sz.height),
        title: "New Tab".into(),
        url: String::new(),
        loading: false,
    }];
    nid += 1;
    let mut active = 0usize;

    el.run(move |ev, _, cf| {
        *cf = ControlFlow::Wait;
        match ev {
            Event::WindowEvent { event: WindowEvent::CloseRequested, .. } => *cf = ControlFlow::Exit,
            Event::WindowEvent { event: WindowEvent::Resized(_), .. } => layout(&win, &ui, &tabs),
            Event::UserEvent(Ev::Title(id, t)) => {
                if let Some(x) = tabs.iter_mut().find(|x| x.id == id) {
                    x.title = if t.is_empty() { "New Tab".into() } else { t };
                    sync(&win, &ui, &tabs, active, false);
                }
            }
            Event::UserEvent(Ev::Url(id, u, loading)) => {
                if let Some(x) = tabs.iter_mut().find(|x| x.id == id) {
                    x.url = if u.starts_with("about:") || u.starts_with("data:") { String::new() } else { u };
                    x.loading = loading;
                    sync(&win, &ui, &tabs, active, false);
                }
            }
            Event::UserEvent(Ev::Ipc(m)) => {
                let (cmd, arg) = m.split_once(':').unwrap_or((m.as_str(), ""));
                let s = win.inner_size().to_logical::<f64>(win.scale_factor());
                match cmd {
                    "new" | "open" => {
                        let u = if cmd == "open" { Some(arg) } else { None };
                        let wv = make_tab(&win, &mut ctx, nid, u, &proxy, s.width, s.height);
                        tabs.push(Tab { id: nid, wv, title: "New Tab".into(), url: String::new(), loading: false });
                        nid += 1;
                        active = tabs.len() - 1;
                        layout(&win, &ui, &tabs);
                        sync(&win, &ui, &tabs, active, cmd == "new");
                    }
                    "go" => {
                        let _ = tabs[active].wv.load_url(&norm(arg));
                        let _ = tabs[active].wv.focus();
                    }
                    "back" => { let _ = tabs[active].wv.evaluate_script("history.back()"); }
                    "fwd" => { let _ = tabs[active].wv.evaluate_script("history.forward()"); }
                    "reload" => { let _ = tabs[active].wv.evaluate_script("location.reload()"); }
                    "home" => { let _ = tabs[active].wv.load_html(NEWTAB); }
                    "switch" => {
                        if let Some(i) = tabs.iter().position(|t| t.id.to_string() == arg) {
                            active = i;
                            sync(&win, &ui, &tabs, active, false);
                            let _ = tabs[active].wv.focus();
                        }
                    }
                    "close" => {
                        if let Some(i) = tabs.iter().position(|t| t.id.to_string() == arg) {
                            tabs.remove(i);
                            if tabs.is_empty() {
                                *cf = ControlFlow::Exit;
                                return;
                            }
                            if i < active || active >= tabs.len() {
                                active = active.saturating_sub(1).min(tabs.len() - 1);
                            }
                            sync(&win, &ui, &tabs, active, false);
                        }
                    }
                    "ready" => sync(&win, &ui, &tabs, active, true),
                    _ => {}
                }
            }
            _ => {}
        }
    });
}
