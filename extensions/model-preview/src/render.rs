//! Windowless three-d preview renderer. The importer and the interactive mesh
//! exporter remain independent of the GPU. No asset bytes are interpreted as
//! paths by this layer; textures are bounded decoded pixels from the importer.
use crate::mesh::{Mesh as Scene, SurfaceMaterial};
use glam::{Vec2, Vec3};
use three_d::*;
#[cfg(windows)]
#[path = "render/platform.rs"]
mod platform;

#[path = "render/policy.rs"]
mod policy;

pub fn png(mesh: &Scene, max_w: u32, max_h: u32, thumbnail: bool) -> Result<Vec<u8>, String> {
    #[cfg(windows)]
    {
        let bytes = mesh
            .textures
            .iter()
            .fold(0usize, |sum, tex| sum.saturating_add(tex.rgba.len()));
        let mut backend = policy::choose(
            thumbnail,
            max_w,
            max_h,
            mesh.triangles.len(),
            bytes,
            mesh.materials.len(),
        );
        if backend == policy::Backend::Warp && projected_overdraw(mesh) {
            backend = policy::Backend::Hardware;
        }
        platform::with_context(backend, |gl| {
            render(gl, mesh, max_w.clamp(1, 1024), max_h.clamp(1, 1024))
        })
    }
    #[cfg(not(windows))]
    {
        let _ = (mesh, max_w, max_h, thumbnail);
        Err("This preview worker requires Windows D3D11".into())
    }
}

fn cv(v: Vec3) -> three_d::Vec3 {
    vec3(v.x, v.y, v.z)
}

fn projection_basis() -> (Vec3, Vec3, Vec3) {
    let view = Vec3::new(3.0, 2.1, 3.6).normalize();
    let right = Vec3::Y.cross(view).normalize();
    let up = view.cross(right);
    (view, right, up)
}

fn projected_overdraw(mesh: &Scene) -> bool {
    // Sum projected triangle areas relative to the model's screen-space
    // bounding rectangle. Severe layering can be slow in WARP even with
    // few triangles; this single bounded O(n) pass catches that workload.
    if mesh.triangles.len() <= 128 {
        return false;
    }
    let (_, right, up) = projection_basis();
    let (mut lo, mut hi) = (Vec2::splat(f32::INFINITY), Vec2::splat(f32::NEG_INFINITY));
    let mut twice_area = 0.0f64;
    for tri in &mesh.triangles {
        let points = tri.map(|v| Vec2::new(v.pos.dot(right), v.pos.dot(up)));
        for p in points {
            lo = lo.min(p);
            hi = hi.max(p);
        }
        twice_area += f64::from(
            (points[1] - points[0])
                .perp_dot(points[2] - points[0])
                .abs(),
        );
    }
    let span = hi - lo;
    policy::excessive_overdraw(twice_area, f64::from(span.x) * f64::from(span.y))
}

fn camera(mesh: &Scene, w: u32, h: u32) -> Camera {
    let (view, right, up) = projection_basis();
    let (mut lo, mut hi) = (Vec2::splat(f32::INFINITY), Vec2::splat(f32::NEG_INFINITY));
    for v in mesh.triangles.iter().flatten() {
        let p = Vec2::new(v.pos.dot(right), v.pos.dot(up));
        lo = lo.min(p);
        hi = hi.max(p);
    }
    let mid = (lo + hi) * 0.5;
    let span = hi - lo;
    let height = (span.y.max(span.x * h as f32 / w as f32) / 0.84).max(0.0001);
    let focus = right * mid.x + up * mid.y;
    Camera::new_orthographic(
        Viewport::new_at_origo(w, h),
        cv(focus + view * 4.0),
        cv(focus),
        cv(up),
        height / 4.0,
        0.01,
        10.0,
    )
}

