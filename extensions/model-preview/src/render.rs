//! Bounded orthographic CPU renderer, no GPU/driver or external executable.
//! Depth is computed at every pixel (not a sorted-face approximation).
use crate::mesh::{Mesh, Vertex};
use glam::{Vec2, Vec3};
const MAX_PIXELS: u64 = 180_000_000;

#[derive(Clone, Copy)]
struct Projected {
    point: Vec2,
    z: f32,
    light: Vec3,
    color: Vec3,
}

fn screen(v: Vertex, right: Vec3, up: Vec3, view: Vec3) -> Projected {
    Projected {
        point: Vec2::new(v.pos.dot(right), -v.pos.dot(up)),
        z: v.pos.dot(view),
        light: v.normal,
        color: Vec3::from_array(v.color.map(|x| x as f32 / 255.0)),
    }
}

fn edge(a: Vec2, b: Vec2, p: Vec2) -> f32 {
    (b - a).perp_dot(p - a)
}

pub fn png(mesh: &Mesh, max_w: u32, max_h: u32) -> Result<Vec<u8>, String> {
    let view = Vec3::new(3.0, 2.1, 3.6).normalize();
    let right = Vec3::Y.cross(view).normalize();
    let up = view.cross(right).normalize();
    let light_a = Vec3::new(-0.5, 1.0, 0.65).normalize();
    let light_b = Vec3::new(0.8, 0.15, -0.4).normalize();
    // Keep model fitted with padding even for long or tall objects.
    let (ow, oh) = (max_w.min(1024).max(1), max_h.min(1024).max(1));
    // Typical file cards need a smooth silhouette. Use 2x samples on small
    // ordinary meshes and the direct bounded renderer for dense geometry.
    let aa = if ow <= 256 && oh <= 256 && mesh.triangles.len() <= 32_000 {
        2
    } else {
        1
    };
    let (w, h) = (ow * aa, oh * aa);
    let mut min = Vec2::splat(f32::INFINITY);
    let mut max = Vec2::splat(f32::NEG_INFINITY);
    for v in mesh.triangles.iter().flatten() {
        let point = screen(*v, right, up, view).point;
        min = min.min(point);
        max = max.max(point);
    }
    let span = (max - min).max(Vec2::splat(1.0e-5));
    let scale = ((w as f32 * 0.84) / span.x).min((h as f32 * 0.84) / span.y);
    let middle = (min + max) * 0.5;
    let offset = Vec2::new(w as f32 / 2.0, h as f32 / 2.0);
    let px = (w as usize) * (h as usize);
    let mut image = vec![0u8; px * 4];
    let mut depth = vec![f32::NEG_INFINITY; px];
    let mut visited = 0u64;
    for face in &mesh.triangles {
        let [mut a, mut b, mut c] = face.map(|v| screen(v, right, up, view));
        for v in [&mut a, &mut b, &mut c] {
            v.point = (v.point - middle) * scale + offset;
        }
        let area = edge(a.point, b.point, c.point);
        if area.abs() < 1.0e-6 {
            continue;
        }
        let low = a.point.min(b.point).min(c.point).floor();
        let high = a.point.max(b.point).max(c.point).ceil();
        let min_x = (low.x.max(0.0) as u32).min(w - 1);
        let max_x = (high.x.max(0.0) as u32).min(w - 1);
        let min_y = (low.y.max(0.0) as u32).min(h - 1);
        let max_y = (high.y.max(0.0) as u32).min(h - 1);
        if max_x < min_x || max_y < min_y {
            continue;
        }
        visited += u64::from(max_x - min_x + 1) * u64::from(max_y - min_y + 1);
        if visited > MAX_PIXELS {
            return Err("Model too expensive for bounded software preview; use interactive viewer or simplify geometry".into());
        }
        for y in min_y..=max_y {
            for x in min_x..=max_x {
                let p = Vec2::new(x as f32 + 0.5, y as f32 + 0.5);
                let wa = edge(b.point, c.point, p) / area;
                let wb = edge(c.point, a.point, p) / area;
                let wc = 1.0 - wa - wb;
                if wa < -1.0e-5 || wb < -1.0e-5 || wc < -1.0e-5 {
                    continue;
                }
                let z = a.z * wa + b.z * wb + c.z * wc;
                let i = y as usize * w as usize + x as usize;
                if z <= depth[i] {
                    continue;
                }
                depth[i] = z;
                let mut normal = (a.light * wa + b.light * wb + c.light * wc).normalize_or_zero();
                // Two-sided surface shading; show thin/open sheets properly.
                if normal.dot(view) < 0.0 {
                    normal = -normal;
                }
                let diffuse = 0.27
                    + 0.62 * normal.dot(light_a).max(0.0)
                    + 0.18 * normal.dot(light_b).max(0.0);
                let base = a.color * wa + b.color * wb + c.color * wc;
                let shade = (base * diffuse + Vec3::splat(0.035)).clamp(Vec3::ZERO, Vec3::ONE);
                image[4 * i..4 * i + 4].copy_from_slice(&[
                    (shade.x * 255.0) as u8,
                    (shade.y * 255.0) as u8,
                    (shade.z * 255.0) as u8,
                    255,
                ]);
            }
        }
    }
    if !image.chunks_exact(4).any(|p| p[3] != 0) {
        return Err("Model is invisible from the preview camera".into());
    }
    if aa == 2 {
        let mut downsampled = vec![0; ow as usize * oh as usize * 4];
        for y in 0..oh as usize {
            for x in 0..ow as usize {
                let mut sums = [0u32; 3];
                let mut occupied = 0u32;
                for dy in 0..2 {
                    for dx in 0..2 {
                        let pos = ((y * 2 + dy) * w as usize + x * 2 + dx) * 4;
                        if image[pos + 3] > 0 {
                            occupied += 1;
                            for k in 0..3 {
                                sums[k] += image[pos + k] as u32;
                            }
                        }
                    }
                }
                if occupied > 0 {
                    let dst = (y * ow as usize + x) * 4;
                    for k in 0..3 {
                        downsampled[dst + k] = (sums[k] / occupied) as u8;
                    }
                    downsampled[dst + 3] = ((occupied * 255 + 2) / 4) as u8;
                }
            }
        }
        image = downsampled;
    }
    let mut output = Vec::new();
    {
        let mut enc = png::Encoder::new(&mut output, ow, oh);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        enc.set_compression(png::Compression::Fast);
        enc.write_header()
            .map_err(|e| e.to_string())?
            .write_image_data(&image)
            .map_err(|e| e.to_string())?;
    }
    Ok(output)
}
