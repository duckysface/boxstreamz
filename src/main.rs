// BoxStreamz : installe des sites comme apps Windows, sans pubs, redirections, pop-ups ni traqueurs.
//
//   boxstreamz.exe              -> le store (liste des apps)
//   boxstreamz.exe --app <id>   -> ouvre l'app <id> dans sa propre fenêtre
//   boxstreamz.exe --update-filters
//   boxstreamz.exe --uninstall      -> désinstallation complète (appelée par Windows)
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod config;
mod filters;
mod install;
mod instance;
mod store;
mod webapp;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let result = match args.first().map(String::as_str) {
        Some("--app") => {
            let id = args.get(1).cloned().unwrap_or_default();
            match config::Store::load().get(&id).cloned() {
                Some(app) => webapp::run(app),
                None => {
                    eprintln!("App inconnue : {id}");
                    store::run()
                }
            }
        }
        Some("--uninstall") => {
            install::uninstall_all();
            return;
        }
        Some("--update-filters") => {
            match filters::update() {
                Ok((ok, n)) => println!("Listes de filtres : {ok}/{n} téléchargées"),
                Err(e) => eprintln!("Échec : {e}"),
            }
            return;
        }
        _ => store::run(),
    };
    if let Err(e) = result {
        eprintln!("Erreur : {e}");
        std::process::exit(1);
    }
}
