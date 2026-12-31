//! FileLane local worker protocols. V1 media stays compatible; V2 adds typed read-only reports.
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    fs::{File, OpenOptions},
    io::{self, Read, Write},
    path::{Path, PathBuf},
};

pub const PROTOCOL_VERSION: u32 = 1;
pub const REPORT_PROTOCOL_VERSION: u32 = 2;
pub const MAX_DIMENSION: u32 = 2048;
const MAX_REQUEST: u64 = 64 * 1024;
const MAX_MEDIA_SOURCE: u64 = 48 * 1024 * 1024;
const MAX_REPORT_SOURCE: u64 = 512 * 1024 * 1024;
const MAX_PNG: usize = 32 * 1024 * 1024;
const MAX_REPLY: usize = 64 * 1024;

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Request {
    pub protocol_version: u32,
    pub operation: String,
    pub path: PathBuf,
    pub output_path: PathBuf,
    pub max_width: u32,
    pub max_height: u32,
}

impl Request {
    fn validate(&self) -> Result<(), String> {
        if self.protocol_version != PROTOCOL_VERSION {
            return Err("Unsupported media protocol version".into());
        }
        if !matches!(self.operation.as_str(), "thumbnail" | "preview") {
            return Err("Unsupported media operation".into());
        }
        if !(1..=MAX_DIMENSION).contains(&self.max_width)
            || !(1..=MAX_DIMENSION).contains(&self.max_height)
        {
            return Err(format!("Invalid output dimensions (1..={MAX_DIMENSION})"));
        }
        if !self.path.is_absolute() || !self.output_path.is_absolute() {
            return Err("Input and host output must be absolute paths".into());
        }
        if !self.output_path.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("png")) {
            return Err("Output must be a PNG path".into());
        }
        if !self.path.is_file()
            || self.output_path.exists()
            || !self.output_path.parent().is_some_and(Path::is_dir)
        {
            return Err("Input must be a file; output must be a new file in an existing directory".into());
        }
        Ok(())
    }

    pub fn source(&self) -> Result<Vec<u8>, String> {
        read_bounded(&self.path, MAX_MEDIA_SOURCE, None)
    }

    /// Uniformly fit original width/height inside the host-requested bounds.
    pub fn fit(&self, width: f64, height: f64, upscale: bool) -> Result<(u32, u32, f64), String> {
        if !width.is_finite() || !height.is_finite() || width <= 0.0 || height <= 0.0 {
            return Err("Invalid image dimensions".into());
        }
        let mut scale = (self.max_width as f64 / width).min(self.max_height as f64 / height);
        if !upscale { scale = scale.min(1.0); }
        Ok(((width * scale).round().clamp(1.0, self.max_width as f64) as u32,
            (height * scale).round().clamp(1.0, self.max_height as f64) as u32, scale))
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReportInput {
    /// Host-provided private, read-only copy. Do not resolve additional paths from the file contents.
    pub path: PathBuf,
    pub file_name: String,
    pub size_bytes: u64,
}

impl ReportInput {
    pub fn open(&self) -> Result<File, String> {
        let file = File::open(&self.path).map_err(|e| e.to_string())?;
        let meta = file.metadata().map_err(|e| e.to_string())?;
        if !meta.is_file() || meta.len() != self.size_bytes {
            return Err("Input file changed or is not a regular file".into());
        }
        Ok(file)
    }
    pub fn source(&self, limit: u64) -> Result<Vec<u8>, String> {
        read_bounded(&self.path, limit.min(MAX_REPORT_SOURCE), Some(self.size_bytes))
    }
    /// Bounded label prefix for reports, keeping the original filename visible.
    pub fn short_name(&self) -> String {
        self.file_name.chars().take(48).collect()
    }
    pub fn extension(&self) -> String {
        Path::new(&self.file_name)
            .extension().and_then(|s| s.to_str()).unwrap_or("").to_ascii_lowercase()
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReportRequest {
    pub protocol_version: u32,
    pub operation: String,
    pub capability_id: String,
    pub inputs: Vec<ReportInput>,
}

impl ReportRequest {
    fn validate(&self) -> Result<(), String> {
        if self.protocol_version != REPORT_PROTOCOL_VERSION {
            return Err("Unsupported report protocol version".into());
        }
        if !matches!(self.operation.as_str(), "tool" | "inspector" | "background")
            || self.capability_id.is_empty()
            || self.capability_id.len() > 128
            || !self.capability_id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_' || b == b'.')
        {
            return Err("Invalid report operation or capability".into());
        }
        if self.inputs.is_empty() || self.inputs.len() > 16 {
            return Err("A report requires 1–16 selected files".into());
        }
        let mut total = 0u64;
        for input in &self.inputs {
            if !input.path.is_absolute() || input.file_name.is_empty()
                || input.file_name.chars().any(|c| c.is_control() || matches!(c, '/' | '\\' | ':'))
                || !input.path.is_file()
            {
                return Err("Invalid selected file".into());
            }
            let _file = input.open()?;
            total = total.checked_add(input.size_bytes).ok_or("Input size overflow")?;
        }
        if total > MAX_REPORT_SOURCE {
            return Err("Selected files exceed 512 MiB".into());
        }
        Ok(())
    }
}

#[derive(Debug, Serialize)]
pub struct ReportField {
    pub label: String,
    pub value: Value,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unit: Option<String>,
}

impl ReportField {
    pub fn new(label: impl Into<String>, value: impl Into<Value>) -> Self {
        Self { label: label.into(), value: value.into(), unit: None }
    }
    pub fn with_unit(mut self, unit: impl Into<String>) -> Self {
        self.unit = Some(unit.into());
        self
    }
}

#[derive(Debug, Default, Serialize)]
pub struct Report {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub summary: Option<String>,
    pub fields: Vec<ReportField>,
}

impl Report {
    pub fn new(summary: impl Into<String>) -> Self {
        Self { summary: Some(summary.into()), fields: Vec::new() }
    }
    pub fn push(&mut self, label: impl Into<String>, value: impl Into<Value>) {
        self.fields.push(ReportField::new(label, value));
    }
    pub fn measure(&mut self, label: impl Into<String>, value: impl Into<Value>, unit: impl Into<String>) {
        self.fields.push(ReportField::new(label, value).with_unit(unit));
    }
    fn validate(&self) -> Result<(), String> {
        if self.fields.len() > 128 || self.summary.as_ref().is_some_and(|s| s.len() > 8192) {
            return Err("Report field or summary limit exceeded".into());
        }
        for f in &self.fields {
            if f.label.trim().is_empty() || f.label.len() > 256
                || f.unit.as_ref().is_some_and(|s| s.len() > 64)
                || f.value.is_array() || f.value.is_object()
                || f.value.as_str().is_some_and(|s| s.len() > 8192)
            {
                return Err("Report fields must be bounded scalar values with labels".into());
            }
        }
        Ok(())
    }
}

fn read_bounded(path: &Path, max: u64, expected: Option<u64>) -> Result<Vec<u8>, String> {
    let file = File::open(path).map_err(|e| e.to_string())?;
    let meta = file.metadata().map_err(|e| e.to_string())?;
    if !meta.is_file() || meta.len() > max || expected.is_some_and(|n| n != meta.len()) {
        return Err(format!("Source changed, is not a regular file, or exceeds {max} bytes"));
    }
    let mut bytes = Vec::new();
    file.take(max + 1).read_to_end(&mut bytes).map_err(|e| e.to_string())?;
    if bytes.len() as u64 > max || expected.is_some_and(|n| n != bytes.len() as u64) {
        return Err("Source changed or exceeds input limit".into());
    }
    Ok(bytes)
}

fn request() -> Result<Value, String> {
    let mut bytes = Vec::new();
    io::stdin().take(MAX_REQUEST + 1).read_to_end(&mut bytes).map_err(|e| e.to_string())?;
    if bytes.len() as u64 > MAX_REQUEST {
        return Err("Request exceeds 64 KiB".into());
    }
    serde_json::from_slice(&bytes).map_err(|e| e.to_string())
}

fn render_media(value: Value, render: impl FnOnce(&Request) -> Result<Vec<u8>, String>) -> Result<Value, String> {
    let req: Request = serde_json::from_value(value).map_err(|e| e.to_string())?;
    req.validate()?;
    let png = render(&req)?;
    if png.len() > MAX_PNG || !png.starts_with(b"\x89PNG\r\n\x1a\n") {
        return Err("Renderer did not return a bounded PNG".into());
    }
    let mut out = OpenOptions::new().write(true).create_new(true).open(&req.output_path).map_err(|e| e.to_string())?;
    out.write_all(&png).and_then(|_| out.flush()).map_err(|e| e.to_string())?;
    Ok(json!({"ok":true}))
}

fn render_report(value: Value, handler: impl FnOnce(&ReportRequest) -> Result<Report, String>) -> Result<Value, String> {
    let req: ReportRequest = serde_json::from_value(value).map_err(|e| e.to_string())?;
    req.validate()?;
    let report = handler(&req)?;
    report.validate()?;
    Ok(json!({"ok":true,"report":report}))
}

fn emit(result: Result<Value, String>) {
    let failure = |error: String| json!({"ok":false,"error":error.chars().take(1024).collect::<String>()});
    let mut result = result.unwrap_or_else(failure).to_string();
    if result.len() + 1 > MAX_REPLY {
        result = failure("Response exceeds 64 KiB".into()).to_string();
    }
    println!("{result}");
}

/// Existing media-only SDK entry. Protocol 1 binaries and source remain valid.
pub fn run(render: impl FnOnce(&Request) -> Result<Vec<u8>, String>) {
    emit(request().and_then(|value| render_media(value, render)));
}

/// Read-only reports only. Never create a result file or return an arbitrary path.
pub fn run_report(handler: impl FnOnce(&ReportRequest) -> Result<Report, String>) {
    emit(request().and_then(|value| render_report(value, handler)));
}

/// One worker can provide both media and typed report capabilities.
pub fn run_extension(
    render: impl FnOnce(&Request) -> Result<Vec<u8>, String>,
    report: impl FnOnce(&ReportRequest) -> Result<Report, String>,
) {
    emit(request().and_then(|value| match value.get("protocolVersion").and_then(Value::as_u64) {
        Some(1) => render_media(value, render),
        Some(2) => render_report(value, report),
        _ => Err("Unsupported protocol version".into()),
    }));
}

/// Bounded V3 model mesh protocol.
pub mod model;
