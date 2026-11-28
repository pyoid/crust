//! Renders the Crust logo SVG to the app's icon files.
//!
//! cargo run --example render_icon -- <logo.svg> <out dir>
//!
//! Writes `crust.ico` (16 to 256 px, PNG entries) and `crust-<size>.png`.

use std::path::PathBuf;

const ICO_SIZES: [u32; 7] = [16, 24, 32, 48, 64, 128, 256];
const PNG_SIZES: [u32; 3] = [64, 256, 512];

fn render(tree: &resvg::usvg::Tree, size: u32) -> Vec<u8> {
    let mut pixmap = resvg::tiny_skia::Pixmap::new(size, size).expect("icon size");
    let scale = size as f32 / tree.size().width();
    resvg::render(tree, resvg::tiny_skia::Transform::from_scale(scale, scale), &mut pixmap.as_mut());
    pixmap.encode_png().expect("encode png")
}

/// An .ico whose entries are PNGs (supported since Windows Vista).
fn ico(images: &[(u32, Vec<u8>)]) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(&[0, 0, 1, 0]);
    out.extend_from_slice(&(images.len() as u16).to_le_bytes());
    let mut offset = 6 + 16 * images.len() as u32;
    for (size, png) in images {
        let side = if *size >= 256 { 0 } else { *size as u8 };
        out.extend_from_slice(&[side, side, 0, 0]);
        out.extend_from_slice(&1u16.to_le_bytes()); // colour planes
        out.extend_from_slice(&32u16.to_le_bytes()); // bits per pixel
        out.extend_from_slice(&(png.len() as u32).to_le_bytes());
        out.extend_from_slice(&offset.to_le_bytes());
        offset += png.len() as u32;
    }
    for (_, png) in images {
        out.extend_from_slice(png);
    }
    out
}

fn main() {
    let mut args = std::env::args().skip(1);
    let svg = PathBuf::from(args.next().expect("logo.svg"));
    let out = PathBuf::from(args.next().expect("out dir"));
    let data = std::fs::read(&svg).expect("read svg");
    let tree = resvg::usvg::Tree::from_data(&data, &resvg::usvg::Options::default()).expect("parse svg");
    std::fs::create_dir_all(&out).expect("out dir");

    let entries: Vec<(u32, Vec<u8>)> = ICO_SIZES.iter().map(|&size| (size, render(&tree, size))).collect();
    let icon = ico(&entries);
    assert_eq!(&icon[..4], &[0, 0, 1, 0]);
    std::fs::write(out.join("crust.ico"), icon).expect("write ico");
    for size in PNG_SIZES {
        std::fs::write(out.join(format!("crust-{size}.png")), render(&tree, size)).expect("write png");
    }
    println!("wrote crust.ico and {} PNGs to {}", PNG_SIZES.len(), out.display());
}
