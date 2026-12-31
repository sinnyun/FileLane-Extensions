use crate::mesh::{SurfaceTexture, MAX_TEXTURES, MAX_TEXTURE_BYTES};
use asset_importer::{material::TextureInfo, texture::TextureDataRef, Scene, Texture};
use std::{collections::HashMap, io::Cursor};

pub struct Textures {
    pub values: Vec<SurfaceTexture>,
    pub unresolved: usize,
    loaded: HashMap<String, Option<usize>>,
    bytes: usize,
}
impl Textures {
    pub fn new() -> Self {
        Self {
            values: vec![],
            unresolved: 0,
            loaded: HashMap::new(),
            bytes: 0,
        }
    }
    pub fn get(&mut self, scene: &Scene, info: &TextureInfo) -> Result<Option<usize>, String> {
        if let Some(t) = self.loaded.get(&info.path) {
            return Ok(*t);
        }
        // Lookup *only* from the already-imported scene, never open info.path.
        let texture = scene
            .embedded_texture_by_name(&info.path)
            .map_err(|e| e.to_string())?;
        let result = if let Some(texture) = texture {
            if self.values.len() >= MAX_TEXTURES {
                return Err("Model exceeds embedded texture count limit".into());
            }
            let t = decode(&texture)?;
            self.bytes = self
                .bytes
                .checked_add(t.rgba.len())
                .ok_or("Texture size overflow")?;
            if self.bytes > MAX_TEXTURE_BYTES {
                return Err("Model embedded texture budget exceeded".into());
            }
            let i = self.values.len();
            self.values.push(t);
            Some(i)
        } else {
            self.unresolved += 1;
            None
        };
        self.loaded.insert(info.path.clone(), result);
        Ok(result)
    }
}
fn decode(t: &Texture) -> Result<SurfaceTexture, String> {
    if t.is_compressed() {
        if t.width() as usize > MAX_TEXTURE_BYTES {
            return Err("Compressed texture size limit exceeded".into());
        }
        let TextureDataRef::Compressed(bytes) = t.data_ref().map_err(|e| e.to_string())? else {
            return Err("Invalid compressed texture".into());
        };
        let mut input = image::ImageReader::new(Cursor::new(bytes))
            .with_guessed_format()
            .map_err(|e| e.to_string())?;
        // Only PNG/JPEG embedded; reject other decoders before allocation.
        if !matches!(
            input.format(),
            Some(image::ImageFormat::Png | image::ImageFormat::Jpeg)
        ) {
            return Err("Only embedded PNG and JPEG textures are supported".into());
        }
        let mut limits = image::Limits::default();
        limits.max_image_width = Some(2048);
        limits.max_image_height = Some(2048);
        limits.max_alloc = Some(32 * 1024 * 1024);
        input.limits(limits);
        let rgba = input
            .decode()
            .map_err(|e| format!("Invalid or oversized embedded texture: {e}"))?
            .to_rgba8();
        let (width, height) = rgba.dimensions();
        return Ok(SurfaceTexture {
            width,
            height,
            rgba: rgba.into_raw(),
        });
    }
    let (width, height) = (t.width(), t.height());
    if !(1..=2048).contains(&width) || !(1..=2048).contains(&height) {
        return Err("Embedded texture dimensions exceed 2048".into());
    }
    let TextureDataRef::Texels(texels) = t.data_ref().map_err(|e| e.to_string())? else {
        return Err("Invalid texture pixel buffer".into());
    };
    if texels.len() != width as usize * height as usize {
        return Err("Embedded texture length mismatch".into());
    }
    // aiTexture uncompressed texels are row-major; no disk or decoder needed.
    let rgba = texels.iter().flat_map(|x| [x.r, x.g, x.b, x.a]).collect();
    Ok(SurfaceTexture {
        width,
        height,
        rgba,
    })
}
