//! Liste des apps enregistrées et dossiers de données (%APPDATA%\BoxStreamz).
use std::{fs, path::PathBuf};

use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct AppEntry {
    pub id: String,
    pub name: String,
    pub url: String,
    /// Domaines supplémentaires autorisés pour la navigation (ex. connexion via un autre domaine).
    #[serde(default)]
    pub extra_domains: Vec<String>,
    #[serde(default)]
    pub desktop_shortcut: bool,
    #[serde(default)]
    pub favorite: bool,
}

#[derive(Serialize, Deserialize, Default)]
pub struct Store {
    pub apps: Vec<AppEntry>,
}

pub fn root() -> PathBuf {
    let base = std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    let p = base.join("BoxStreamz");
    let _ = fs::create_dir_all(&p);
    p
}

pub fn sub(name: &str) -> PathBuf {
    let p = root().join(name);
    let _ = fs::create_dir_all(&p);
    p
}

fn store_path() -> PathBuf {
    root().join("apps.json")
}

impl Store {
    pub fn load() -> Store {
        fs::read_to_string(store_path())
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }

    pub fn save(&self) -> std::io::Result<()> {
        let tmp = store_path().with_extension("json.tmp");
        fs::write(&tmp, serde_json::to_string_pretty(self).unwrap())?;
        fs::rename(tmp, store_path())
    }

    pub fn get(&self, id: &str) -> Option<&AppEntry> {
        self.apps.iter().find(|a| a.id == id)
    }
}

/// Identifiant de fichier sûr à partir du nom ("Mon App!" -> "mon-app"), unique dans le store.
pub fn make_id(store: &Store, name: &str) -> String {
    let mut base: String = name
        .to_lowercase()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect();
    while base.contains("--") {
        base = base.replace("--", "-");
    }
    let base = base.trim_matches('-').to_string();
    let base = if base.is_empty() { "app".to_string() } else { base };
    let mut id = base.clone();
    let mut n = 2;
    while store.get(&id).is_some() {
        id = format!("{base}-{n}");
        n += 1;
    }
    id
}

/// Normalise une URL saisie ("exemple.com" -> "https://exemple.com/").
pub fn normalize_url(input: &str) -> Option<String> {
    let s = input.trim();
    if s.is_empty() || s.chars().any(char::is_whitespace) {
        return None;
    }
    let s = if s.starts_with("http://") || s.starts_with("https://") {
        s.to_string()
    } else {
        format!("https://{s}")
    };
    host_of(&s).map(|_| s)
}

/// Hôte d'une URL http(s), en minuscules, sans port.
pub fn host_of(url: &str) -> Option<String> {
    let rest = url
        .strip_prefix("https://")
        .or_else(|| url.strip_prefix("http://"))?;
    let authority = rest.split(['/', '?', '#']).next()?;
    let authority = authority.rsplit('@').next()?;
    let host = if authority.starts_with('[') {
        authority.split(']').next()?.trim_start_matches('[')
    } else {
        authority.split(':').next()?
    };
    if host.is_empty() || !host.contains('.') && host != "localhost" {
        return None;
    }
    Some(host.to_lowercase())
}

/// Domaine enregistrable (eTLD+1) : "www.video.exemple.co.uk" -> "exemple.co.uk".
pub fn site_of(host: &str) -> String {
    let url = format!("https://{host}/");
    adblock::url_parser::parse_url(&url)
        .map(|p| p.domain().to_string())
        .filter(|d| !d.is_empty())
        .unwrap_or_else(|| host.to_string())
}
