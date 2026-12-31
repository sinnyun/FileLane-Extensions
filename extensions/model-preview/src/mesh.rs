use filelane_extension_sdk::model::{MAX_MESH_BYTES, MAX_TRIANGLES, MESH_MAGIC};
use glam::{DVec3, Vec3};

pub const DEFAULT_COLOR: [u8; 3] = [114, 177, 218];
pub const MAX_VERTICES: usize = 750_000;
pub const MAX_SOURCE: u64 = 48 * 1024 * 1024;
pub const MAX_MATERIALS: usize = 128;
pub const MAX_TEXTURES: usize = 32;
pub const MAX_TEXTURE_BYTES: usize = 32 * 1024 * 1024;
const MAX_ABS: f64 = 1.0e18;

#[derive(Clone, Copy)]
pub struct Vertex {
    pub pos: Vec3,
    pub normal: Vec3,
    pub color: [u8; 3],
    pub uv: [f32; 2],
}
pub type Triangle = [Vertex; 3];

#[derive(Clone)]
pub struct SurfaceMaterial {
    pub base_color: [u8; 4],
    pub metallic: f32,
    pub roughness: f32,
    pub base_color_texture: Option<usize>,
}
impl Default for SurfaceMaterial {
    fn default() -> Self {
        Self {
            base_color: [114, 177, 218, 255],
            metallic: 0.0,
            roughness: 0.8,
            base_color_texture: None,
        }
    }
}
pub struct SurfaceTexture {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

pub struct Mesh {
    pub triangles: Vec<Triangle>,
    pub material_ids: Vec<usize>,
    pub materials: Vec<SurfaceMaterial>,
    pub textures: Vec<SurfaceTexture>,
    pub dimensions: [f64; 3],
    pub format: &'static str,
    pub source_vertices: usize,
    pub material_note: &'static str,
    pub unresolved_textures: usize,
}

pub struct Builder {
    triangles: Vec<Triangle>,
    material_ids: Vec<usize>,
    min: DVec3,
    max: DVec3,
    pub source_vertices: usize,
}

impl Builder {
    pub fn new() -> Self {
        Self {
            triangles: vec![],
            material_ids: vec![],
            min: DVec3::splat(f64::INFINITY),
            max: DVec3::splat(f64::NEG_INFINITY),
            source_vertices: 0,
        }
    }
    pub fn add_vertices(&mut self, n: usize) -> Result<(), String> {
        self.source_vertices = self
            .source_vertices
            .checked_add(n)
            .ok_or("Vertex count overflow")?;
        if self.source_vertices > MAX_VERTICES {
            return Err("Model exceeds vertex limit".into());
        }
        Ok(())
    }
    pub fn remaining(&self) -> usize {
        MAX_TRIANGLES - self.triangles.len()
    }
    pub fn push(&mut self, mut triangle: Triangle, material: usize) -> Result<(), String> {
        if self.triangles.len() >= MAX_TRIANGLES {
            return Err("Model exceeds 250000 triangles".into());
        }
        for v in &triangle {
            if !v.pos.is_finite() || v.pos.abs().max_element() as f64 > MAX_ABS {
                return Err("Non-finite or excessive geometry coordinate".into());
            }
            if v.uv.iter().any(|x| !x.is_finite() || x.abs() > 8192.0) {
                return Err("Invalid model UV coordinate".into());
            }
        }
        let [a, b, c] = triangle.map(|v| v.pos.as_dvec3());
        let cross = (b - a).cross(c - a);
        if !cross.is_finite() || cross.length_squared() == 0.0 {
            return Ok(());
        }
        let face = cross.normalize().as_vec3();
        for v in &mut triangle {
            let n = v.normal.as_dvec3();
            v.normal = if n.is_finite() && n.length_squared() > 0.0 {
                n.normalize().as_vec3()
            } else {
                face
            };
            self.min = self.min.min(v.pos.as_dvec3());
            self.max = self.max.max(v.pos.as_dvec3());
        }
        self.triangles.push(triangle);
        self.material_ids.push(material);
        Ok(())
    }
    pub fn finish(
        mut self,
        format: &'static str,
        materials: Vec<SurfaceMaterial>,
        textures: Vec<SurfaceTexture>,
        unresolved_textures: usize,
    ) -> Result<Mesh, String> {
        if self.triangles.is_empty() {
            return Err("Model has no renderable triangle".into());
        }
        let span = self.max - self.min;
        let half = span.max_element() * 0.5;
        if !half.is_finite() || half <= 0.0 {
            return Err("Empty model bounds".into());
        }
        let center = self.min + span * 0.5;
        for v in self.triangles.iter_mut().flatten() {
            v.pos = ((v.pos.as_dvec3() - center) / half)
                .as_vec3()
                .clamp(Vec3::splat(-1.0), Vec3::ONE);
            v.normal = v.normal.clamp(Vec3::splat(-1.0), Vec3::ONE);
        }
        Ok(Mesh {
            triangles: self.triangles,
            material_ids: self.material_ids,
            materials,
            textures,
            dimensions: span.to_array(),
            format,
            source_vertices: self.source_vertices,
            material_note:
                "静态三角网格；基础材质、金属度/粗糙度因子、内嵌基础颜色贴图；外部资源不读取",
            unresolved_textures,
        })
    }
}

impl Mesh {
    fn material(&self, face: usize) -> &SurfaceMaterial {
        &self.materials[self.material_ids[face]]
    }
    fn write_geometry(data: &mut Vec<u8>, v: &Vertex) {
        for f in v.pos.to_array().into_iter().chain(v.normal.to_array()) {
            data.extend_from_slice(&f.to_le_bytes());
        }
    }
    fn baked_color(&self, v: &Vertex, m: &SurfaceMaterial) -> [u8; 3] {
        let mut rgb = [0u8; 3];
        let texture = m.base_color_texture.and_then(|i| self.textures.get(i));
        let tex = texture
            .map(|t| {
                let u = v.uv[0].rem_euclid(1.0);
                let w = v.uv[1].rem_euclid(1.0);
                let x = (u * t.width as f32) as usize;
                let y = (w * t.height as f32) as usize;
                let i = (y.min(t.height as usize - 1) * t.width as usize
                    + x.min(t.width as usize - 1))
                    * 4;
                [t.rgba[i], t.rgba[i + 1], t.rgba[i + 2]]
            })
            .unwrap_or([255; 3]);
        for i in 0..3 {
            let lin = srgb_to_linear(m.base_color[i] as f32 / 255.)
                * srgb_to_linear(v.color[i] as f32 / 255.)
                * srgb_to_linear(tex[i] as f32 / 255.);
            rgb[i] = (linear_to_srgb(lin) * 255.).round() as u8;
        }
        rgb
    }
    pub fn encode_v3(&self) -> Vec<u8> {
        let mut data = Vec::with_capacity((12 + self.triangles.len() * 84).min(MAX_MESH_BYTES));
        data.extend_from_slice(MESH_MAGIC);
        data.extend_from_slice(&(self.triangles.len() as u32).to_le_bytes());
        for (i, t) in self.triangles.iter().enumerate() {
            let m = self.material(i);
            for v in t {
                Self::write_geometry(&mut data, v);
                let c = self.baked_color(v, m);
                data.extend_from_slice(&[c[0], c[1], c[2], 255]);
            }
        }
        data
    }
    pub fn encode_v4(&self) -> Result<Vec<u8>, String> {
        // Stable material grouping avoids splitting one material into many runs.
        let mut groups = vec![Vec::new(); self.materials.len()];
        for (i, t) in self.triangles.iter().enumerate() {
            groups[self.material_ids[i]].push(t);
        }
        let active = groups.iter().filter(|g| !g.is_empty()).count();
        if active == 0 || active > MAX_MATERIALS || self.textures.len() > MAX_TEXTURES {
            return Err("Material or texture limit exceeded".into());
        }
        let size = 24
            + active * 24
            + self.triangles.len() * 108
            + self
                .textures
                .iter()
                .map(|t| 8 + t.rgba.len())
                .sum::<usize>();
        if size > 64 * 1024 * 1024 {
            return Err("Model exceeds neutral mesh size limit".into());
        }
        let mut out = Vec::with_capacity(size);
        out.extend_from_slice(b"FLMESH02");
        for n in [self.triangles.len(), active, self.textures.len(), 0] {
            out.extend_from_slice(&(n as u32).to_le_bytes());
        }
        let mut first = 0usize;
        for (id, g) in groups.iter().enumerate() {
            if g.is_empty() {
                continue;
            }
            let m = &self.materials[id];
            for n in [
                first as u32,
                g.len() as u32,
                m.base_color_texture.map(|t| t as u32).unwrap_or(u32::MAX),
            ] {
                out.extend_from_slice(&n.to_le_bytes());
            }
            for f in [m.metallic, m.roughness] {
                out.extend_from_slice(&f.to_le_bytes());
            }
            out.extend_from_slice(&m.base_color);
            first += g.len();
        }
        for g in groups {
            for t in g {
                for v in t {
                    Self::write_geometry(&mut out, v);
                    for f in v.uv {
                        out.extend_from_slice(&f.to_le_bytes());
                    }
                    out.extend_from_slice(&[v.color[0], v.color[1], v.color[2], 255]);
                }
            }
        }
        for t in &self.textures {
            out.extend_from_slice(&t.width.to_le_bytes());
            out.extend_from_slice(&t.height.to_le_bytes());
            out.extend_from_slice(&t.rgba);
        }
        debug_assert_eq!(out.len(), size);
        Ok(out)
    }
}

pub fn linear_to_srgb(x: f32) -> f32 {
    let x = x.clamp(0.0, 1.0);
    if x <= 0.0031308 {
        12.92 * x
    } else {
        1.055 * x.powf(1.0 / 2.4) - 0.055
    }
}
fn srgb_to_linear(x: f32) -> f32 {
    if x <= 0.04045 {
        x / 12.92
    } else {
        ((x + 0.055) / 1.055).powf(2.4)
    }
}
pub fn linear_color(value: [f32; 3]) -> [u8; 3] {
    color(value.map(linear_to_srgb))
}
pub fn color(value: [f32; 3]) -> [u8; 3] {
    value.map(|x| {
        if x.is_finite() {
            (x.clamp(0.0, 1.0) * 255.0).round() as u8
        } else {
            160
        }
    })
}
pub fn vertex(pos: Vec3, normal: Vec3, color: [u8; 3], uv: [f32; 2]) -> Vertex {
    Vertex {
        pos,
        normal,
        color,
        uv,
    }
}
