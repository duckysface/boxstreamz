//! Mode « app » : un site dans sa propre fenêtre, avec
//! - blocage réseau des pubs / traqueurs / domaines malveillants (moteur adblock + listes),
//! - masquage cosmétique des emplacements de pub,
//! - blocage des redirections et des pages externes (navigation limitée au site + domaines autorisés),
//! - blocage des pop-ups / pop-unders (aucune nouvelle fenêtre),
//! - prévention de pistage stricte de WebView2 + en-têtes Sec-GPC / DNT,
//! - profil isolé par app (cookies, connexions).
use std::{
    cell::{Cell, RefCell},
    collections::HashSet,
    rc::Rc,
    time::{Duration, Instant},
};

use adblock::{Engine, request::Request as AbRequest};
use serde_json::{Value, json};
use tao::{
    dpi::LogicalSize,
    event::{Event, StartCause, WindowEvent},
    event_loop::{ControlFlow, EventLoopBuilder, EventLoopProxy},
    window::{Fullscreen, Icon, WindowBuilder},
};
use wry::{NewWindowResponse, WebContext, WebView, WebViewBuilder, WebViewExtWindows};

use crate::{
    config::{self, AppEntry, Store},
    install::{self, Stats},
};

enum Ev {
    Ipc(String),
    Blocked { kind: &'static str, host: String, url: String },
    Loaded,
    Title(String),
    Fullscreen(bool),
}

const INIT_JS: &str = include_str!("../assets/inject.js");

/// Domaines (eTLD+1) autorisés pour la navigation principale.
struct Allow {
    sites: RefCell<HashSet<String>>,
}

impl Allow {
    fn new(app: &AppEntry) -> Self {
        let mut sites = HashSet::new();
        if let Some(h) = config::host_of(&app.url) {
            sites.insert(config::site_of(&h));
        }
        for d in &app.extra_domains {
            sites.insert(config::site_of(d.trim().trim_start_matches("*.")));
        }
        Allow { sites: RefCell::new(sites) }
    }
    fn host_ok(&self, host: &str) -> bool {
        self.sites.borrow().contains(&config::site_of(host))
    }
    fn url_ok(&self, url: &str) -> bool {
        // Schémas internes (about:blank, data:, blob:…) : pas une redirection vers un site externe.
        if !(url.starts_with("http://") || url.starts_with("https://")) {
            return !url.starts_with("javascript:") && !url.starts_with("file:");
        }
        config::host_of(url).is_some_and(|h| self.host_ok(&h))
    }
}

pub fn load_icon_rgba(id: Option<&str>) -> Option<Icon> {
    if let Some(id) = id {
        if let Ok(img) = image::open(install::icon_png(id)) {
            let img = img.to_rgba8();
            let (w, h) = img.dimensions();
            return Icon::from_rgba(img.into_raw(), w, h).ok();
        }
    }
    let raw = include_bytes!(concat!(env!("OUT_DIR"), "/logo_256.rgba")).to_vec();
    Icon::from_rgba(raw, 256, 256).ok()
}

pub fn run(app: AppEntry) -> wry::Result<()> {
    let event_loop = EventLoopBuilder::<Ev>::with_user_event().build();
    let proxy = event_loop.create_proxy();

    let window = WindowBuilder::new()
        .with_title(&app.name)
        .with_inner_size(LogicalSize::new(1280.0, 800.0))
        .with_min_inner_size(LogicalSize::new(480.0, 360.0))
        .with_window_icon(load_icon_rgba(Some(&app.id)))
        .build(&event_loop)
        .expect("fenêtre");

    let allow = Rc::new(Allow::new(&app));
    let engine = Rc::new(crate::filters::load());

    let mut stats = Stats::load(&app.id);
    stats.opens += 1;
    stats.last_used = install::now();
    stats.save(&app.id);
    let stats = Rc::new(RefCell::new(stats));

    let mut ctx = WebContext::new(Some(config::sub("profiles").join(&app.id)));

    let nav_allow = allow.clone();
    let nav_proxy = proxy.clone();
    let win_allow = allow.clone();
    let win_proxy = proxy.clone();
    let ipc_proxy = proxy.clone();
    let title_proxy = proxy.clone();
    let load_proxy = proxy.clone();

    let webview = WebViewBuilder::new_with_web_context(&mut ctx)
        .with_url(&app.url)
        .with_background_color((11, 13, 30, 255))
        .with_initialization_script_for_main_only(INIT_JS, true)
        .with_navigation_handler(move |url| {
            let ok = nav_allow.url_ok(&url);
            if !ok {
                let host = config::host_of(&url).unwrap_or_else(|| url.clone());
                let _ = nav_proxy.send_event(Ev::Blocked { kind: "redirect", host, url });
            }
            ok
        })
        .with_new_window_req_handler(move |url, _features| {
            // Jamais de nouvelle fenêtre ni d'onglet : ni window.open, ni about:blank, ni target=_blank,
            // même vers le site lui-même (astuce « ouvre une page + redirige l'ancienne »).
            // Les vrais clics sur les liens internes sont déjà ramenés dans la même fenêtre par inject.js.
            let host = if url.is_empty() || url.starts_with("about:") {
                "about:blank".to_string()
            } else {
                config::host_of(&url).unwrap_or_else(|| url.clone())
            };
            let url = if win_allow.url_ok(&url) || !url.starts_with("http") { String::new() } else { url };
            let _ = win_proxy.send_event(Ev::Blocked { kind: "popup", host, url });
            NewWindowResponse::Deny
        })
        .with_ipc_handler(move |req| {
            let _ = ipc_proxy.send_event(Ev::Ipc(req.into_body()));
        })
        .with_document_title_changed_handler(move |t| {
            let _ = title_proxy.send_event(Ev::Title(t));
        })
        .with_on_page_load_handler(move |ev, _url| {
            if matches!(ev, wry::PageLoadEvent::Finished) {
                let _ = load_proxy.send_event(Ev::Loaded);
            }
        })
        .with_devtools(cfg!(debug_assertions))
        .build(&window)?;

    let blocked_requests = Rc::new(Cell::new(0u64));
    if let Err(e) = unsafe { install_network_blocker(&webview, engine.clone(), allow.clone(), blocked_requests.clone(), proxy.clone()) } {
        eprintln!("blocage réseau indisponible : {e:?}");
    }

    // Exceptions cosmétiques de la page en cours.
    // (url de la page, exceptions, generichide) de la page en cours.
    let cosmetic: RefCell<(String, HashSet<String>, bool)> = RefCell::new((String::new(), HashSet::new(), true));
    let base_title = app.name.clone();
    let app_id = app.id.clone();
    let mut last_save = Instant::now();
    // Capture de la page pour les visuels du store : 4 s après chaque chargement, puis toutes les 3 min.
    let mut capture_at: Option<Instant> = None;
    let mut last_capture = Instant::now();

    event_loop.run(move |event, _, control_flow| {
        let wake = Instant::now() + Duration::from_secs(20);
        *control_flow = ControlFlow::WaitUntil(capture_at.map_or(wake, |t| t.min(wake)));
        let _ = &ctx;
        match event {
            Event::NewEvents(StartCause::ResumeTimeReached { .. }) => {}
            Event::WindowEvent { event: WindowEvent::CloseRequested, .. } => {
                flush_stats(&stats, &blocked_requests, &app_id);
                *control_flow = ControlFlow::Exit;
            }
            Event::UserEvent(Ev::Title(t)) => {
                let t = t.trim();
                window.set_title(&if t.is_empty() || t == base_title {
                    base_title.clone()
                } else {
                    format!("{t} — {base_title}")
                });
            }
            Event::UserEvent(Ev::Loaded) => {
                capture_at = Some(Instant::now() + Duration::from_secs(4));
            }
            Event::UserEvent(Ev::Fullscreen(on)) => {
                window.set_fullscreen(on.then_some(Fullscreen::Borderless(None)));
            }
            Event::UserEvent(Ev::Blocked { kind, host, url }) => {
                {
                    let mut s = stats.borrow_mut();
                    match kind {
                        "popup" => s.blocked_popups += 1,
                        _ => s.blocked_redirects += 1,
                    }
                }
                let js = format!(
                    "window.__bx&&__bx.toast({},{},{})",
                    json!(kind),
                    json!(host),
                    json!(url)
                );
                let _ = webview.evaluate_script(&js);
            }
            Event::UserEvent(Ev::Ipc(msg)) => {
                let Ok(v) = serde_json::from_str::<Value>(&msg) else { return };
                match v["t"].as_str().unwrap_or("") {
                    // Début de document : CSS de masquage spécifique au site.
                    "hello" => {
                        let url = v["url"].as_str().unwrap_or("");
                        let res = engine.url_cosmetic_resources(url);
                        *cosmetic.borrow_mut() = (url.to_string(), res.exceptions, res.generichide);
                        let sel: Vec<String> = res.hide_selectors.into_iter().collect();
                        push_css(&webview, &sel);
                    }
                    // Classes / ids présents dans la page : règles génériques correspondantes.
                    "cosm" => {
                        let url = v["url"].as_str().unwrap_or("");
                        if cosmetic.borrow().0 != url {
                            let res = engine.url_cosmetic_resources(url);
                            *cosmetic.borrow_mut() = (url.to_string(), res.exceptions, res.generichide);
                        }
                        let c = cosmetic.borrow();
                        if c.2 {
                            return;
                        }
                        let strs = |k: &str| -> Vec<String> {
                            v[k].as_array()
                                .map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect())
                                .unwrap_or_default()
                        };
                        let sel = engine.hidden_class_id_selectors(strs("classes"), strs("ids"), &c.1);
                        push_css(&webview, &sel);
                    }
                    // L'utilisateur autorise un domaine depuis la notification.
                    "allow" => {
                        let host = v["host"].as_str().unwrap_or("").to_lowercase();
                        let url = v["url"].as_str().unwrap_or("").to_string();
                        if host.is_empty() {
                            return;
                        }
                        let site = config::site_of(&host);
                        allow.sites.borrow_mut().insert(site.clone());
                        let mut store = Store::load();
                        if let Some(a) = store.apps.iter_mut().find(|a| a.id == app_id) {
                            if !a.extra_domains.contains(&site) {
                                a.extra_domains.push(site);
                                let _ = store.save();
                            }
                        }
                        if url.starts_with("http") {
                            let _ = webview.load_url(&url);
                        }
                    }
                    // window.open neutralisé dans la page : on compte et on prévient.
                    "popup" => {
                        let url = v["url"].as_str().unwrap_or("").to_string();
                        let host = if url.is_empty() || url.starts_with("about:") {
                            "about:blank".to_string()
                        } else {
                            config::host_of(&url).unwrap_or_else(|| url.clone())
                        };
                        let url = if allow.url_ok(&url) || !url.starts_with("http") { String::new() } else { url };
                        let _ = proxy.send_event(Ev::Blocked { kind: "popup", host, url });
                    }
                    "home" => {
                        let _ = webview.load_url(&Store::load().get(&app_id).map(|a| a.url.clone()).unwrap_or_default());
                    }
                    "fullscreen" => {
                        let on = window.fullscreen().is_none();
                        window.set_fullscreen(on.then_some(Fullscreen::Borderless(None)));
                    }
                    _ => {}
                }
            }
            _ => {}
        }
        if capture_at.is_some_and(|t| Instant::now() >= t) || last_capture.elapsed() > Duration::from_secs(180) {
            capture_at = None;
            last_capture = Instant::now();
            if !window.is_minimized() {
                unsafe { capture_thumb(&webview, &app_id) };
            }
        }
        if last_save.elapsed() > Duration::from_secs(20) {
            flush_stats(&stats, &blocked_requests, &app_id);
            last_save = Instant::now();
        }
    });
}

