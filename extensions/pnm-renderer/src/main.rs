use filelane_extension_sdk::{run, Request};
use image::{imageops::FilterType, ImageFormat, ImageReader, Limits};
use std::io::Cursor;

fn render(req: &Request) -> Result<Vec<u8>, String> {
    let mut reader = ImageReader::with_format(Cursor::new(req.source()?), ImageFormat::Pnm);
    let mut limits = Limits::default();
    limits.max_image_width = Some(8192);
    limits.max_image_height = Some(8192);
    limits.max_alloc = Some(128 * 1024 * 1024);
    reader.limits(limits);
    let source = reader.decode().map_err(|e| format!("Invalid or unsupported Netpbm: {e}"))?;
    let (width, height, _) = req.fit(source.width() as f64, source.height() as f64, false)?;
    let rendered = source.resize_exact(width, height, FilterType::Nearest);
    let mut bytes = Cursor::new(Vec::new());
    rendered.write_to(&mut bytes, ImageFormat::Png).map_err(|e| e.to_string())?;
    Ok(bytes.into_inner())
}
fn main() { run(render); }
