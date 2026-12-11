// Installateur de BoxStreamz : une petite fenêtre « Installation en cours… » avec une barre de progression.
// Installe pour l'utilisateur courant (sans droits administrateur) dans %LOCALAPPDATA%\Programs\BoxStreamz,
// crée les raccourcis, s'inscrit dans « Applications installées », prépare les listes de blocage,
// puis ouvre BoxStreamz.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::{
    fs,
    os::windows::process::CommandExt,
    path::{Path, PathBuf},
    process::Command,
    thread,
    time::{Duration, Instant},
};

use tao::{
    dpi::LogicalSize,
    event::{Event, WindowEvent},
    event_loop::{ControlFlow, EventLoopBuilder, EventLoopProxy},
    platform::windows::WindowBuilderExtWindows,
    window::{Icon, Window, WindowBuilder},
};
use wry::{WebContext, WebViewBuilder};

const APP_EXE: &[u8] = include_bytes!(env!("BOXSTREAMZ_EXE"));
const LOGO_RGBA: &[u8] = include_bytes!(env!("BOXSTREAMZ_RGBA"));
const LOGO_SVG: &str = include_str!("../../assets/logo.svg");
const UI: &str = include_str!("../ui.html");
const VERSION: &str = env!("CARGO_PKG_VERSION");
const UNINSTALL_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\BoxStreamz";
const NO_WINDOW: u32 = 0x0800_0000;

