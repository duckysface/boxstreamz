// Rend assets/logo.svg en icône Windows (ICO multi-tailles) + PNG 256 pour la fenêtre,
// puis intègre l'icône dans l'exe.
use std::{env, fs, path::PathBuf};

use image::codecs::ico::{IcoEncoder, IcoFrame};
use resvg::{tiny_skia, usvg};

fn render(tree: &usvg::Tree, size: u32) -> Vec<u8> {
    let mut pixmap = tiny_skia::Pixmap::new(size, size).unwrap();
    let s = size as f32 / tree.size().width().max(tree.size().height());
    resvg::render(tree, tiny_skia::Transform::from_scale(s, s), &mut pixmap.as_mut());
    // tiny-skia stocke en RGBA prémultiplié : on dé-prémultiplie pour l'ICO/PNG.
    pixmap
        .pixels()
        .iter()
        .flat_map(|p| {
            let c = p.demultiply();
            [c.red(), c.green(), c.blue(), c.alpha()]
        })
        .collect()
}

fn main() {
    println!("cargo:rerun-if-changed=assets/logo.svg");
    let out = PathBuf::from(env::var("OUT_DIR").unwrap());
    let svg = fs::read_to_string("assets/logo.svg").unwrap();
    let tree = usvg::Tree::from_str(&svg, &usvg::Options::default(), &usvg::Resolvers::default()).unwrap();

    let frames: Vec<IcoFrame> = [16u32, 24, 32, 48, 64, 128, 256]
        .iter()
        .map(|&s| IcoFrame::as_png(&render(&tree, s), s, s, image::ExtendedColorType::Rgba8).unwrap())
        .collect();
    let ico_path = out.join("boxstreamz.ico");
    IcoEncoder::new(fs::File::create(&ico_path).unwrap())
        .encode_images(&frames)
        .unwrap();

    // RGBA brut 256x256 pour l'icône de fenêtre (include_bytes! dans le code)
    fs::write(out.join("logo_256.rgba"), render(&tree, 256)).unwrap();

    if env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut res = winresource::WindowsResource::new();
        res.set_icon(ico_path.to_str().unwrap());
        res.set("ProductName", "BoxStreamz");
        res.set("FileDescription", "BoxStreamz");
        res.compile().unwrap();
    }
}
