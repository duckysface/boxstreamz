//! Fenêtre principale « store » : liste des apps, ajout, lancement, désinstallation.
use std::{borrow::Cow, fs, process::Command, thread, time::UNIX_EPOCH};

use serde_json::{Value, json};
use tao::{
    dpi::LogicalSize,
    event::{Event, WindowEvent},
    event_loop::{ControlFlow, EventLoopBuilder, EventLoopProxy},
    window::{Window, WindowBuilder},
};
use wry::{
    WebContext, WebView, WebViewBuilder,
    http::{Request, Response, header::CONTENT_TYPE},
};

use crate::{
    config::{self, AppEntry, Store},
    filters,
    install::{self, Stats},
};

enum Ev {
    Ipc(String),
    /// Message JS à pousser tel quel vers la page.
    Push(Value),
}

const HTML: &str = include_str!("../assets/store.html");
const LOGO: &str = include_str!("../assets/logo.svg");
const FONTS: &[(&str, &[u8])] = &[
    ("/fonts/inter-latin.woff2", include_bytes!("../assets/fonts/inter-latin.woff2")),
    ("/fonts/inter-latin-ext.woff2", include_bytes!("../assets/fonts/inter-latin-ext.woff2")),
    ("/fonts/jetbrains-mono-latin.woff2", include_bytes!("../assets/fonts/jetbrains-mono-latin.woff2")),
    ("/fonts/jetbrains-mono-latin-ext.woff2", include_bytes!("../assets/fonts/jetbrains-mono-latin-ext.woff2")),
];

fn safe_id(id: &str) -> bool {
    !id.is_empty() && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
}

fn respond(status: u16, mime: &str, body: Cow<'static, [u8]>) -> Response<Cow<'static, [u8]>> {
    Response::builder()
        .status(status)
        .header(CONTENT_TYPE, mime)
        .header("Cache-Control", "no-store")
        .body(body)
        .unwrap()
}

fn serve(req: Request<Vec<u8>>) -> Response<Cow<'static, [u8]>> {
    let path = req.uri().path();
    match path {
        "/" | "/index.html" => respond(200, "text/html; charset=utf-8", Cow::Borrowed(HTML.as_bytes())),
        "/logo.svg" => respond(200, "image/svg+xml", Cow::Borrowed(LOGO.as_bytes())),
        p if p.starts_with("/fonts/") => match FONTS.iter().find(|(n, _)| *n == p) {
            Some((_, b)) => respond(200, "font/woff2", Cow::Borrowed(b)),
            None => respond(404, "text/plain", Cow::Borrowed(b"")),
        },
        p if p.starts_with("/thumb/") => {
            let id = &p["/thumb/".len()..];
            match safe_id(id).then(|| fs::read(install::thumb_jpg(id)).ok()).flatten() {
                Some(b) => respond(200, "image/jpeg", Cow::Owned(b)),
                None => respond(404, "text/plain", Cow::Borrowed(b"")),
            }
        }
        p if p.starts_with("/icon/") => {
            let id = &p["/icon/".len()..];
            match safe_id(id).then(|| fs::read(install::icon_png(id)).ok()).flatten() {
                Some(b) => respond(200, "image/png", Cow::Owned(b)),
                None => respond(404, "text/plain", Cow::Borrowed(b"")),
            }
        }
        _ => respond(404, "text/plain", Cow::Borrowed(b"")),
    }
}

fn file_version(path: std::path::PathBuf) -> u64 {
    fs::metadata(path)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn state() -> Value {
    let store = Store::load();
    let apps: Vec<Value> = store
        .apps
        .iter()
        .map(|a| {
            let mut v = serde_json::to_value(a).unwrap();
            v["stats"] = serde_json::to_value(Stats::load(&a.id)).unwrap();
            v["has_icon"] = json!(install::icon_png(&a.id).exists());
            v["running"] = json!(crate::instance::is_running(&a.id));
            v["icon_v"] = json!(file_version(install::icon_png(&a.id)));
            let tv = file_version(install::thumb_jpg(&a.id));
            v["has_thumb"] = json!(tv > 0);
            v["thumb_v"] = json!(tv);
            v
        })
        .collect();
    let lists_ok = filters::LISTS
        .iter()
        .filter(|(n, _, _)| config::sub("filters").join(format!("{n}.txt")).exists())
        .count();
    json!({
        "apps": apps,
        "filters": {
            "last_update": filters::last_update().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map(|d| d.as_secs()),
            "lists": filters::LISTS.len(),
            "lists_ok": lists_ok,
        }
    })
}

/// Valide et nettoie une app reçue de l'interface.
fn clean_app(v: &Value, store: &Store, existing_id: Option<&str>) -> Result<AppEntry, String> {
    let url = config::normalize_url(v["url"].as_str().unwrap_or(""))
        .ok_or("Lien invalide : colle une adresse du type https://exemple.com")?;
    let mut name = v["name"].as_str().unwrap_or("").trim().to_string();
    if name.is_empty() {
        let h = config::host_of(&url).unwrap_or_default();
        let site = config::site_of(&h);
        let base = site.split('.').next().unwrap_or("App");
        let mut c = base.chars();
        name = c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or("App".into());
    }
    name = name.chars().take(60).collect();
    let extra_domains = v["extra_domains"]
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(|x| x.as_str())
                .map(|s| s.trim().trim_start_matches("https://").trim_start_matches("http://").trim_start_matches("*.").trim_end_matches('/').to_lowercase())
                .filter(|s| s.contains('.') && !s.contains(char::is_whitespace))
                .collect()
        })
        .unwrap_or_default();
    Ok(AppEntry {
        id: existing_id.map(String::from).unwrap_or_else(|| config::make_id(store, &name)),
        name,
        url,
        extra_domains,
        desktop_shortcut: v["desktop_shortcut"].as_bool().unwrap_or(false),
        favorite: v["favorite"].as_bool().unwrap_or(false),
    })
}

