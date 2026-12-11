//! « Installer » une app : icône récupérée sur le site, raccourcis Menu Démarrer / Bureau,
//! statistiques de blocage.
use std::{
    fs,
    io::Cursor,
    path::PathBuf,
    time::{SystemTime, UNIX_EPOCH},
};

use image::{DynamicImage, ImageFormat, imageops::FilterType};
use serde::{Deserialize, Serialize};

use crate::config::{self, AppEntry};

pub fn icon_png(id: &str) -> PathBuf {
    config::sub("icons").join(format!("{id}.png"))
}
/// Capture de la page (visuel des cartes et de la bannière du store).
pub fn thumb_jpg(id: &str) -> PathBuf {
    config::sub("thumbs").join(format!("{id}.jpg"))
}
pub fn icon_ico(id: &str) -> PathBuf {
    config::sub("icons").join(format!("{id}.ico"))
}

/// Cherche les icônes déclarées dans la page (<link rel="icon"…>), puis /favicon.ico.
fn icon_candidates(page_url: &str, html: &str) -> Vec<String> {
    let mut out: Vec<(i32, String)> = Vec::new();
    let lower = html.to_lowercase();
    let mut pos = 0;
    while let Some(i) = lower[pos..].find("<link") {
        let start = pos + i;
        let end = lower[start..].find('>').map(|e| start + e).unwrap_or(lower.len());
        let tag = &html[start..end];
        let tag_l = &lower[start..end];
        pos = end;
        let rel = attr(tag_l, "rel").unwrap_or_default();
        if !rel.contains("icon") {
            continue;
        }
        let Some(href) = attr(tag, "href") else { continue };
        if href.ends_with(".svg") || href.starts_with("data:") {
            continue;
        }
        let size: i32 = attr(tag_l, "sizes")
            .and_then(|s| s.split('x').next().and_then(|n| n.parse().ok()))
            .unwrap_or(if rel.contains("apple") { 180 } else { 32 });
        out.push((size, resolve(page_url, &href)));
    }
    out.sort_by(|a, b| b.0.cmp(&a.0));
    let mut v: Vec<String> = out.into_iter().map(|(_, u)| u).collect();
    if let Some(origin) = origin(page_url) {
        v.push(format!("{origin}/apple-touch-icon.png"));
        v.push(format!("{origin}/favicon.ico"));
    }
    v
}

fn attr(tag: &str, name: &str) -> Option<String> {
    let lower = tag.to_lowercase();
    let mut from = 0;
    while let Some(i) = lower[from..].find(name) {
        let i = from + i;
        from = i + name.len();
        let before_ok = i == 0 || lower.as_bytes()[i - 1].is_ascii_whitespace();
        let rest = tag[from..].trim_start();
        if !before_ok || !rest.starts_with('=') {
            continue;
        }
        let rest = rest[1..].trim_start();
        let (q, body) = match rest.chars().next()? {
            c @ ('"' | '\'') => (c, &rest[1..]),
            _ => (' ', rest),
        };
        let val = body.split(q).next()?.trim_end_matches('/').trim();
        return Some(val.replace("&amp;", "&"));
    }
    None
}

fn origin(url: &str) -> Option<String> {
    let scheme_end = url.find("://")? + 3;
    let rest = &url[scheme_end..];
    let host_end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    Some(url[..scheme_end + host_end].to_string())
}

fn resolve(base: &str, href: &str) -> String {
    if href.starts_with("http://") || href.starts_with("https://") {
        href.to_string()
    } else if let Some(h) = href.strip_prefix("//") {
        format!("https://{h}")
    } else if href.starts_with('/') {
        format!("{}{}", origin(base).unwrap_or_default(), href)
    } else {
        let dir = match base.rfind('/') {
            Some(i) if i > base.find("://").map(|p| p + 2).unwrap_or(0) => &base[..=i],
            _ => base,
        };
        let dir = if dir.ends_with('/') { dir.to_string() } else { format!("{dir}/") };
        format!("{dir}{href}")
    }
}

fn fetch_bytes(agent: &ureq::Agent, url: &str) -> Option<Vec<u8>> {
    let mut r = agent.get(url).call().ok()?;
    r.body_mut().with_config().limit(5 * 1024 * 1024).read_to_vec().ok()
}

fn decode_icon(bytes: &[u8]) -> Option<DynamicImage> {
    let fmt = image::guess_format(bytes).ok()?;
    let img = if fmt == ImageFormat::Ico {
        image::load(Cursor::new(bytes), ImageFormat::Ico).ok()?
    } else {
        image::load_from_memory(bytes).ok()?
    };
    (img.width() >= 16).then_some(img)
}

