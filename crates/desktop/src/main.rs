#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]
//! The window. It shows what the engine found and sends back what to do.
use anyhow::{Result, ensure};
use engine::{Fault, Lang, Places, Residue, Vault, connect, fault, places, scan};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};
use tao::{
    dpi::LogicalSize,
    event::{Event, WindowEvent},
    event_loop::{ControlFlow, EventLoopBuilder},
    window::WindowBuilder,
};
use wry::{WebContext, WebViewBuilder};

const BACKGROUND: (u8, u8, u8, u8) = (0x15, 0x12, 0x1e, 0xff);

#[derive(Deserialize)]
struct Message {
    id: u32,
    op: String,
    #[serde(default)]
    args: Value,
}
enum Ui {
    Command(Message),
    Answer(u32, Result<Value>, bool),
    Progress(Value),
}
/// What the last scan found. The page sends only IDs, never paths.
#[derive(Default)]
struct Seen(Mutex<Vec<Residue>>);

struct Desk {
    places: Places,
    seen: Seen,
    stop: AtomicBool,
}
fn ids(a: &Value) -> Vec<String> {
    a["ids"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|v| v.as_str().map(String::from))
        .collect()
}
fn settings(p: &Places) -> PathBuf {
    p.own().join("settings.json")
}
fn language(p: &Places) -> Lang {
    fs::read(settings(p))
        .ok()
        .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
        .and_then(|v| Lang::parse(v["lang"].as_str()?))
        .unwrap_or_else(Lang::detect)
}
/// Shows a file or folder in the file manager.
fn reveal(p: &Path) -> Result<()> {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let mut arg = std::ffi::OsString::from("/select,\"");
        arg.push(p);
        arg.push("\"");
        Command::new("explorer.exe").raw_arg(arg).spawn()?;
    }
    #[cfg(not(windows))]
    {
        let dir = if p.is_dir() {
            p
        } else {
            p.parent().ok_or(Fault("missing"))?
        };
        let mut child = Command::new("xdg-open").arg(dir).spawn()?;
        std::thread::spawn(move || child.wait());
    }
    Ok(())
}
impl Desk {
    fn held(&self) -> Value {
        json!(Vault::list(&self.places))
    }
    fn dispatch(&self, op: &str, a: &Value, tick: &(dyn Fn(Value) + Sync)) -> Result<Value> {
        Ok(match op {
            "scan" => {
                let mut search: Vec<PathBuf> =
                    serde_json::from_value(a["search"].clone()).unwrap_or_default();
                if a["everywhere"] == true {
                    search.extend(scan::drives())
                }
                let progress = scan::Progress::default();
                let done = AtomicBool::new(false);
                let result = std::thread::scope(|s| {
                    s.spawn(|| {
                        while !done.load(Ordering::Relaxed) {
                            std::thread::sleep(Duration::from_millis(120));
                            let n = |v: &std::sync::atomic::AtomicU64| v.load(Ordering::Relaxed);
                            tick(json!({"files": n(&progress.files), "bytes": n(&progress.bytes), "folders": n(&progress.folders)}));
                        }
                    });
                    let r = scan::run(
                        &self.places,
                        &scan::Options { search },
                        &self.stop,
                        &progress,
                    );
                    done.store(true, Ordering::Relaxed);
                    r
                })?;
                if let Ok(mut seen) = self.seen.0.lock() {
                    seen.clone_from(&result.residues)
                }
                json!({"scan": result, "held": self.held()})
            }
            "clean" => {
                let want = ids(a);
                let chosen: Vec<_> = self
                    .seen
                    .0
                    .lock()
                    .map_err(|_| Fault("internal"))?
                    .iter()
                    .filter(|r| want.contains(&r.id))
                    .cloned()
                    .collect();
                ensure!(chosen.len() == want.len(), Fault("missing"));
                let done = engine::clean(&self.places, &chosen, "person")?;
                json!({"done": done, "held": self.held()})
            }
            "restore" | "purge" => {
                let vault = Vault::open(&self.places)?;
                let done: Vec<_> = ids(a)
                    .iter()
                    .map(|i| {
                        let r = if op == "purge" {
                            vault.purge(i)
                        } else {
                            vault.restore(i)
                        };
                        match r {
                            Ok(h) => json!({"id": i, "bytes": h.residue.bytes}),
                            Err(e) => json!({"id": i, "error": fault(&e)}),
                        }
                    })
                    .collect();
                json!({"done": done, "held": self.held()})
            }
            "open" => {
                let seen = self.seen.0.lock().map_err(|_| Fault("internal"))?;
                let id = a["id"].as_str().unwrap_or_default();
                let r = seen.iter().find(|r| r.id == id).ok_or(Fault("missing"))?;
                let path = match a["part"].as_u64() {
                    Some(i) => r.parts.get(i as usize).map(|p| p.path.clone()),
                    None => r.project.clone(),
                }
                .filter(|p| p.exists())
                .ok_or(Fault("missing"))?;
                drop(seen);
                reveal(&path)?;
                Value::Null
            }
            "choose" => json!(rfd::FileDialog::new().pick_folder()),
            "language" => {
                let lang = a["lang"]
                    .as_str()
                    .and_then(Lang::parse)
                    .ok_or(Fault("arguments"))?;
                engine::quarantine::private(&self.places.own())?;
                engine::quarantine::write(
                    &settings(&self.places),
                    json!({"lang": lang.code()}).to_string().as_bytes(),
                )?;
                Value::Null
            }
            _ => return Err(Fault("arguments").into()),
        })
    }
}
fn page(places: &Places) -> Result<String> {
    let state = json!({
        "lang": language(places).code(),
        "home": places.home,
        "separator": std::path::MAIN_SEPARATOR_STR,
        "version": env!("CARGO_PKG_VERSION"),
        "agents": engine::agents::AGENTS,
        "clients": connect::clients(&connect::cli()),
    });
    let mut html = include_str!("../ui/index.html")
        .replace("/*STYLE*/", include_str!("../ui/style.css"))
        .replace("/*FONT*/", &base64(include_bytes!("../ui/geologica.woff2")))
        .replace("/*STRINGS*/", engine::text::STRINGS)
        .replace("/*STATE*/", &state.to_string().replace('<', "\\u003c"))
        .replace("/*SCRIPT*/", include_str!("../ui/app.js"));
    if testing() {
        html = html.replace("/*TEST*/", include_str!("../ui/smoke.js"));
    }
    Ok(html)
}
fn base64(data: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut s = String::with_capacity(data.len() * 4 / 3 + 4);
    for c in data.chunks(3) {
        let n = u32::from(c[0]) << 16
            | u32::from(*c.get(1).unwrap_or(&0)) << 8
            | u32::from(*c.get(2).unwrap_or(&0));
        for i in 0..4 {
            s.push(if i <= c.len() {
                T[(n >> (18 - 6 * i) & 63) as usize] as char
            } else {
                '='
            });
        }
    }
    s
}
/// The interface test runs only in debug builds and only on a synthetic profile.
fn testing() -> bool {
    cfg!(debug_assertions)
        && std::env::var_os("AGENTSWEEP_UI_TEST").is_some()
        && std::env::var_os("AGENTSWEEP_HOME").is_some()
}
fn run() -> Result<()> {
    let places = places()?;
    engine::quarantine::private(&places.own())?;
    // Settles what an interrupted run left, unless another window is at work.
    drop(Vault::open(&places));
    let html = page(&places)?;
    let event_loop = EventLoopBuilder::<Ui>::with_user_event().build();
    // After the event loop, which starts GTK.
    let mut context = WebContext::new(Some(places.own().join("webview")));
    let mut size = LogicalSize::new(1240., 820.);
    if let Some(m) = event_loop.primary_monitor() {
        let a = m.size().to_logical::<f64>(m.scale_factor());
        size.width = f64::min(size.width, (a.width - 40.).max(560.));
        size.height = f64::min(size.height, (a.height - 100.).max(440.));
    }
    let builder = WindowBuilder::new()
        .with_title("AgentSweep")
        .with_background_color(BACKGROUND)
        .with_theme(Some(tao::window::Theme::Dark))
        .with_inner_size(size)
        .with_min_inner_size(LogicalSize::new(560., 440.));
    #[cfg(windows)]
    let builder = {
        use tao::platform::windows::{IconExtWindows, WindowBuilderExtWindows};
        let icon = tao::window::Icon::from_resource(1, None).ok();
        builder
            .with_window_icon(icon.clone())
            .with_taskbar_icon(icon)
            .with_visible(!testing())
    };
    let window = builder.build(&event_loop)?;
    let proxy = event_loop.create_proxy();
    // Only the embedded page. Nothing in it links or connects anywhere.
    let first = std::cell::Cell::new(true);
    let view = WebViewBuilder::new_with_web_context(&mut context)
        .with_html(html)
        .with_background_color(BACKGROUND)
        .with_incognito(true)
        .with_devtools(false)
        .with_navigation_handler(move |url| {
            first.replace(false) && (url.starts_with("data:text/html;") || url == "about:blank")
        })
        .with_new_window_req_handler(|_, _| wry::NewWindowResponse::Deny)
        .with_ipc_handler(move |req| {
            if let Ok(m) = serde_json::from_str(req.body()) {
                let _ = proxy.send_event(Ui::Command(m));
            }
        });
    #[cfg(windows)]
    let view = {
        use wry::WebViewBuilderExtWindows;
        view.with_browser_accelerator_keys(false)
            .with_additional_browser_args("--disable-background-networking --disable-sync --disable-extensions --disable-features=msEdgeSidebarV2,msEdgeShoppingAssistant,msEdgeTranslate --disable-component-update --no-first-run")
            .build(&window)?
    };
    #[cfg(target_os = "linux")]
    let view = {
        use tao::platform::unix::WindowExtUnix;
        use wry::WebViewBuilderExtUnix;
        view.build_gtk(window.default_vbox().ok_or(Fault("internal"))?)?
    };
    #[cfg(not(any(windows, target_os = "linux")))]
    let view = view.build(&window)?;

    let out = event_loop.create_proxy();
    let desk = Arc::new(Desk {
        places,
        seen: Seen::default(),
        stop: AtomicBool::new(false),
    });
    let (mut active, mut closing) = (false, false);
    event_loop.run(move |event, _, flow| {
        let _keep = (&window, &context);
        *flow = ControlFlow::Wait;
        match event {
            Event::WindowEvent {
                event: WindowEvent::CloseRequested,
                ..
            } => {
                desk.stop.store(true, Ordering::Relaxed);
                if active {
                    closing = true
                } else {
                    *flow = ControlFlow::Exit
                }
            }
            Event::UserEvent(Ui::Command(m)) => {
                if m.op == "test" && testing() {
                    println!("UI_TEST {}", m.args);
                    *flow = ControlFlow::Exit;
                    return;
                }
                if m.op == "stop" {
                    desk.stop.store(true, Ordering::Relaxed);
                    return;
                }
                let job = matches!(m.op.as_str(), "scan" | "clean" | "restore" | "purge");
                if active && job {
                    let _ = out.send_event(Ui::Answer(m.id, Err(Fault("busy").into()), false));
                    return;
                }
                if job {
                    active = true;
                    desk.stop.store(false, Ordering::Relaxed);
                }
                let (desk, out) = (desk.clone(), out.clone());
                std::thread::spawn(move || {
                    let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                        let sender = Mutex::new(out.clone());
                        desk.dispatch(&m.op, &m.args, &|v| {
                            if let Ok(s) = sender.lock() {
                                let _ = s.send_event(Ui::Progress(v));
                            }
                        })
                    }))
                    .unwrap_or_else(|_| Err(Fault("internal").into()));
                    let _ = out.send_event(Ui::Answer(m.id, r, job));
                });
            }
            Event::UserEvent(Ui::Answer(id, r, job)) => {
                if job {
                    active = false
                }
                if closing && !active {
                    *flow = ControlFlow::Exit;
                    return;
                }
                let v = match r {
                    Ok(data) => json!({"id": id, "data": data}),
                    Err(e) => json!({"id": id, "error": fault(&e)}),
                };
                let _ = view.evaluate_script(&format!("app.answer({v})"));
            }
            Event::UserEvent(Ui::Progress(v)) => {
                let _ = view.evaluate_script(&format!("app.progress({v})"));
            }
            _ => (),
        }
    });
}
fn main() {
    #[cfg(target_os = "linux")]
    if Path::new("/proc/driver/nvidia").exists()
        && std::env::var_os("WEBKIT_DISABLE_DMABUF_RENDERER").is_none()
    {
        // WebKitGTK opens an empty window with this driver otherwise.
        // SAFETY: no other thread exists yet.
        unsafe { std::env::set_var("WEBKIT_DISABLE_DMABUF_RENDERER", "1") };
    }
    if let Err(e) = run() {
        eprintln!("{e:?}");
        if testing() {
            std::process::exit(1)
        }
        let l = Lang::detect();
        let known = e.downcast_ref::<Fault>().map(|f| l.error(f.0));
        rfd::MessageDialog::new()
            .set_title("AgentSweep")
            .set_description(known.unwrap_or_else(|| l.t("ui.webview")))
            .set_level(rfd::MessageLevel::Error)
            .show();
        std::process::exit(1)
    }
}
