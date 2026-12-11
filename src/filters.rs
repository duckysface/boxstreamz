//! Listes de filtres (pubs + traqueurs + malveillants) et moteur adblock (celui de Brave).
//! Les listes sont téléchargées puis compilées dans `filters/engine.dat` pour un chargement rapide.
use std::{
    fs,
    time::{Duration, SystemTime},
};

use adblock::{
    Engine, FilterSet,
    lists::{FilterFormat, ParseOptions},
};

use crate::config;

pub const LISTS: &[(&str, &str, FilterFormat)] = &[
    ("easylist", "https://easylist.to/easylist/easylist.txt", FilterFormat::Standard),
    ("easyprivacy", "https://easylist.to/easylist/easyprivacy.txt", FilterFormat::Standard),
    ("ublock-filters", "https://ublockorigin.github.io/uAssets/filters/filters.txt", FilterFormat::Standard),
    ("ublock-privacy", "https://ublockorigin.github.io/uAssets/filters/privacy.txt", FilterFormat::Standard),
    ("ublock-badware", "https://ublockorigin.github.io/uAssets/filters/badware.txt", FilterFormat::Standard),
    ("ublock-unbreak", "https://ublockorigin.github.io/uAssets/filters/unbreak.txt", FilterFormat::Standard),
    ("ublock-quick-fixes", "https://ublockorigin.github.io/uAssets/filters/quick-fixes.txt", FilterFormat::Standard),
    ("ublock-resource-abuse", "https://ublockorigin.github.io/uAssets/filters/resource-abuse.txt", FilterFormat::Standard),
    // Listes propres à Brave (Shields)
    ("brave-specific", "https://raw.githubusercontent.com/brave/adblock-lists/master/brave-lists/brave-specific.txt", FilterFormat::Standard),
    ("brave-firstparty", "https://raw.githubusercontent.com/brave/adblock-lists/master/brave-lists/brave-firstparty.txt", FilterFormat::Standard),
    ("brave-unbreak", "https://raw.githubusercontent.com/brave/adblock-lists/master/brave-unbreak.txt", FilterFormat::Standard),
    // AdGuard : base, protection contre le pistage, pop-ups, français
    ("adguard-base", "https://filters.adtidy.org/extension/ublock/filters/2.txt", FilterFormat::Standard),
    ("adguard-tracking", "https://filters.adtidy.org/extension/ublock/filters/3.txt", FilterFormat::Standard),
    ("adguard-popups", "https://filters.adtidy.org/extension/ublock/filters/19.txt", FilterFormat::Standard),
    ("adguard-french", "https://filters.adtidy.org/extension/ublock/filters/16.txt", FilterFormat::Standard),
    ("liste-fr", "https://easylist-downloads.adblockplus.org/liste_fr.txt", FilterFormat::Standard),
    // Domaines malveillants, bannières cookies
    ("urlhaus", "https://malware-filter.gitlab.io/malware-filter/urlhaus-filter-ag.txt", FilterFormat::Standard),
    ("fanboy-cookies", "https://secure.fanboy.co.nz/fanboy-cookiemonster.txt", FilterFormat::Standard),
    ("peter-lowe", "https://pgl.yoyo.org/adservers/serverlist.php?hostformat=hosts&showintro=0&mimetype=plaintext", FilterFormat::Hosts),
];

/// Scriptlets et ressources de remplacement de Brave (pour les règles `+js(...)` et `$redirect`).
const RESOURCES_URL: &str = "https://raw.githubusercontent.com/brave/adblock-resources/master/dist/resources.json";

fn resources_path() -> std::path::PathBuf {
    config::sub("filters").join("resources.json")
}

fn load_resources(engine: &mut Engine) {
    if let Some(res) = fs::read_to_string(resources_path())
        .ok()
        .and_then(|s| serde_json::from_str::<Vec<adblock::resources::Resource>>(&s).ok())
    {
        engine.use_resources(res);
    }
}

/// Liste minimale intégrée, utilisée tant que les vraies listes n'ont pas été téléchargées.
const BUILTIN: &str = include_str!("../assets/builtin-filters.txt");

const MAX_AGE: Duration = Duration::from_secs(4 * 24 * 3600);

fn engine_path() -> std::path::PathBuf {
    config::sub("filters").join("engine.dat")
}