fn launch(id: &str) -> Result<(), String> {
    // Déjà lancée (même en veille) : on la réveille au lieu d'en ouvrir une deuxième.
    if crate::instance::signal(id, "show") {
        return Ok(());
    }
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    Command::new(exe).args(["--app", id]).spawn().map_err(|e| format!("Lancement impossible : {e}"))?;
    Ok(())
}

/// Icône + raccourcis en arrière-plan, puis rafraîchit l'interface.
fn finish_install(app: AppEntry, proxy: EventLoopProxy<Ev>, refetch_icon: bool) {
    thread::spawn(move || {
        if refetch_icon || !install::icon_png(&app.id).exists() {
            if !install::fetch_icon(&app) {
                let _ = proxy.send_event(Ev::Push(json!({"event":"toast","message": format!("Icône introuvable pour {}, lettre utilisée à la place", app.name)})));
            }
        }
        if let Err(e) = install::create_shortcuts(&app) {
            let _ = proxy.send_event(Ev::Push(json!({"event":"toast","message": format!("Raccourci non créé : {e}")})));
        }
        let _ = proxy.send_event(Ev::Push(json!({"event":"refresh"})));
    });
}

fn update_filters(proxy: EventLoopProxy<Ev>) {
    thread::spawn(move || {
        let msg = match filters::update() {
            Ok((ok, n)) if ok == n => format!("Listes de filtres à jour ({n}/{n})"),
            Ok((ok, n)) => format!("Listes mises à jour : {ok}/{n} (les autres gardent leur ancienne version)"),
            Err(e) => format!("Mise à jour impossible : {e}"),
        };
        let _ = proxy.send_event(Ev::Push(json!({"event":"filters","message": msg})));
    });
}

fn handle(cmd: &str, v: &Value, window: &Window, proxy: &EventLoopProxy<Ev>) -> Result<Value, String> {
    let id = v["app_id"].as_str().unwrap_or("");
    match cmd {
        "state" => Ok(state()),
        "add" => {
            let mut store = Store::load();
            let app = clean_app(&v["app"], &store, None)?;
            store.apps.push(app.clone());
            store.save().map_err(|e| e.to_string())?;
            finish_install(app.clone(), proxy.clone(), true);
            Ok(json!({"id": app.id, "name": app.name}))
        }
        "update" => {
            let mut store = Store::load();
            let old_id = v["app"]["id"].as_str().unwrap_or("").to_string();
            let idx = store.apps.iter().position(|a| a.id == old_id).ok_or("App introuvable")?;
            let new = clean_app(&v["app"], &store, Some(&old_id))?;
            let old = store.apps[idx].clone();
            let url_changed = config::host_of(&old.url) != config::host_of(&new.url);
            let shortcut_changed = old.name != new.name || old.desktop_shortcut != new.desktop_shortcut;
            store.apps[idx] = new.clone();
            store.save().map_err(|e| e.to_string())?;
            if shortcut_changed || url_changed {
                install::remove_shortcuts(&old);
                finish_install(new, proxy.clone(), url_changed);
            }
            Ok(Value::Null)
        }
        "remove" => {
            let mut store = Store::load();
            let app = store.get(id).cloned().ok_or("App introuvable")?;
            store.apps.retain(|a| a.id != id);
            store.save().map_err(|e| e.to_string())?;
            if crate::instance::signal(id, "quit") {
                thread::sleep(std::time::Duration::from_millis(800));
            }
            install::uninstall(&app);
            Ok(Value::Null)
        }
        // « Fermer complètement » une app en veille ou ouverte.
        "quit" => {
            crate::instance::signal(id, "quit");
            Ok(Value::Null)
        }
        "launch" => {
            Store::load().get(id).ok_or("App introuvable")?;
            launch(id)?;
            Ok(Value::Null)
        }
        "shortcut" => {
            let app = Store::load().get(id).cloned().ok_or("App introuvable")?;
            install::remove_shortcuts(&app);
            install::create_shortcuts(&app)?;
            Ok(Value::Null)
        }
        "icon" => {
            let app = Store::load().get(id).cloned().ok_or("App introuvable")?;
            if !install::fetch_icon(&app) {
                return Err("Aucune icône trouvée sur ce site".into());
            }
            let _ = install::create_shortcuts(&app);
            Ok(Value::Null)
        }
        // Liens bloqués de toutes les apps (ou d'une seule), du plus récent au plus ancien.
        "blocked" => {
            let mut all: Vec<Value> = Store::load()
                .apps
                .iter()
                .filter(|a| id.is_empty() || a.id == id)
                .flat_map(|a| {
                    install::load_blocked(&a.id).into_iter().map(move |e| {
                        serde_json::json!({ "app_id": a.id, "t": e.t, "kind": e.kind, "url": e.url })
                    })
                })
                .collect();
            all.sort_by_key(|e| std::cmp::Reverse(e["t"].as_u64().unwrap_or(0)));
            all.truncate(600);
            Ok(Value::Array(all))
        }
        "clear_blocked" => {
            for a in Store::load().apps.iter().filter(|a| id.is_empty() || a.id == id) {
                install::clear_blocked(&a.id);
            }
            Ok(Value::Null)
        }
        "update_filters" => {
            update_filters(proxy.clone());
            Ok(Value::Null)
        }
        "open_data" => {
            let _ = Command::new("explorer").arg(config::root()).spawn();
            Ok(Value::Null)
        }
        "win" => {
            match v["action"].as_str().unwrap_or("") {
                "close" => std::process::exit(0),
                "minimize" => window.set_minimized(true),
                "maximize" => window.set_maximized(!window.is_maximized()),
                "drag" => {
                    let _ = window.drag_window();
                }
                _ => {}
            }
            Ok(Value::Null)
        }
        _ => Err(format!("commande inconnue : {cmd}")),
    }
}