fn render(ctx: &Context, mesh: &Scene, ow: u32, oh: u32) -> Result<Vec<u8>, String> {
    if mesh.triangles.is_empty() {
        return Err("Model has no triangles".into());
    }
    let aa = if ow <= 256 && oh <= 256 && mesh.triangles.len() <= 32_000 {
        2
    } else {
        1
    };
    let (w, h) = (ow * aa, oh * aa);
    // Group once by material (rather than rescanning the mesh for each draw).
    let mut grouped = vec![Vec::new(); mesh.materials.len().max(1)];
    for (i, t) in mesh.triangles.iter().enumerate() {
        let id = mesh.material_ids.get(i).copied().unwrap_or(0);
        grouped
            .get_mut(id)
            .ok_or("Invalid material reference")?
            .push(t);
    }
    // Cache on the GPU by texture id, not per material: repeated textures
    // cannot multiply the decoded/uploaded memory by the number of materials.
    let mut textures: Vec<Option<(Texture2DRef, bool)>> = vec![None; mesh.textures.len()];
    let mut objects = Vec::new();
    let default = SurfaceMaterial::default();
    for (id, tris) in grouped
        .into_iter()
        .enumerate()
        .filter(|(_, tris)| !tris.is_empty())
    {
        let m = mesh.materials.get(id).unwrap_or(&default);
        let vertices = tris.len() * 3;
        let mut positions = Vec::with_capacity(vertices);
        let mut normals = Vec::with_capacity(vertices);
        let mut colors = Vec::with_capacity(vertices);
        let mut uvs = Vec::with_capacity(vertices);
        for v in tris.into_iter().flatten() {
            positions.push(cv(v.pos));
            normals.push(cv(v.normal));
            colors.push(Srgba::new(v.color[0], v.color[1], v.color[2], 255));
            uvs.push(vec2(v.uv[0], v.uv[1]));
        }
        let cpu = CpuMesh {
            positions: Positions::F32(positions),
            normals: Some(normals),
            colors: Some(colors),
            uvs: Some(uvs),
            ..Default::default()
        };
        let tex = match m.base_color_texture {
            None => None,
            Some(i) => {
                let slot = textures.get_mut(i).ok_or("Invalid texture reference")?;
                if slot.is_none() {
                    let t = &mesh.textures[i];
                    let len = (t.width as usize)
                        .checked_mul(t.height as usize)
                        .and_then(|n| n.checked_mul(4))
                        .ok_or("Invalid texture dimensions")?;
                    if t.width == 0 || t.height == 0 || len != t.rgba.len() {
                        return Err("Invalid decoded texture".into());
                    }
                    let rgba: Vec<[u8; 4]> = t
                        .rgba
                        .chunks_exact(4)
                        .map(|p| [p[0], p[1], p[2], p[3]])
                        .collect();
                    let alpha = rgba.iter().any(|px| px[3] < 255);
                    let mut data = TextureData::RgbaU8(rgba);
                    data.to_linear_srgb();
                    let tex = CpuTexture {
                        data,
                        width: t.width,
                        height: t.height,
                        mipmap: None,
                        ..Default::default()
                    };
                    *slot = Some((Texture2DRef::from_cpu_texture(ctx, &tex), alpha));
                }
                slot.clone()
            }
        };
        let [r, g, b, a] = m.base_color;
        let opaque = a == 255 && !tex.as_ref().is_some_and(|(_, alpha)| *alpha);
        let cpu_mat = CpuMaterial {
            albedo: Srgba::new(r, g, b, a),
            metallic: m.metallic.clamp(0., 1.),
            roughness: m.roughness.clamp(0.04, 1.),
            lighting_model: LightingModel::Cook(
                NormalDistributionFunction::TrowbridgeReitzGGX,
                GeometryFunction::SmithSchlickGGX,
            ),
            ..Default::default()
        };
        let mut mat = if opaque {
            PhysicalMaterial::new_opaque(ctx, &cpu_mat)
        } else {
            PhysicalMaterial::new_transparent(ctx, &cpu_mat)
        };
        mat.albedo_texture = tex.map(|(handle, _)| handle);
        // Most content creators leave preview planes single-sided.
        mat.render_states.cull = Cull::None;
        if !opaque {
            // Store premultiplied color and source-over alpha in the transparent
            // offscreen target. three-d's default transparency preserves the
            // destination's alpha, which would make transparent models vanish.
            mat.render_states.blend = Blend::Enabled {
                source_rgb_multiplier: BlendMultiplierType::SrcAlpha,
                destination_rgb_multiplier: BlendMultiplierType::OneMinusSrcAlpha,
                source_alpha_multiplier: BlendMultiplierType::One,
                destination_alpha_multiplier: BlendMultiplierType::OneMinusSrcAlpha,
                rgb_equation: BlendEquationType::Add,
                alpha_equation: BlendEquationType::Add,
            };
        }
        objects.push(Gm::new(three_d::Mesh::new(ctx, &cpu), mat));
    }
    use three_d::context::HasContext;
    let error = unsafe { ctx.get_error() };
    if error != three_d::context::NO_ERROR {
        return Err(format!("OpenGL resource upload error 0x{error:04x}"));
    }
    let color = Texture2D::new_empty::<[u8; 4]>(
        ctx,
        w,
        h,
        Interpolation::Nearest,
        Interpolation::Nearest,
        None,
        Wrapping::ClampToEdge,
        Wrapping::ClampToEdge,
    );
    let depth = DepthTexture2D::new::<f32>(ctx, w, h, Wrapping::ClampToEdge, Wrapping::ClampToEdge);
    let target = RenderTarget::new(color.as_color_target(None), depth.as_depth_target());
    let cam = camera(mesh, w, h);
    let mut ambient = AmbientLight::new(ctx, 0.58, Srgba::WHITE);
    if mesh.materials.iter().any(|m| m.metallic > 0.01) {
        // Plain ambient contributes no light to a pure metal. A tiny bounded
        // neutral studio environment gives metals reflections without fetching
        // an HDRI or inventing emissive colors on the user's material.
        let face = |c: [u8; 4]| CpuTexture {
            data: TextureData::RgbaU8(vec![c; 16]),
            width: 4,
            height: 4,
            mipmap: None,
            ..Default::default()
        };
        let panels = [
            [160, 174, 190, 255],
            [54, 58, 66, 255],
            [255, 250, 241, 255],
            [36, 36, 38, 255],
            [180, 184, 190, 255],
            [78, 85, 93, 255],
        ]
        .map(face);
        let env = TextureCubeMap::new(
            ctx, &panels[0], &panels[1], &panels[2], &panels[3], &panels[4], &panels[5],
        );
        ambient.environment = Some(Environment::new_with_options(
            ctx,
            &env,
            EnvironmentOptions {
                irradiance_map_size: 4,
                irradiance_sample_count: 16,
                prefilter_map_size: 16,
                prefilter_map_max_mip_levels: 5,
                prefilter_sample_count: 32,
                brdf_map_size: 32,
                brdf_sample_count: 64,
                ..Default::default()
            },
        ));
    }
    // The library's optional floating-point IBL precomputation can leave
    // INVALID_FRAMEBUFFER_OPERATION on D3D11 ES3 backends, including the
    // already-shipped output path. Do not mistake that prior operation for
    // an error in the final RGBA/depth render. All other GL errors fail.
    if ambient.environment.is_some() {
        for _ in 0..8 {
            let error = unsafe { ctx.get_error() };
            if error == three_d::context::NO_ERROR {
                break;
            }
            if error != three_d::context::INVALID_FRAMEBUFFER_OPERATION {
                return Err(format!("OpenGL environment setup error 0x{error:04x}"));
            }
        }
    }
    let key = DirectionalLight::new(ctx, 2.8, Srgba::WHITE, vec3(0.5, -1.0, -0.65));
    let fill = DirectionalLight::new(ctx, 1.0, Srgba::WHITE, vec3(-0.8, -0.15, 0.4));
    target
        .clear(ClearState::color_and_depth(0., 0., 0., 0., 1.))
        .render(&cam, &objects, &[&ambient, &key, &fill]);
    let image = target.read_color::<[u8; 4]>();
    // Resolve SSAA then unpremultiply exactly once for a straight-alpha PNG.
    let mut rgba = Vec::with_capacity((ow * oh * 4) as usize);
    for y in 0..oh {
        for x in 0..ow {
            let mut s = [0u32; 4];
            for dy in 0..aa {
                for dx in 0..aa {
                    let p = image[((y * aa + dy) * w + x * aa + dx) as usize];
                    for i in 0..4 {
                        s[i] += p[i] as u32;
                    }
                }
            }
            for c in &s[..3] {
                rgba.push(if s[3] > 0 {
                    ((c * 255 + s[3] / 2) / s[3]).min(255) as u8
                } else {
                    0
                });
            }
            rgba.push(((s[3] + aa * aa / 2) / (aa * aa)) as u8);
        }
    }
    let mut out = Vec::new();
    {
        let mut enc = png::Encoder::new(&mut out, ow, oh);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        let mut writer = enc.write_header().map_err(|e| e.to_string())?;
        writer.write_image_data(&rgba).map_err(|e| e.to_string())?;
    }
    Ok(out)
}