fn flush_stats(stats: &Rc<RefCell<Stats>>, counter: &Rc<Cell<u64>>, id: &str) {
    let mut s = stats.borrow_mut();
    s.blocked_requests += counter.replace(0);
    // Recharge ce qui a pu être écrit ailleurs ? Non : une seule fenêtre par app écrit ses stats.
    s.save(id);
}

/// Enregistre une capture JPEG de la page (réduite à 960 px de large) pour le store.
unsafe fn capture_thumb(webview: &WebView, id: &str) {
    use webview2_com::{CapturePreviewCompletedHandler, Microsoft::Web::WebView2::Win32::*};
    use windows::{
        Win32::{
            Storage::FileSystem::FILE_ATTRIBUTE_NORMAL,
            System::Com::{STGM_CREATE, STGM_WRITE},
            UI::Shell::SHCreateStreamOnFileEx,
        },
        core::HSTRING,
    };
    let dest = install::thumb_jpg(id);
    let tmp = dest.with_extension("capture");
    let stream = match unsafe {
        SHCreateStreamOnFileEx(
            &HSTRING::from(tmp.as_os_str()),
            (STGM_CREATE | STGM_WRITE).0,
            FILE_ATTRIBUTE_NORMAL.0,
            true,
            None,
        )
    } {
        Ok(s) => s,
        Err(_) => return,
    };
    let keep = stream.clone();
    let handler = CapturePreviewCompletedHandler::create(Box::new(move |hr| {
        drop(keep);
        if hr.is_ok() {
            std::thread::spawn(move || {
                if let Ok(img) = std::fs::read(&tmp).map_err(|_| ()).and_then(|b| image::load_from_memory(&b).map_err(|_| ())) {
                    let img = if img.width() > 960 { img.resize(960, 960 * img.height() / img.width().max(1), image::imageops::FilterType::Triangle) } else { img };
                    if img.to_rgb8().save_with_format(&dest, image::ImageFormat::Jpeg).is_ok() {
                        let _ = std::fs::remove_file(&tmp);
                    }
                }
            });
        }
        Ok(())
    }));
    let _ = unsafe { webview.webview().CapturePreview(COREWEBVIEW2_CAPTURE_PREVIEW_IMAGE_FORMAT_JPEG, &stream, &handler) };
}