pub fn agent() -> ureq::Agent {
    ureq::Agent::new_with_config(
        ureq::Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(30)))
            .user_agent("BoxStreamz/0.1")
            .build(),
    )
}

/// Télécharge toutes les listes et recompile le moteur. Renvoie (listes OK, nb total).
pub fn update() -> Result<(usize, usize), String> {
    let agent = agent();
    let dir = config::sub("filters");
    let mut set = FilterSet::new(false);
    set.add_filter_list(BUILTIN.to_string(), ParseOptions::default());
    let mut ok = 0;
    if let Ok(mut r) = agent.get(RESOURCES_URL).call() {
        if let Ok(t) = r.body_mut().with_config().limit(20 * 1024 * 1024).read_to_string() {
            if serde_json::from_str::<Vec<adblock::resources::Resource>>(&t).is_ok() {
                let _ = fs::write(resources_path(), t);
            }
        }
    }
    for (name, url, format) in LISTS {
        let text = agent.get(*url).call().map_err(|e| e.to_string()).and_then(|mut r| {
            r.body_mut()
                .with_config()
                .limit(40 * 1024 * 1024)
                .read_to_string()
                .map_err(|e| e.to_string())
        });
        let path = dir.join(format!("{name}.txt"));
        let text = match text {
            Ok(t) if t.len() > 1000 => {
                let _ = fs::write(&path, &t);
                ok += 1;
                t
            }
            // Échec réseau : on garde l'ancienne copie si elle existe.
            _ => match fs::read_to_string(&path) {
                Ok(t) => t,
                Err(_) => continue,
            },
        };
        set.add_filter_list(
            text,
            ParseOptions {
                format: *format,
                ..ParseOptions::default()
            },
        );
    }
    let engine = Engine::new_with_filter_set(set);
    fs::write(engine_path(), engine.serialize()).map_err(|e| e.to_string())?;
    Ok((ok, LISTS.len()))
}

pub fn needs_update() -> bool {
    fs::metadata(engine_path())
        .and_then(|m| m.modified())
        .map(|t| SystemTime::now().duration_since(t).unwrap_or_default() > MAX_AGE)
        .unwrap_or(true)
}

pub fn last_update() -> Option<SystemTime> {
    fs::metadata(engine_path()).and_then(|m| m.modified()).ok()
}

/// Charge le moteur compilé ; à défaut, la liste intégrée.
pub fn load() -> Engine {
    if let Ok(bytes) = fs::read(engine_path()) {
        let mut engine = Engine::default();
        if engine.deserialize(&bytes).is_ok() {
            load_resources(&mut engine);
            return engine;
        }
    }
    let mut set = FilterSet::new(false);
    set.add_filter_list(BUILTIN.to_string(), ParseOptions::default());
    let mut engine = Engine::new_with_filter_set(set);
    load_resources(&mut engine);
    engine
}

#[cfg(test)]
mod tests {
    use adblock::request::Request;

    #[test]
    fn engine_blocks_ads_and_trackers() {
        let e = super::load();
        let b = |u: &str, t: &str| e.check_network_request(&Request::new(u, "https://site-exemple.com/", t, "get").unwrap()).should_block();
        assert!(b("https://securepubads.g.doubleclick.net/tag/js/gpt.js", "script"));
        assert!(b("https://www.google-analytics.com/analytics.js", "script"));
        assert!(b("https://www.googletagmanager.com/gtm.js?id=GTM-X", "script"));
        assert!(!b("https://site-exemple.com/app.js", "script"));
        assert!(!b("https://cdn.jsdelivr.net/npm/vue@3/dist/vue.global.js", "script"));
        let c = e.url_cosmetic_resources("https://www.youtube.com/");
        println!("hide selectors youtube: {}", c.hide_selectors.len());
        let g = e.hidden_class_id_selectors(["ad-banner", "adsbox"], ["ad_unit"], &c.exceptions);
        println!("generic: {g:?}");
    }

    #[test]
    fn domains() {
        use crate::config::{host_of, site_of, normalize_url};
        assert_eq!(site_of("www.video.exemple.co.uk"), "exemple.co.uk");
        assert_eq!(host_of("https://User@Sub.Ex.com:8080/a?b"), Some("sub.ex.com".into()));
        assert_eq!(normalize_url("exemple.com").as_deref(), Some("https://exemple.com"));
        assert!(normalize_url("pas un lien").is_none());
    }
}
