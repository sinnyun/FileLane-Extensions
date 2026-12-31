mod fonts;
use filelane_extension_sdk::{run, Request};
use resvg::{tiny_skia, usvg};
use std::sync::{atomic::{AtomicBool, Ordering}, Arc};

fn render(req: &Request) -> Result<Vec<u8>, String> {
    let source = req.source()?;
    let xml = std::str::from_utf8(&source).map_err(|_| "Only UTF-8 SVG is supported")?;
    let blocked = Arc::new(AtomicBool::new(false));
    let mut options = usvg::Options::default();
    // No file or network links (including references relative to CWD).
    let flag = Arc::clone(&blocked);
    options.image_href_resolver.resolve_string = Box::new(move |_, _| {
        flag.store(true, Ordering::Relaxed);
        None
    });
    // This minimal static-vector plugin supports no embedded raster/sub-SVG;
    // refuse instead of returning a misleading partial artwork.
    let flag = Arc::clone(&blocked);
    options.image_href_resolver.resolve_data = Box::new(move |_, _, _| {
        flag.store(true, Ordering::Relaxed);
        None
    });
    fonts::configure(&mut options);
    let tree = usvg::Tree::from_str(xml.trim_start_matches('\u{feff}'), &options).map_err(|e| format!("Invalid SVG: {e}"))?;
    if blocked.load(Ordering::Relaxed) {
        return Err("External or embedded image references are unsupported in this static-vector renderer".into());
    }
    let original = tree.size();
    let (width, height, scale) = req.fit(original.width() as f64, original.height() as f64, true)?;
    let mut pixmap = tiny_skia::Pixmap::new(width, height).ok_or("Cannot allocate PNG buffer")?;
    resvg::render(&tree, tiny_skia::Transform::from_scale(scale as f32, scale as f32), &mut pixmap.as_mut());
    pixmap.encode_png().map_err(|e| e.to_string())
}
fn main() { run(render); }