/// "data:<mime>;base64,<données>" -> (mime, octets).
fn decode_data_url(url: &str) -> Option<(String, Vec<u8>)> {
    let rest = url.strip_prefix("data:")?;
    let (meta, data) = rest.split_once(',')?;
    let mime = meta.split(';').next().filter(|m| !m.is_empty()).unwrap_or("text/plain").to_string();
    if !meta.ends_with(";base64") {
        return Some((mime, data.as_bytes().to_vec()));
    }
    let val = |c: u8| -> Option<u32> {
        Some(match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' | b'-' => 62,
            b'/' | b'_' => 63,
            _ => return None,
        } as u32)
    };
    let mut out = Vec::with_capacity(data.len() * 3 / 4);
    let (mut acc, mut bits) = (0u32, 0u32);
    for &c in data.as_bytes() {
        if c == b'=' || c.is_ascii_whitespace() {
            continue;
        }
        acc = (acc << 6) | val(c)?;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
            acc &= (1 << bits) - 1;
        }
    }
    Some((mime, out))
}

fn push_css(webview: &WebView, selectors: &[String]) {
    if selectors.is_empty() {
        return;
    }
    // Par paquets, pour qu'un sélecteur invalide n'annule pas tous les autres.
    let mut css = String::new();
    for chunk in selectors.chunks(200) {
        for s in chunk {
            css.push_str(s);
            css.push_str("{display:none!important}\n");
        }
    }
    let _ = webview.evaluate_script(&format!("window.__bx&&__bx.css({})", json!(css)));
}