enum Ev {
    Ipc(String),
    Progress(u32, &'static str),
    Done(PathBuf),
    Fail(String),
}

fn main() {
    let event_loop = EventLoopBuilder::<Ev>::with_user_event().build();
    let proxy = event_loop.create_proxy();
    let window = WindowBuilder::new()
        .with_title("Installation de BoxStreamz")
        .with_decorations(false)
        .with_undecorated_shadow(true)
        .with_resizable(false)
        .with_inner_size(LogicalSize::new(640.0, 330.0))
        .with_window_icon(Icon::from_rgba(LOGO_RGBA.to_vec(), 256, 256).ok())
        .build(&event_loop)
        .expect("fenêtre");
    round_corners(&window);
    center(&window);

    // Profil WebView2 temporaire, effacé à la fin.
    let data = std::env::temp_dir().join("boxstreamz-setup-webview");
    let mut ctx = WebContext::new(Some(data.clone()));
    let html = UI.replace("{{VERSION}}", VERSION).replace("{{LOGO}}", LOGO_SVG);
    let ipc_proxy = proxy.clone();
    let webview = match WebViewBuilder::new_with_web_context(&mut ctx)
        .with_html(html)
        .with_background_color((247, 247, 245, 255))
        .with_ipc_handler(move |req| {
            let _ = ipc_proxy.send_event(Ev::Ipc(req.into_body()));
        })
        .build(&window)
    {
        Ok(w) => w,
        Err(_) => {
            message("BoxStreamz a besoin du composant Microsoft Edge WebView2.\n\nInstalle-le depuis https://developer.microsoft.com/microsoft-edge/webview2 puis relance l'installation.");
            return;
        }
    };

    let mut started = false;
    let mut close_at: Option<Instant> = None;
    event_loop.run(move |event, _, control_flow| {
        *control_flow = match close_at {
            Some(t) => ControlFlow::WaitUntil(t),
            None => ControlFlow::Wait,
        };
        let _ = &ctx;
        if close_at.is_some_and(|t| Instant::now() >= t) {
            let _ = fs::remove_dir_all(&data);
            *control_flow = ControlFlow::Exit;
            return;
        }
        match event {
            Event::WindowEvent { event: WindowEvent::CloseRequested, .. } => *control_flow = ControlFlow::Exit,
            Event::UserEvent(Ev::Ipc(msg)) => {
                let t = msg.split("\"t\":\"").nth(1).and_then(|s| s.split('"').next()).unwrap_or("");
                match t {
                    "ready" | "retry" if !started || t == "retry" => {
                        started = true;
                        let p = proxy.clone();
                        thread::spawn(move || match install(&p) {
                            Ok(exe) => {
                                let _ = p.send_event(Ev::Done(exe));
                            }
                            Err(e) => {
                                let _ = p.send_event(Ev::Fail(e));
                            }
                        });
                    }
                    "min" => window.set_minimized(true),
                    "close" => *control_flow = ControlFlow::Exit,
                    "drag" => {
                        let _ = window.drag_window();
                    }
                    _ => {}
                }
            }
            Event::UserEvent(Ev::Progress(p, msg)) => {
                let _ = webview.evaluate_script(&format!("ui.progress({p},{})", js_str(msg)));
            }
            Event::UserEvent(Ev::Done(exe)) => {
                let _ = webview.evaluate_script("ui.progress(100,'');ui.title('BoxStreamz est installé')");
                let _ = Command::new(&exe).current_dir(exe.parent().unwrap_or(Path::new("."))).spawn();
                close_at = Some(Instant::now() + Duration::from_millis(1400));
            }
            Event::UserEvent(Ev::Fail(e)) => {
                let _ = webview.evaluate_script(&format!("ui.fail({})", js_str(&e)));
            }
            _ => {}
        }
    });
}

fn js_str(s: &str) -> String {
    let mut o = String::from("'");
    for c in s.chars() {
        match c {
            '\'' => o.push_str("\\'"),
            '\\' => o.push_str("\\\\"),
            '\n' => o.push_str("\\n"),
            '<' => o.push_str("\\u003c"),
            c => o.push(c),
        }
    }
    o.push('\'');
    o
}

// ---------- installation ----------

fn install(p: &EventLoopProxy<Ev>) -> Result<PathBuf, String> {
    let step = |n, m| {
        let _ = p.send_event(Ev::Progress(n, m));
    };
    step(4, "Préparation…");
    let local = std::env::var_os("LOCALAPPDATA").ok_or("Dossier LOCALAPPDATA introuvable")?;
    let dir = PathBuf::from(local).join("Programs").join("BoxStreamz");
    fs::create_dir_all(&dir).map_err(|e| format!("Impossible de créer {} : {e}", dir.display()))?;
    let exe = dir.join("boxstreamz.exe");

    // Mise à jour : ferme BoxStreamz s'il est ouvert.
    let _ = Command::new("taskkill").args(["/f", "/im", "boxstreamz.exe"]).creation_flags(NO_WINDOW).status();
    step(12, "Copie des fichiers…");
    let tmp = dir.join("boxstreamz.exe.new");
    fs::write(&tmp, APP_EXE).map_err(|e| format!("Copie impossible : {e}"))?;
    let mut tries = 0;
    loop {
        match fs::rename(&tmp, &exe) {
            Ok(()) => break,
            Err(e) if tries < 20 => {
                tries += 1;
                let _ = e;
                thread::sleep(Duration::from_millis(250));
            }
            Err(_) => {
                let _ = fs::remove_file(&tmp);
                return Err("BoxStreamz est encore ouvert. Ferme-le puis réessaie.".into());
            }
        }
    }
    step(28, "Création des raccourcis…");
    if let Some(d) = known_folder(&windows::Win32::UI::Shell::FOLDERID_Programs) {
        let d = d.join("BoxStreamz");
        let _ = fs::create_dir_all(&d);
        let _ = link(&exe, &d.join("BoxStreamz.lnk"));
    }
    if let Some(d) = known_folder(&windows::Win32::UI::Shell::FOLDERID_Desktop) {
        let _ = link(&exe, &d.join("BoxStreamz.lnk"));
    }
    step(34, "Inscription dans Windows…");
    register(&exe, &dir).map_err(|e| format!("Inscription impossible : {e}"))?;
    remove_old_installer(&dir);

    // Listes de blocage (EasyList, uBlock, Brave, AdGuard…) : la barre avance pendant le téléchargement.
    step(38, "Téléchargement des listes de blocage des pubs et traqueurs…");
    let mut child = Command::new(&exe)
        .arg("--update-filters")
        .current_dir(&dir)
        .creation_flags(NO_WINDOW)
        .spawn()
        .map_err(|e| format!("Lancement impossible : {e}"))?;
    let t0 = Instant::now();
    loop {
        if child.try_wait().ok().flatten().is_some() {
            break;
        }
        // Progression qui ralentit à l'approche de 96 % (durée réelle inconnue, ~15-40 s).
        let s = t0.elapsed().as_secs_f32();
        let pct = 38.0 + 58.0 * (1.0 - (-s / 14.0).exp());
        step(pct as u32, "Téléchargement des listes de blocage des pubs et traqueurs…");
        if s > 240.0 {
            let _ = child.kill();
            break; // les listes se téléchargeront au premier lancement
        }
        thread::sleep(Duration::from_millis(300));
    }
    step(100, "");
    Ok(exe)
}

fn link(exe: &Path, lnk: &Path) -> Result<(), String> {
    let mut l = mslnk::ShellLink::new(exe).map_err(|e| e.to_string())?;
    l.set_working_dir(exe.parent().map(|d| d.to_string_lossy().into_owned()));
    l.set_icon_location(Some(exe.to_string_lossy().into_owned()));
    l.create_lnk(lnk).map_err(|e| e.to_string())
}

fn known_folder(id: &windows::core::GUID) -> Option<PathBuf> {
    use windows::Win32::UI::Shell::{KF_FLAG_DEFAULT, SHGetKnownFolderPath};
    unsafe {
        let p = SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None).ok()?;
        let s = p.to_string().ok();
        windows::Win32::System::Com::CoTaskMemFree(Some(p.0 as _));
        s.map(PathBuf::from)
    }
}

