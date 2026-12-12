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
use wry::{NewWindowResponse, ScrollBarStyle, WebContext, WebView, WebViewBuilder, WebViewBuilderExtWindows, WebViewExtWindows};

use crate::{
    config::{self, AppEntry, Store},
    install::{self, BlockedEntry, Stats},
    instance::{self, Instance, Signal},
};

enum Ev {
    Ipc(String),
    Blocked { kind: &'static str, host: String, url: String },
    Loaded,
    Title(String),
    Fullscreen(bool),
    /// Réveil demandé (l'app a été rouverte depuis le store ou un raccourci).
    Show,
    /// « Fermer complètement » demandé depuis le store.
    Quit,
    /// Le site n'a pas pu être chargé (hors ligne, délai dépassé, adresse introuvable…).
    LoadFailed { url: String, status: i32 },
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

    // Une seule instance par app : si elle tourne déjà (même en veille), on la réveille.
    let sig_proxy = proxy.clone();
    let Some(_instance) = Instance::acquire(&app.id, move |s| {
        let _ = sig_proxy.send_event(match s {
            Signal::Show => Ev::Show,
            Signal::Quit => Ev::Quit,
        });
    }) else {
        instance::signal(&app.id, "show");
        return Ok(());
    };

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
    // Vrai juste avant d'afficher la page d'erreur de BoxStreamz (seule page hors du site permise).
    let error_page = Rc::new(Cell::new(false));
    let nav_error_page = error_page.clone();

    // Pas d'URL au départ : le site n'est chargé qu'une fois les filtres réseau en place.
    let webview = WebViewBuilder::new_with_web_context(&mut ctx)
        // Barres de défilement fines, visibles seulement pendant le défilement.
        .with_scroll_bar_style(ScrollBarStyle::FluentOverlay)
        .with_background_color((11, 13, 30, 255))
        .with_initialization_script_for_main_only(INIT_JS, true)
        .with_navigation_handler(move |url| {
            if nav_error_page.replace(false) && !url.starts_with("http") {
                return true;
            }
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

    // Éléments bloqués pas encore écrits sur le disque (journal affiché dans le store).
    let pending: Rc<RefCell<Vec<BlockedEntry>>> = Rc::new(RefCell::new(Vec::new()));
    if let Err(e) = unsafe { install_network_blocker(&webview, engine.clone(), allow.clone(), pending.clone(), proxy.clone()) } {
        eprintln!("blocage réseau indisponible : {e:?}");
    }
    if let Err(e) = unsafe { install_error_page(&webview, proxy.clone()) } {
        eprintln!("page d'erreur indisponible : {e:?}");
    }
    // Reprend là où on s'était arrêté (film, page, compte) : dernière page du site, sinon l'accueil.
    // Cookies et connexions sont gardés par le profil propre à l'app (profiles/<id>).
    let start = install::load_last_url(&app.id).filter(|u| allow.url_ok(u)).unwrap_or_else(|| app.url.clone());
    webview.load_url(&start)?;
    let mut last_url = start;

    // Exceptions cosmétiques de la page en cours.
    // (url de la page, exceptions, generichide) de la page en cours.
    let cosmetic: RefCell<(String, HashSet<String>, bool)> = RefCell::new((String::new(), HashSet::new(), true));
    let base_title = app.name.clone();
    let app_id = app.id.clone();
    let mut last_save = Instant::now();
    // Veille (comme une app de téléphone en arrière-plan) : la page est suspendue peu après la fermeture.
    let mut suspend_at: Option<Instant> = None;
    let mut asleep = false;

    event_loop.run(move |event, _, control_flow| {
        let wake = Instant::now() + Duration::from_secs(10);
        *control_flow = ControlFlow::WaitUntil(suspend_at.map_or(wake, |t| t.min(wake)));
        let _ = (&ctx, &_instance);
        match event {
            Event::NewEvents(StartCause::ResumeTimeReached { .. }) => {}
            // Fermer la fenêtre = mettre en veille : session, page et position de lecture restent intactes.
            Event::WindowEvent { event: WindowEvent::CloseRequested, .. } => {
                remember_url(&webview, &allow, &app_id, &mut last_url);
                flush_stats(&stats, &pending, &app_id);
                if window.fullscreen().is_some() {
                    window.set_fullscreen(None);
                }
                let _ = webview.evaluate_script(PAUSE_MEDIA_JS);
                unsafe { set_muted(&webview, true) };
                window.set_visible(false);
                asleep = true;
                suspend_at = Some(Instant::now() + Duration::from_millis(1200));
            }
            Event::UserEvent(Ev::Show) => {
                suspend_at = None;
                if asleep {
                    asleep = false;
                    let _ = webview.set_visible(true);
                    unsafe { set_muted(&webview, false) };
                }
                window.set_visible(true);
                window.set_minimized(false);
                window.set_focus();
            }
            Event::UserEvent(Ev::Quit) => {
                remember_url(&webview, &allow, &app_id, &mut last_url);
                flush_stats(&stats, &pending, &app_id);
                *control_flow = ControlFlow::Exit;
                return;
            }
            Event::UserEvent(Ev::Title(t)) => {
                let t = t.trim();
                window.set_title(&if t.is_empty() || t == base_title {
                    base_title.clone()
                } else {
                    format!("{t} — {base_title}")
                });
            }
            Event::UserEvent(Ev::Loaded) => remember_url(&webview, &allow, &app_id, &mut last_url),
            Event::UserEvent(Ev::LoadFailed { url, status }) => {
                let url = if url.starts_with("http") && allow.url_ok(&url) { url } else { last_url.clone() };
                error_page.set(true);
                let _ = webview.load_html(&error_html(&base_title, &url, status));
            }
            Event::UserEvent(Ev::Fullscreen(on)) => {
                window.set_fullscreen(on.then_some(Fullscreen::Borderless(None)));
            }
            Event::UserEvent(Ev::Blocked { kind, host, url }) => {
                // Blocage silencieux : rien n'apparaît dans la page, le lien est noté pour le store.
                let url = if url.is_empty() { host } else { url };
                pending.borrow_mut().push(BlockedEntry { t: install::now(), kind: kind.to_string(), url });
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
        if suspend_at.is_some_and(|t| Instant::now() >= t) {
            suspend_at = None;
            if asleep {
                let _ = webview.set_visible(false);
                unsafe { try_suspend(&webview) };
            }
        }
        if last_save.elapsed() > Duration::from_secs(10) {
            // Aussi pour les sites à navigation interne (pushState) qui ne rechargent pas la page.
            remember_url(&webview, &allow, &app_id, &mut last_url);
            flush_stats(&stats, &pending, &app_id);
            last_save = Instant::now();
        }
    });
}

/// Remplace la page d'erreur intégrée (celle d'Edge) par une page BoxStreamz qui explique
/// le problème et recharge le site toute seule dès qu'il répond.
unsafe fn install_error_page(webview: &WebView, proxy: EventLoopProxy<Ev>) -> windows::core::Result<()> {
    use webview2_com::{Microsoft::Web::WebView2::Win32::*, NavigationCompletedEventHandler, take_pwstr};
    use windows::core::{BOOL, Interface, PWSTR};
    let core = webview.webview();
    unsafe {
        if let Ok(settings) = core.Settings() {
            let _ = settings.SetIsBuiltInErrorPageEnabled(false);
        }
        let mut token = 0i64;
        core.add_NavigationCompleted(
            &NavigationCompletedEventHandler::create(Box::new(move |sender, args| {
                let Some(args) = args else { return Ok(()) };
                let mut ok = BOOL::default();
                args.IsSuccess(&mut ok)?;
                if ok.as_bool() {
                    return Ok(());
                }
                // Le serveur a répondu (404, 500…) : on garde la page du site.
                if let Ok(a2) = args.cast::<ICoreWebView2NavigationCompletedEventArgs2>() {
                    let mut code = 0i32;
                    if a2.HttpStatusCode(&mut code).is_ok() && code > 0 {
                        return Ok(());
                    }
                }
                let mut status = COREWEBVIEW2_WEB_ERROR_STATUS::default();
                args.WebErrorStatus(&mut status)?;
                // Navigations annulées (blocage, clic suivant) : pas une panne du site.
                if status == COREWEBVIEW2_WEB_ERROR_STATUS_OPERATION_CANCELED
                    || status == COREWEBVIEW2_WEB_ERROR_STATUS_CONNECTION_ABORTED
                {
                    return Ok(());
                }
                let url = sender
                    .and_then(|s| {
                        let mut p = PWSTR::null();
                        s.Source(&mut p).ok().map(|_| take_pwstr(p))
                    })
                    .unwrap_or_default();
                let _ = proxy.send_event(Ev::LoadFailed { url, status: status.0 });
                Ok(())
            })),
            &mut token,
        )?;
    }
    Ok(())
}

fn error_html(app: &str, url: &str, status: i32) -> String {
    use webview2_com::Microsoft::Web::WebView2::Win32::*;
    let s = COREWEBVIEW2_WEB_ERROR_STATUS(status);
    let (title, text) = if s == COREWEBVIEW2_WEB_ERROR_STATUS_DISCONNECTED {
        ("Pas de connexion Internet", "Ce PC n'est pas connecté. L'app se rechargera dès que la connexion revient.")
    } else if s == COREWEBVIEW2_WEB_ERROR_STATUS_HOST_NAME_NOT_RESOLVED {
        ("Adresse introuvable", "Le nom du site n'a pas été trouvé. Le site a peut-être changé d'adresse, ou le réseau de ce PC le bloque.")
    } else if s == COREWEBVIEW2_WEB_ERROR_STATUS_TIMEOUT || s == COREWEBVIEW2_WEB_ERROR_STATUS_SERVER_UNREACHABLE || s == COREWEBVIEW2_WEB_ERROR_STATUS_CANNOT_CONNECT || s == COREWEBVIEW2_WEB_ERROR_STATUS_CONNECTION_RESET {
        ("Le site ne répond pas", "Le site est peut-être en panne, ou le réseau de ce PC (pare-feu, antivirus, box, proxy) bloque la connexion. Si le site marche dans un navigateur sur ce même PC, réessaie ici.")
    } else if (COREWEBVIEW2_WEB_ERROR_STATUS_CERTIFICATE_COMMON_NAME_IS_INCORRECT.0..=COREWEBVIEW2_WEB_ERROR_STATUS_CLIENT_CERTIFICATE_CONTAINS_ERRORS.0).contains(&status) {
        ("Connexion non sécurisée", "Le certificat du site n'est pas valide. Vérifie la date et l'heure de ce PC, puis réessaie.")
    } else {
        ("Le site n'a pas pu s'ouvrir", "Une erreur réseau a empêché le chargement. Réessaie dans un instant.")
    };
    let esc = |t: &str| t.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;");
    let host = config::host_of(url).unwrap_or_default();
    ERROR_HTML
        .replace("{APP}", &esc(app))
        .replace("{TITLE}", title)
        .replace("{TEXT}", text)
        .replace("{HOST}", &esc(&host))
        .replace("{URL_JSON}", &serde_json::to_string(url).unwrap_or_else(|_| "\"\"".into()).replace('<', "\\u003c"))
}

const ERROR_HTML: &str = r##"<!doctype html><html lang="fr"><head><meta charset="utf-8"><title>{APP}</title>
<meta name="viewport" content="width=device-width,initial-scale=1">
<style>
:root{color-scheme:dark}
html,body{margin:0;height:100%;background:#0b0d1e;color:#eceefb;font:15px/1.5 "Segoe UI Variable Text","Segoe UI",system-ui,sans-serif}
body{display:grid;place-items:center;padding:24px;box-sizing:border-box;background:radial-gradient(60% 50% at 30% 20%,rgba(21,80,245,.18),transparent 70%),#0b0d1e}
main{max-width:460px;text-align:left}
.ico{width:52px;height:52px;border-radius:14px;display:grid;place-items:center;background:rgba(255,255,255,.06);margin-bottom:22px}
h1{font-size:24px;line-height:1.2;margin:0 0 10px;font-weight:650;letter-spacing:-.01em}
p{margin:0 0 6px;color:#a9adc9}
.host{font-family:"Cascadia Mono",Consolas,monospace;font-size:13px;color:#7f84a8;margin-bottom:24px}
.row{display:flex;align-items:center;gap:14px;flex-wrap:wrap}
button{font:inherit;font-weight:600;border:0;border-radius:999px;padding:10px 22px;background:#eceefb;color:#0b0d1e;cursor:pointer}
button:hover{background:#fff}button:focus-visible{outline:2px solid #4d7dff;outline-offset:3px}
#st{font-size:13px;color:#7f84a8}
</style></head><body><main>
<div class="ico"><svg width="26" height="26" viewBox="0 0 24 24" fill="none" stroke="#a9adc9" stroke-width="1.8" stroke-linecap="round"><path d="M2 8.8a15 15 0 0 1 20 0"/><path d="M5 12.6a10 10 0 0 1 14 0"/><path d="M8.5 16.4a5 5 0 0 1 7 0"/><path d="M12 20h.01"/><path d="M3 3l18 18"/></svg></div>
<h1>{TITLE}</h1><p>{TEXT}</p><p class="host">{HOST}</p>
<div class="row"><button id="retry">Réessayer</button><span id="st" aria-live="polite"></span></div>
</main><script>
const url={URL_JSON};let n=15,t;
const go=()=>{document.getElementById('st').textContent='Chargement…';location.replace(url)};
document.getElementById('retry').onclick=go;
addEventListener('online',go);
const tick=()=>{if(--n<=0){go();return}document.getElementById('st').textContent='Nouvel essai dans '+n+' s';t=setTimeout(tick,1000)};
if(url)tick();
</script></body></html>"##;

/// Met en pause les vidéos et sons de la page (cadre principal) avant la veille.
const PAUSE_MEDIA_JS: &str = "document.querySelectorAll('video,audio').forEach(m=>{try{m.pause()}catch(e){}})";

unsafe fn set_muted(webview: &WebView, muted: bool) {
    use webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2_8;
    use windows::core::Interface;
    if let Ok(w8) = webview.webview().cast::<ICoreWebView2_8>() {
        let _ = unsafe { w8.SetIsMuted(muted) };
    }
}

/// Suspend la page en veille (timers et scripts arrêtés, mémoire réduite) ; reprend à l'affichage.
unsafe fn try_suspend(webview: &WebView) {
    use webview2_com::{Microsoft::Web::WebView2::Win32::ICoreWebView2_3, TrySuspendCompletedHandler};
    use windows::core::Interface;
    if let Ok(w3) = webview.webview().cast::<ICoreWebView2_3>() {
        let _ = unsafe { w3.TrySuspend(&TrySuspendCompletedHandler::create(Box::new(|_, _| Ok(())))) };
    }
}

/// Note la page en cours (seulement si elle appartient au site de l'app).
fn remember_url(webview: &WebView, allow: &Allow, id: &str, last: &mut String) {
    if let Ok(u) = webview.url() {
        if u != *last && u.starts_with("http") && allow.url_ok(&u) {
            install::save_last_url(id, &u);
            *last = u;
        }
    }
}

fn flush_stats(stats: &Rc<RefCell<Stats>>, pending: &Rc<RefCell<Vec<BlockedEntry>>>, id: &str) {
    let new = std::mem::take(&mut *pending.borrow_mut());
    let mut s = stats.borrow_mut();
    for e in &new {
        match e.kind.as_str() {
            "popup" => s.blocked_popups += 1,
            "redirect" => s.blocked_redirects += 1,
            _ => s.blocked_requests += 1,
        }
    }
    s.save(id);
    install::append_blocked(id, &new);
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
    pending: Rc<RefCell<Vec<BlockedEntry>>>,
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
                    pending.borrow_mut().push(BlockedEntry { t: install::now(), kind: "request".into(), url: uri.clone() });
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
