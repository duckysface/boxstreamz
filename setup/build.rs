// L'installateur embarque l'exe de BoxStreamz, son icône et le logo en RGBA 256x256.
// Chemins fournis par installer/build.ps1 : BOXSTREAMZ_EXE, BOXSTREAMZ_ICO, BOXSTREAMZ_RGBA.
use std::env;

fn main() {
    for k in ["BOXSTREAMZ_EXE", "BOXSTREAMZ_ICO", "BOXSTREAMZ_RGBA"] {
        println!("cargo:rerun-if-env-changed={k}");
        let p = env::var(k).unwrap_or_else(|_| panic!("{k} manquant : lancer installer/build.ps1"));
        println!("cargo:rerun-if-changed={p}");
    }
    println!("cargo:rerun-if-changed=ui.html");
    if env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut res = winresource::WindowsResource::new();
        res.set_icon(&env::var("BOXSTREAMZ_ICO").unwrap());
        res.set("ProductName", "BoxStreamz");
        res.set("FileDescription", "Installation de BoxStreamz");
        res.compile().unwrap();
    }
}
