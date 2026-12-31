use filelane_extension_sdk::model::{MAX_MESH_BYTES, MAX_TRIANGLES, MESH_MAGIC};
use glam::{DVec3, Vec3};

pub const DEFAULT_COLOR: [u8; 3] = [114, 177, 218];
const MAX_ABS: f64 = 1.0e18;
pub const MAX_VERTICES: usize = 750_000;
pub const MAX_SOURCE: u64 = 48 * 1024 * 1024;

#[derive(Clone, Copy)]
pub struct Vertex {
    pub pos: Vec3,
    pub normal: Vec3,
    pub color: [u8; 3],
}

pub type Triangle = [Vertex; 3];
pub struct Mesh {
    pub triangles: Vec<Triangle>,
    pub dimensions: [f64; 3],
    pub format: &'static str,
    pub source_vertices: usize,
    pub material_note: &'static str,
}

pub struct Builder {
    triangles: Vec<Triangle>,
    min: DVec3,
    max: DVec3,
    pub source_vertices: usize,
}

impl Builder {
    pub fn new() -> Self {
        Self {
            triangles: vec![],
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

    pub fn push(&mut self, mut triangle: Triangle) -> Result<(), String> {
        if self.triangles.len() >= MAX_TRIANGLES {
            return Err("Model exceeds 250000 triangles".into());
        }
        for v in &triangle {
            if !v.pos.is_finite() || v.pos.abs().max_element() as f64 > MAX_ABS {
                return Err("Non-finite or excessive geometry coordinate".into());
            }
        }
        let a = triangle[0].pos.as_dvec3();
        let b = triangle[1].pos.as_dvec3();
        let c = triangle[2].pos.as_dvec3();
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
        Ok(())
    }

    pub fn finish(
        mut self,
        format: &'static str,
        material_note: &'static str,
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
            dimensions: span.to_array(),
            format,
            source_vertices: self.source_vertices,
            material_note,
        })
    }
}

impl Mesh {
    pub fn encode(&self) -> Vec<u8> {
        let mut data = Vec::with_capacity((12 + self.triangles.len() * 84).min(MAX_MESH_BYTES));
        data.extend_from_slice(MESH_MAGIC);
        data.extend_from_slice(&(self.triangles.len() as u32).to_le_bytes());
        for v in self.triangles.iter().flatten() {
            for f in v.pos.to_array().into_iter().chain(v.normal.to_array()) {
                data.extend_from_slice(&f.to_le_bytes());
            }
            data.extend_from_slice(&[v.color[0], v.color[1], v.color[2], 255]);
        }
        data
    }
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

pub fn vertex(pos: Vec3, normal: Vec3, color: [u8; 3]) -> Vertex {
    Vertex { pos, normal, color }
}