fn push(webview: &WebView, v: &Value) {
    let _ = webview.evaluate_script(&format!("window.__recv&&__recv({v})"));
}

fn round_corners(window: &Window) {
    use tao::platform::windows::WindowExtWindows;
    use windows::Win32::{
        Foundation::HWND,
        Graphics::Dwm::{DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND, DwmSetWindowAttribute},
    };
    let hwnd = HWND(window.hwnd() as _);
    let pref = DWMWCP_ROUND;
    unsafe {
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE,
            &pref as *const _ as _,
            std::mem::size_of_val(&pref) as u32,
        );
    }
}

pub fn run() -> wry::Result<()> {
    use tao::platform::windows::WindowBuilderExtWindows;

    let event_loop = EventLoopBuilder::<Ev>::with_user_event().build();
    let proxy = event_loop.create_proxy();

    let window = WindowBuilder::new()
        .with_title("BoxStreamz")
        .with_decorations(false)
        .with_undecorated_shadow(true)
        .with_inner_size(LogicalSize::new(1320.0, 820.0))
        .with_min_inner_size(LogicalSize::new(380.0, 560.0))
        .with_window_icon(crate::webapp::load_icon_rgba(None))
        .build(&event_loop)
        .expect("fenêtre");
    round_corners(&window);

    let mut ctx = WebContext::new(Some(config::sub("store-webview")));
    let ipc_proxy = proxy.clone();
    let webview = WebViewBuilder::new_with_web_context(&mut ctx)
        .with_custom_protocol("bx".into(), |_id, req| serve(req))
        .with_url("bx://localhost/")
        .with_background_color((19, 20, 42, 255))
        .with_devtools(cfg!(debug_assertions))
        .with_navigation_handler(|url| {
            url.starts_with("bx://") || url.starts_with("http://bx.localhost") || url.starts_with("https://bx.localhost") || url == "about:blank"
        })
        .with_new_window_req_handler(|_, _| wry::NewWindowResponse::Deny)
        .with_ipc_handler(move |req| {
            let _ = ipc_proxy.send_event(Ev::Ipc(req.into_body()));
        })
        .build(&window)?;

    install::create_store_shortcut();
    if filters::needs_update() {
        update_filters(proxy.clone());
    }

    event_loop.run(move |event, _, control_flow| {
        *control_flow = ControlFlow::Wait;
        let _ = &ctx;
        match event {
            Event::WindowEvent { event: WindowEvent::CloseRequested, .. } => *control_flow = ControlFlow::Exit,
            Event::UserEvent(Ev::Push(v)) => push(&webview, &v),
            Event::UserEvent(Ev::Ipc(msg)) => {
                let Ok(v) = serde_json::from_str::<Value>(&msg) else { return };
                let cmd = v["cmd"].as_str().unwrap_or("").to_string();
                let res = handle(&cmd, &v, &window, &proxy);
                if let Some(id) = v.get("id") {
                    let reply = match res {
                        Ok(data) => json!({"id": id, "ok": true, "data": data}),
                        Err(e) => json!({"id": id, "ok": false, "error": e}),
                    };
                    push(&webview, &reply);
                }
            }
            _ => {}
        }
    });
}