/// Entrée « Applications installées » (Paramètres Windows), pour l'utilisateur courant.
fn register(exe: &Path, dir: &Path) -> windows::core::Result<()> {
    use windows::{
        Win32::System::Registry::*,
        core::HSTRING,
    };
    unsafe {
        let mut key = HKEY::default();
        RegCreateKeyExW(
            HKEY_CURRENT_USER,
            &HSTRING::from(UNINSTALL_KEY),
            None,
            None,
            REG_OPTION_NON_VOLATILE,
            KEY_WRITE,
            None,
            &mut key,
            None,
        )
        .ok()?;
        let sz = |name: &str, val: &str| {
            let w: Vec<u16> = val.encode_utf16().chain(Some(0)).collect();
            let bytes = std::slice::from_raw_parts(w.as_ptr() as *const u8, w.len() * 2);
            let _ = RegSetValueExW(key, &HSTRING::from(name), None, REG_SZ, Some(bytes));
        };
        let dw = |name: &str, val: u32| {
            let _ = RegSetValueExW(key, &HSTRING::from(name), None, REG_DWORD, Some(&val.to_le_bytes()));
        };
        let e = exe.display().to_string();
        sz("DisplayName", "BoxStreamz");
        sz("DisplayVersion", VERSION);
        sz("Publisher", "duckysface");
        sz("DisplayIcon", &e);
        sz("InstallLocation", &dir.display().to_string());
        sz("UninstallString", &format!("\"{e}\" --uninstall"));
        sz("URLInfoAbout", "https://github.com/duckysface/boxstreamz");
        dw("NoModify", 1);
        dw("NoRepair", 1);
        dw("EstimatedSize", (APP_EXE.len() / 1024) as u32 + 90_000);
        let _ = RegCloseKey(key);
    }
    Ok(())
}

/// La version 0.1.0 était installée par Inno Setup : on retire son entrée et son désinstallateur.
pub const OLD_INNO_KEY: &str =
    r"Software\Microsoft\Windows\CurrentVersion\Uninstall\{7C1B6F0E-3B5A-4C2E-9B7D-5E1A2F4C8D31}_is1";

fn remove_old_installer(dir: &Path) {
    use windows::{
        Win32::System::Registry::{HKEY_CURRENT_USER, RegDeleteTreeW},
        core::HSTRING,
    };
    unsafe {
        let _ = RegDeleteTreeW(HKEY_CURRENT_USER, &HSTRING::from(OLD_INNO_KEY));
    }
    for f in ["unins000.exe", "unins000.dat"] {
        let _ = fs::remove_file(dir.join(f));
    }
}

// ---------- fenêtre ----------

fn round_corners(window: &Window) {
    use tao::platform::windows::WindowExtWindows;
    use windows::Win32::{
        Foundation::HWND,
        Graphics::Dwm::{DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND, DwmSetWindowAttribute},
    };
    let pref = DWMWCP_ROUND;
    unsafe {
        let _ = DwmSetWindowAttribute(
            HWND(window.hwnd() as _),
            DWMWA_WINDOW_CORNER_PREFERENCE,
            &pref as *const _ as _,
            std::mem::size_of_val(&pref) as u32,
        );
    }
}

fn center(window: &Window) {
    if let Some(m) = window.current_monitor() {
        let (ms, mp, ws) = (m.size(), m.position(), window.outer_size());
        window.set_outer_position(tao::dpi::PhysicalPosition::new(
            mp.x + (ms.width as i32 - ws.width as i32) / 2,
            mp.y + (ms.height as i32 - ws.height as i32) / 2,
        ));
    }
}

fn message(text: &str) {
    use windows::{
        Win32::UI::WindowsAndMessaging::{MB_ICONWARNING, MB_OK, MessageBoxW},
        core::{HSTRING, w},
    };
    unsafe {
        MessageBoxW(None, &HSTRING::from(text), w!("BoxStreamz"), MB_OK | MB_ICONWARNING);
    }
}