/// Télécharge l'icône du site et l'enregistre en PNG 256 + ICO. Renvoie true si réussi.
pub fn fetch_icon(app: &AppEntry) -> bool {
    let agent = crate::filters::agent();
    let html = agent
        .get(&app.url)
        .call()
        .ok()
        .and_then(|mut r| r.body_mut().with_config().limit(3 * 1024 * 1024).read_to_string().ok())
        .unwrap_or_default();
    for url in icon_candidates(&app.url, &html) {
        let Some(img) = fetch_bytes(&agent, &url).and_then(|b| decode_icon(&b)) else {
            continue;
        };
        let img = img.resize_exact(256, 256, FilterType::Lanczos3);
        if img.save_with_format(icon_png(&app.id), ImageFormat::Png).is_err() {
            return false;
        }
        let small = img.resize_exact(64, 64, FilterType::Lanczos3);
        let ico = fs::File::create(icon_ico(&app.id));
        if let Ok(f) = ico {
            let frames = [
                image::codecs::ico::IcoFrame::as_png(img.to_rgba8().as_raw(), 256, 256, image::ExtendedColorType::Rgba8),
                image::codecs::ico::IcoFrame::as_png(small.to_rgba8().as_raw(), 64, 64, image::ExtendedColorType::Rgba8),
            ];
            if let [Ok(a), Ok(b)] = frames {
                let _ = image::codecs::ico::IcoEncoder::new(f).encode_images(&[a, b]);
            }
        }
        return true;
    }
    false
}

// ---------- Raccourcis ----------

fn known_folder(id: &windows::core::GUID) -> Option<PathBuf> {
    use windows::Win32::UI::Shell::{KF_FLAG_DEFAULT, SHGetKnownFolderPath};
    unsafe {
        let p = SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None).ok()?;
        let s = p.to_string().ok();
        windows::Win32::System::Com::CoTaskMemFree(Some(p.0 as _));
        s.map(PathBuf::from)
    }
}

fn start_menu_dir() -> Option<PathBuf> {
    let d = known_folder(&windows::Win32::UI::Shell::FOLDERID_Programs)?.join("BoxStreamz");
    fs::create_dir_all(&d).ok()?;
    Some(d)
}

fn desktop_dir() -> Option<PathBuf> {
    known_folder(&windows::Win32::UI::Shell::FOLDERID_Desktop)
}

fn safe_file_name(name: &str) -> String {
    let s: String = name
        .chars()
        .map(|c| if "<>:\"/\\|?*".contains(c) || c.is_control() { '_' } else { c })
        .collect();
    let s = s.trim().trim_end_matches('.').to_string();
    if s.is_empty() { "App".into() } else { s }
}

fn make_link(dir: PathBuf, file_name: &str, args: Option<String>, icon: Option<PathBuf>) -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let mut link = mslnk::ShellLink::new(&exe).map_err(|e| e.to_string())?;
    link.set_arguments(args);
    if let Some(dir) = exe.parent() {
        link.set_working_dir(Some(dir.to_string_lossy().into_owned()));
    }
    link.set_icon_location(Some(
        icon.filter(|p| p.exists())
            .unwrap_or(exe)
            .to_string_lossy()
            .into_owned(),
    ));
    link.create_lnk(dir.join(format!("{}.lnk", safe_file_name(file_name))))
        .map_err(|e| e.to_string())
}

pub fn create_shortcuts(app: &AppEntry) -> Result<(), String> {
    let args = Some(format!("--app {}", app.id));
    let dir = start_menu_dir().ok_or("Menu Démarrer introuvable")?;
    make_link(dir, &app.name, args.clone(), Some(icon_ico(&app.id)))?;
    if app.desktop_shortcut {
        let desk = desktop_dir().ok_or("Bureau introuvable")?;
        make_link(desk, &app.name, args, Some(icon_ico(&app.id)))?;
    }
    Ok(())
}

pub fn remove_shortcuts(app: &AppEntry) {
    let file = format!("{}.lnk", safe_file_name(&app.name));
    if let Some(d) = start_menu_dir() {
        let _ = fs::remove_file(d.join(&file));
    }
    if let Some(d) = desktop_dir() {
        let _ = fs::remove_file(d.join(&file));
    }
}

/// Raccourci du store lui-même (Menu Démarrer).
pub fn create_store_shortcut() {
    if let Some(d) = start_menu_dir() {
        let _ = make_link(d, "BoxStreamz", None, None);
    }
}

/// Clé « Applications installées » de Windows (écrite par l'installateur).
pub const UNINSTALL_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\BoxStreamz";

