//! V3 neutral mesh output. Execution remains a single bounded file request.
use super::{
    emit, read_bounded, render_media, render_report, request, Report, ReportRequest, Request,
    MAX_MEDIA_SOURCE,
};
use serde::Deserialize;
use serde_json::{json, Value};
use std::{fs::OpenOptions, io::Write, path::PathBuf};

pub const MAX_TRIANGLES: usize = 250_000;
pub const MAX_MESH_BYTES: usize = 12 + MAX_TRIANGLES * 84;
pub const MESH_MAGIC: &[u8; 8] = b"FLMESH01";

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ModelRequest {
    pub protocol_version: u32,
    pub operation: String,
    pub path: PathBuf,
    pub output_path: PathBuf,
}

impl ModelRequest {
    pub fn source(&self) -> Result<Vec<u8>, String> {
        read_bounded(&self.path, MAX_MEDIA_SOURCE, None)
    }
    fn validate(&self) -> Result<(), String> {
        if !matches!(self.protocol_version, 3 | 4)
            || self.operation != "model"
            || !self.path.is_absolute()
            || !self.path.is_file()
            || !self.output_path.is_absolute()
            || self.output_path.extension().and_then(|e| e.to_str()) != Some("flmesh")
            || self.output_path.exists()
            || !self.output_path.parent().is_some_and(|p| p.is_dir())
        {
            return Err(
                "Invalid model request: requires protocol 3 or 4 and an unused absolute .flmesh output"
                    .into(),
            );
        }
        Ok(())
    }
}

pub fn validate_mesh(data: &[u8]) -> Result<(), String> {
    if data.len() < 12 || data.len() > MAX_MESH_BYTES || &data[..8] != MESH_MAGIC {
        return Err("Invalid neutral mesh header or size".into());
    }
    let count = u32::from_le_bytes(data[8..12].try_into().unwrap()) as usize;
    if !(1..=MAX_TRIANGLES).contains(&count) || data.len() != 12 + count * 84 {
        return Err("Invalid neutral mesh triangle count or length".into());
    }
    for vertex in data[12..].chunks_exact(28) {
        let mut numbers = [0.0; 6];
        for (i, bytes) in vertex[..24].chunks_exact(4).enumerate() {
            numbers[i] = f32::from_le_bytes(bytes.try_into().unwrap());
        }
        let norm = numbers[3..].iter().map(|v| v * v).sum::<f32>();
        if numbers.iter().any(|v| !v.is_finite() || v.abs() > 1.0)
            || !(0.81..=1.21).contains(&norm)
            || vertex[27] != 255
        {
            return Err("Invalid neutral mesh position, normal or color".into());
        }
    }
    Ok(())
}

fn render_model(
    value: Value,
    handler: impl FnOnce(&ModelRequest) -> Result<Vec<u8>, String>,
) -> Result<Value, String> {
    let req: ModelRequest = serde_json::from_value(value).map_err(|e| e.to_string())?;
    req.validate()?;
    let mesh = handler(&req)?;
    if req.protocol_version == 4 {
        validate_mesh_v4(&mesh)?;
    } else {
        validate_mesh(&mesh)?;
    }
    let mut out = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&req.output_path)
        .map_err(|e| e.to_string())?;
    out.write_all(&mesh)
        .and_then(|_| out.flush())
        .map_err(|e| e.to_string())?;
    Ok(json!({"ok":true}))
}

/// Mixed V1 PNG, V2 read-only report, V3/V4 model. Previous SDK entry points unchanged.
pub fn run_model_extension(
    media: impl FnOnce(&Request) -> Result<Vec<u8>, String>,
    report: impl FnOnce(&ReportRequest) -> Result<Report, String>,
    model: impl FnOnce(&ModelRequest) -> Result<Vec<u8>, String>,
) {
    emit(request().and_then(
        |value| match value.get("protocolVersion").and_then(Value::as_u64) {
            Some(1) => render_media(value, media),
            Some(2) => render_report(value, report),
            Some(3 | 4) => render_model(value, model),
            _ => Err("Unsupported protocol version".into()),
        },
    ));
}

/// FLMESH02 rich material/UV payload. Host validates it independently.
pub fn validate_mesh_v4(data: &[u8]) -> Result<(), String> {
    if data.len() < 24 || data.len() > 64 * 1024 * 1024 || &data[..8] != b"FLMESH02" {
        return Err("Invalid rich mesh header/size".into());
    }
    let u32_at =
        |row: &[u8], i: usize| u32::from_le_bytes(row[i..i + 4].try_into().unwrap()) as usize;
    let f32_at = |row: &[u8], i: usize| f32::from_le_bytes(row[i..i + 4].try_into().unwrap());
    let (n, m, t) = (u32_at(data, 8), u32_at(data, 12), u32_at(data, 16));
    if !(1..=250_000).contains(&n) || !(1..=128).contains(&m) || t > 32 || u32_at(data, 20) != 0 {
        return Err("Invalid rich mesh count".into());
    }
    let vert = 24 + m * 24;
    let images = vert + n * 108;
    if images > data.len() {
        return Err("Truncated rich mesh".into());
    }
    let mut expected = 0usize;
    for row in data[24..vert].chunks_exact(24) {
        let (first, count, tex) = (u32_at(row, 0), u32_at(row, 4), u32_at(row, 8));
        if first != expected
            || count == 0
            || count > n - expected
            || (tex != u32::MAX as usize && tex >= t)
            || !(0.0..=1.0).contains(&f32_at(row, 12))
            || !(0.0..=1.0).contains(&f32_at(row, 16))
            || row[23] != 255
        {
            return Err("Invalid rich material run".into());
        }
        expected += count;
    }
    if expected != n {
        return Err("Material runs do not cover mesh".into());
    }
    for v in data[vert..images].chunks_exact(36) {
        let xyz: [f32; 6] = std::array::from_fn(|i| f32_at(v, i * 4));
        let norm = xyz[3..].iter().map(|f| f * f).sum::<f32>();
        if xyz.iter().any(|f| !f.is_finite() || f.abs() > 1.0)
            || !(0.81..=1.21).contains(&norm)
            || [24, 28]
                .iter()
                .map(|i| f32_at(v, *i))
                .any(|f| !f.is_finite() || f.abs() > 8192.)
            || v[35] != 255
        {
            return Err("Invalid rich mesh vertex".into());
        }
    }
    let mut offset = images;
    let mut pixels = 0usize;
    for _ in 0..t {
        if offset + 8 > data.len() {
            return Err("Truncated texture header".into());
        }
        let (w, h) = (u32_at(data, offset), u32_at(data, offset + 4));
        if !(1..=2048).contains(&w) || !(1..=2048).contains(&h) {
            return Err("Texture dimension limit exceeded".into());
        }
        let len = w * h * 4;
        pixels += len;
        offset += 8 + len;
        if pixels > 32 * 1024 * 1024 || offset > data.len() {
            return Err("Texture payload limit exceeded".into());
        }
    }
    if offset != data.len() {
        return Err("Unexpected trailing mesh bytes".into());
    }
    Ok(())
}