fn request_type(ctx: webview2_com::Microsoft::Web::WebView2::Win32::COREWEBVIEW2_WEB_RESOURCE_CONTEXT, is_frame_doc: bool) -> &'static str {
    use webview2_com::Microsoft::Web::WebView2::Win32::*;
    match ctx {
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_DOCUMENT => {
            if is_frame_doc { "subdocument" } else { "document" }
        }
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_STYLESHEET => "stylesheet",
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_IMAGE => "image",
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_MEDIA => "media",
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_FONT => "font",
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_SCRIPT => "script",
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_XML_HTTP_REQUEST | COREWEBVIEW2_WEB_RESOURCE_CONTEXT_FETCH => "xmlhttprequest",
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_WEBSOCKET => "websocket",
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_PING => "ping",
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_CSP_VIOLATION_REPORT => "csp_report",
        _ => "other",
    }
}

unsafe fn install_network_blocker(
    webview: &WebView,
    engine: Rc<Engine>,
    allow: Rc<Allow>,
    counter: Rc<Cell<u64>>,
    proxy: EventLoopProxy<Ev>,
) -> windows::core::Result<()> {
    use webview2_com::{
        AddScriptToExecuteOnDocumentCreatedCompletedHandler, ContainsFullScreenElementChangedEventHandler,
        Microsoft::Web::WebView2::Win32::*, NavigationStartingEventHandler, WebResourceRequestedEventHandler,
        take_pwstr,
    };
    use windows::{
        Win32::UI::Shell::SHCreateMemStream,
        core::{BOOL, HSTRING, Interface, PWSTR, w},
    };

    let core = webview.webview();
    let env = webview.environment();
    let engine_nav = engine.clone();
    let allow_nav = allow.clone();

    unsafe {
        // Prévention de pistage stricte (cookies et stockage tiers des traqueurs connus).
        if let Ok(c13) = core.cast::<ICoreWebView2_13>() {
            if let Ok(p3) = c13.Profile().and_then(|p| p.cast::<ICoreWebView2Profile3>()) {
                let _ = p3.SetPreferredTrackingPreventionLevel(COREWEBVIEW2_TRACKING_PREVENTION_LEVEL_STRICT);
            }
        }

        match core.cast::<ICoreWebView2_22>() {
            Ok(c22) => c22.AddWebResourceRequestedFilterWithRequestSourceKinds(
                w!("*"),
                COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL,
                COREWEBVIEW2_WEB_RESOURCE_REQUEST_SOURCE_KINDS_ALL,
            )?,
            Err(_) => core.AddWebResourceRequestedFilter(w!("*"), COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL)?,
        }

        let mut token = 0i64;
        core.add_WebResourceRequested(
            &WebResourceRequestedEventHandler::create(Box::new(move |sender, args| {
                let Some(args) = args else { return Ok(()) };
                let req = args.Request()?;
                let mut p = PWSTR::null();
                req.Uri(&mut p)?;
                let uri = take_pwstr(p);
                if !(uri.starts_with("http://") || uri.starts_with("https://")) {
                    return Ok(());
                }
                // Signaux « ne pas me pister ».
                if let Ok(h) = req.Headers() {
                    let _ = h.SetHeader(w!("Sec-GPC"), w!("1"));
                    let _ = h.SetHeader(w!("DNT"), w!("1"));
                }

                let source = sender
                    .and_then(|s| {
                        let mut p = PWSTR::null();
                        s.Source(&mut p).ok().map(|_| take_pwstr(p))
                    })
                    .unwrap_or_default();
                let mut ctx = COREWEBVIEW2_WEB_RESOURCE_CONTEXT::default();
                args.ResourceContext(&mut ctx)?;

                let host = config::host_of(&uri).unwrap_or_default();
                let is_doc = ctx == COREWEBVIEW2_WEB_RESOURCE_CONTEXT_DOCUMENT;
                // Les documents du site lui-même ne sont jamais bloqués ici
                // (la navigation principale est gérée par le gestionnaire de navigation).
                if is_doc && (allow.host_ok(&host) || source.is_empty() || source == uri) {
                    return Ok(());
                }
                let src = if source.starts_with("http") { source.as_str() } else { uri.as_str() };
                let kind = request_type(ctx, is_doc);
                let Ok(r) = AbRequest::new(&uri, src, kind, "get") else { return Ok(()) };
                let res = engine.check_network_request(&r);
                if res.should_block() {
                    counter.set(counter.get() + 1);
                    // Ressource neutre de remplacement (script vide, image 1x1…) : évite de casser la page.
                    if let Some((mime, body)) = res.redirect.as_deref().and_then(decode_data_url) {
                        let stream = SHCreateMemStream(Some(&body));
                        let headers = HSTRING::from(format!("Content-Type: {mime}\r\nAccess-Control-Allow-Origin: *"));
                        let resp = env.CreateWebResourceResponse(stream.as_ref(), 200, w!("OK"), &headers)?;
                        args.SetResponse(&resp)?;
                        return Ok(());
                    }
                    let resp = env.CreateWebResourceResponse(
                        None::<&windows::Win32::System::Com::IStream>,
                        403,
                        w!("Blocked by BoxStreamz"),
                        w!(""),
                    )?;
                    args.SetResponse(&resp)?;
                }
                Ok(())
            })),
            &mut token,
        )?;

        // Scriptlets (+js) du site : injectés avant tout script de la page, à chaque navigation.
        let script_id: Rc<RefCell<Option<String>>> = Rc::new(RefCell::new(None));
        let core_nav = core.clone();
        let mut token3 = 0i64;
        core.add_NavigationStarting(
            &NavigationStartingEventHandler::create(Box::new(move |_, args| {
                let Some(args) = args else { return Ok(()) };
                let mut p = PWSTR::null();
                args.Uri(&mut p)?;
                let uri = take_pwstr(p);
                if !uri.starts_with("http") || !allow_nav.url_ok(&uri) {
                    return Ok(());
                }
                if let Some(old) = script_id.borrow_mut().take() {
                    let _ = core_nav.RemoveScriptToExecuteOnDocumentCreated(&HSTRING::from(old));
                }
                let js = engine_nav.url_cosmetic_resources(&uri).injected_script;
                if js.is_empty() {
                    return Ok(());
                }
                let slot = script_id.clone();
                let js = format!("(function(){{try{{{js}}}catch(e){{}}}})();");
                core_nav.AddScriptToExecuteOnDocumentCreated(
                    &HSTRING::from(js),
                    &AddScriptToExecuteOnDocumentCreatedCompletedHandler::create(Box::new(move |hr, id| {
                        if hr.is_ok() {
                            *slot.borrow_mut() = Some(id);
                        }
                        Ok(())
                    })),
                )?;
                Ok(())
            })),
            &mut token3,
        )?;

        // Plein écran vidéo -> fenêtre en plein écran.
        let mut token2 = 0i64;
        core.add_ContainsFullScreenElementChanged(
            &ContainsFullScreenElementChangedEventHandler::create(Box::new(move |sender, _| {
                if let Some(s) = sender {
                    let mut b = BOOL::default();
                    s.ContainsFullScreenElement(&mut b)?;
                    let _ = proxy.send_event(Ev::Fullscreen(b.as_bool()));
                }
                Ok(())
            })),
            &mut token2,
        )?;
    }
    Ok(())
}