/// `boxstreamz.exe --uninstall` : lancé par Windows (Paramètres > Applications).
/// Retire raccourcis, apps installées, données et le programme lui-même.
pub fn uninstall_all() {
    use windows::{
        Win32::{
            System::Registry::{HKEY_CURRENT_USER, RegDeleteTreeW},
            UI::WindowsAndMessaging::{IDYES, MB_ICONQUESTION, MB_YESNO, MessageBoxW},
        },
        core::{HSTRING, w},
    };
    let answer = unsafe {
        MessageBoxW(
            None,
            w!("Désinstaller BoxStreamz ?\n\nToutes les apps installées avec BoxStreamz, leurs raccourcis et leurs données (cookies, connexions) seront supprimés."),
            w!("BoxStreamz"),
            MB_YESNO | MB_ICONQUESTION,
        )
    };
    if answer != IDYES {
        return;
    }
    let me = std::process::id();
    let _ = std::process::Command::new("taskkill")
        .args(["/f", "/im", "boxstreamz.exe", "/fi", &format!("PID ne {me}")])
        .creation_flags_no_window()
        .status();

    for app in &config::Store::load().apps {
        remove_shortcuts(app);
    }
    if let Some(d) = known_folder(&windows::Win32::UI::Shell::FOLDERID_Programs) {
        let _ = fs::remove_dir_all(d.join("BoxStreamz"));
    }
    if let Some(d) = desktop_dir() {
        let _ = fs::remove_file(d.join("BoxStreamz.lnk"));
    }
    unsafe {
        let _ = RegDeleteTreeW(HKEY_CURRENT_USER, &HSTRING::from(UNINSTALL_KEY));
        // Entrée laissée par l'ancien installateur (0.1.0, Inno Setup).
        let _ = RegDeleteTreeW(
            HKEY_CURRENT_USER,
            &HSTRING::from(r"Software\Microsoft\Windows\CurrentVersion\Uninstall\{7C1B6F0E-3B5A-4C2E-9B7D-5E1A2F4C8D31}_is1"),
        );
    }
    let _ = fs::remove_dir_all(config::root());

    // Le programme ne peut pas s'effacer lui-même pendant qu'il tourne : un cmd détaché s'en charge
    // juste après, seulement s'il est bien dans son dossier d'installation.
    if let Some(dir) = std::env::current_exe().ok().and_then(|e| e.parent().map(PathBuf::from)) {
        let s = dir.to_string_lossy().to_lowercase();
        if s.ends_with(r"\programs\boxstreamz") {
            let _ = std::process::Command::new("cmd")
                .args(["/c", &format!("timeout /t 2 /nobreak >nul & rd /s /q \"{}\"", dir.display())])
                .creation_flags_no_window()
                .spawn();
        }
    }
}

trait NoWindow {
    fn creation_flags_no_window(&mut self) -> &mut Self;
}
impl NoWindow for std::process::Command {
    fn creation_flags_no_window(&mut self) -> &mut Self {
        use std::os::windows::process::CommandExt;
        self.creation_flags(0x0800_0000) // CREATE_NO_WINDOW
    }
}

pub fn uninstall(app: &AppEntry) {
    remove_shortcuts(app);
    let _ = fs::remove_file(icon_png(&app.id));
    let _ = fs::remove_file(icon_ico(&app.id));
    let _ = fs::remove_file(stats_path(&app.id));
    let _ = fs::remove_file(thumb_jpg(&app.id));
    let _ = fs::remove_file(blocked_path(&app.id));
    let _ = fs::remove_file(session_path(&app.id));
    let _ = fs::remove_dir_all(config::sub("profiles").join(&app.id));
}

// ---------- Dernière page ouverte ----------

fn session_path(id: &str) -> PathBuf {
    config::sub("sessions").join(format!("{id}.txt"))
}
pub fn load_last_url(id: &str) -> Option<String> {
    fs::read_to_string(session_path(id)).ok().map(|s| s.trim().to_string()).filter(|s| !s.is_empty())
}
pub fn save_last_url(id: &str, url: &str) {
    let _ = fs::write(session_path(id), url);
}

// ---------- Journal des liens bloqués ----------

/// Un élément bloqué : `kind` = "request" (pub, traqueur), "popup" (nouvelle fenêtre ou onglet), "redirect".
#[derive(Serialize, Deserialize, Clone)]
pub struct BlockedEntry {
    pub t: u64,
    pub kind: String,
    pub url: String,
}

/// Nombre maximal d'entrées gardées par app (les plus récentes).
const BLOCKED_MAX: usize = 400;

fn blocked_path(id: &str) -> PathBuf {
    config::sub("blocked").join(format!("{id}.json"))
}

pub fn load_blocked(id: &str) -> Vec<BlockedEntry> {
    fs::read_to_string(blocked_path(id))
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

pub fn append_blocked(id: &str, new: &[BlockedEntry]) {
    if new.is_empty() {
        return;
    }
    let mut all = load_blocked(id);
    for e in new {
        // Une même adresse bloquée en boucle n'occupe qu'une ligne (la plus récente).
        all.retain(|x| !(x.kind == e.kind && x.url == e.url));
        all.push(e.clone());
    }
    let skip = all.len().saturating_sub(BLOCKED_MAX);
    let _ = fs::write(blocked_path(id), serde_json::to_string(&all[skip..]).unwrap_or_default());
}

pub fn clear_blocked(id: &str) {
    let _ = fs::remove_file(blocked_path(id));
}

// ---------- Statistiques ----------

#[derive(Serialize, Deserialize, Default, Clone)]
pub struct Stats {
    pub blocked_requests: u64,
    pub blocked_redirects: u64,
    pub blocked_popups: u64,
    pub opens: u64,
    pub last_used: u64,
}

fn stats_path(id: &str) -> PathBuf {
    config::sub("stats").join(format!("{id}.json"))
}

impl Stats {
    pub fn load(id: &str) -> Stats {
        fs::read_to_string(stats_path(id))
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }
    pub fn save(&self, id: &str) {
        let _ = fs::write(stats_path(id), serde_json::to_string(self).unwrap());
    }
}

pub fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}
