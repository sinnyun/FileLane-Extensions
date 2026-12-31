//! FileLane protocol v1: a bounded request in, one status out, PNG to the host's path.
use serde::Deserialize;
use serde_json::json;
use std::{
    fs::{File, OpenOptions}, io::{self, Read, Write}, path::{Path, PathBuf},
};

pub const PROTOCOL_VERSION: u32 = 1;
pub const MAX_DIMENSION: u32 = 2048;
const MAX_REQUEST: u64 = 64 * 1024;
const MAX_SOURCE: u64 = 48 * 1024 * 1024;
const MAX_PNG: usize = 32 * 1024 * 1024;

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
            return Err("Unsupported protocol version".into());
        }
        if !matches!(self.operation.as_str(), "thumbnail" | "preview") {
            return Err("Unsupported operation".into());
        }
        if !(1..=MAX_DIMENSION).contains(&self.max_width)
            || !(1..=MAX_DIMENSION).contains(&self.max_height) {
            return Err(format!("Invalid output dimensions (1..={MAX_DIMENSION})"));
        }
        if !self.path.is_absolute() || !self.output_path.is_absolute() {
            return Err("Input and host output must be absolute paths".into());
        }
        if !self.output_path.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("png")) {
            return Err("Output must be a PNG path".into());
        }
        if !self.path.is_file() || self.output_path.exists() || !self.output_path.parent().is_some_and(Path::is_dir) {
            return Err("Input must be a file; output must be a new file in an existing directory".into());
        }
        Ok(())
    }

    pub fn source(&self) -> Result<Vec<u8>, String> {
        let file = File::open(&self.path).map_err(|e| e.to_string())?;
        if file.metadata().map_err(|e| e.to_string())?.len() > MAX_SOURCE {
            return Err("Source exceeds 48 MiB".into());
        }
        let mut bytes = Vec::new();
        file.take(MAX_SOURCE + 1).read_to_end(&mut bytes).map_err(|e| e.to_string())?;
        if bytes.len() as u64 > MAX_SOURCE {
            return Err("Source exceeds 48 MiB".into());
        }
        Ok(bytes)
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

/// One invocation per operation. Errors are protocol responses, not stdout logs.
pub fn run(render: impl FnOnce(&Request) -> Result<Vec<u8>, String>) {
    let result = (|| {
        let mut json_bytes = Vec::new();
        io::stdin().take(MAX_REQUEST + 1).read_to_end(&mut json_bytes).map_err(|e| e.to_string())?;
        if json_bytes.len() as u64 > MAX_REQUEST {
            return Err("Request exceeds 64 KiB".to_owned());
        }
        let req: Request = serde_json::from_slice(&json_bytes).map_err(|e| e.to_string())?;
        req.validate()?;
        let png = render(&req)?;
        if png.len() > MAX_PNG || !png.starts_with(b"\x89PNG\r\n\x1a\n") {
            return Err("Renderer did not return a bounded PNG".to_owned());
        }
        // Never overwrite files (including inputs); host chooses a fresh private path.
        let mut out = OpenOptions::new().write(true).create_new(true).open(&req.output_path).map_err(|e| e.to_string())?;
        out.write_all(&png).and_then(|_| out.flush()).map_err(|e| e.to_string())
    })();
    let response = match result {
        Ok(()) => json!({"ok":true}),
        Err(error) => json!({"ok":false,"error":error.chars().take(1024).collect::<String>()}),
    };
    println!("{response}");
}
