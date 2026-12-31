use crate::mesh::{color, vertex, Builder, Mesh, DEFAULT_COLOR, MAX_VERTICES};
use base64::{engine::general_purpose::STANDARD, Engine as _};
use filelane_extension_sdk::model::MAX_TRIANGLES;
use glam::{Mat3, Mat4, Vec3};
use gltf::{mesh::Mode, Gltf};
use std::{collections::HashSet, io::Cursor};

pub fn load(bytes: &[u8], extension: &str) -> Result<Mesh, String> {
    // Host preserves extension; a private anonymous filename is never trusted
    // to name other resources. Only known extension formats are accepted.
    match extension {
        "obj" => obj(bytes),
        "stl" => stl(bytes),
        "glb" | "gltf" => gltf(bytes, extension == "glb"),
        _ => Err("Unsupported model extension".into()),
    }
}

fn obj(bytes: &[u8]) -> Result<Mesh, String> {
    // Bound face/vertex counts before the parser can allocate a huge fan.
    // tobj supports triangle-fan triangulation; complex concave faces should
    // be triangulated by the original modeling application.
    let text = std::str::from_utf8(bytes).map_err(|_| "OBJ must be UTF-8 text")?;
    let text = text.trim_start_matches('\u{feff}');
    let mut count = 0usize;
    let mut verts = 0usize;
    for line in text.lines() {
        if line.len() > 1024 * 1024 {
            return Err("Overlong OBJ line".into());
        }
        let uncommented = line.split('#').next().unwrap_or("");
        let mut it = uncommented.split_whitespace();
        match it.next() {
            Some("v" | "vn" | "vt") => {
                verts += 1;
                if verts > MAX_VERTICES * 3 {
                    return Err("OBJ vertex limit exceeded".into());
                }
            }
            Some("f") => {
                count = count
                    .checked_add(it.count().saturating_sub(2))
                    .ok_or("OBJ triangle count overflow")?;
                if count > MAX_TRIANGLES {
                    return Err("OBJ exceeds 250000 triangles".into());
                }
            }
            _ => {}
        }
    }
    let (models, _) = tobj::load_obj_buf(
        &mut Cursor::new(text.as_bytes()),
        &tobj::LoadOptions {
            triangulate: true,
            single_index: true,
            ignore_points: true,
            ignore_lines: true,
            ..Default::default() // Explicitly do not resolve paths from mtllib, network, or textures.
        },
        |_| Ok((Vec::new(), Default::default())),
    )
    .map_err(|e| format!("Invalid OBJ: {e}"))?;
    let mut out = Builder::new();
    for model in models {
        let m = model.mesh;
        let n = m.positions.len() / 3;
        out.add_vertices(n)?;
        if m.indices.len() / 3 > out.remaining() {
            return Err("OBJ triangle limit exceeded".into());
        }
        let vector = |p: &[f32], i: usize| -> Option<Vec3> {
            p.get(i.checked_mul(3)?..i.checked_mul(3)?.checked_add(3)?)
                .map(|v| Vec3::from_array(v.try_into().unwrap()))
        };
        for face in m.indices.chunks_exact(3) {
            let mut tri = [vertex(Vec3::ZERO, Vec3::ZERO, DEFAULT_COLOR); 3];
            for (k, &i) in face.iter().enumerate() {
                let i = i as usize;
                let p = vector(&m.positions, i).ok_or("Invalid OBJ vertex index")?;
                let n = vector(&m.normals, i).unwrap_or(Vec3::ZERO);
                let c = vector(&m.vertex_color, i)
                    .map(|x| color(x.to_array()))
                    .unwrap_or(DEFAULT_COLOR);
                tri[k] = vertex(p, n, c);
            }
            out.push(tri)?;
        }
    }
    out.finish("OBJ", "顶点色或默认材质；不读取外部 MTL、贴图")
}

fn stl(bytes: &[u8]) -> Result<Mesh, String> {
    // Binary STL count can be malicious even if only 84 bytes exist.
    // Binary and ASCII are both delegated to stl_io after that check.
    if bytes.len() >= 84 {
        let n = u32::from_le_bytes(bytes[80..84].try_into().unwrap()) as usize;
        let expected = n
            .checked_mul(50)
            .and_then(|n| n.checked_add(84))
            .unwrap_or(usize::MAX);
        if expected == bytes.len() {
            if n > MAX_TRIANGLES {
                return Err("STL triangle limit exceeded".into());
            }
        } else if !bytes.starts_with(b"solid") {
            return Err("Invalid or truncated binary STL".into());
        } else {
            // ASCII STL may start with solid; bound ASCII facet count.
            let text = std::str::from_utf8(bytes).map_err(|_| "Invalid binary STL length")?;
            if text
                .split_whitespace()
                .filter(|x| *x == "facet")
                .take(MAX_TRIANGLES + 1)
                .count()
                > MAX_TRIANGLES
            {
                return Err("STL triangle limit exceeded".into());
            }
        }
    }
    let parsed =
        stl_io::read_stl(&mut Cursor::new(bytes)).map_err(|e| format!("Invalid STL: {e}"))?;
    if parsed.faces.len() > MAX_TRIANGLES {
        return Err("STL triangle limit exceeded".into());
    }
    let mut out = Builder::new();
    out.add_vertices(parsed.vertices.len())?;
    // STL convention Z-up; the neutral viewer uses Y-up.
    let basis = |v: stl_io::Vector<f32>| Vec3::new(v[0], v[2], -v[1]);
    for face in parsed.faces {
        let mut tri = [vertex(Vec3::ZERO, Vec3::ZERO, DEFAULT_COLOR); 3];
        for (i, index) in face.vertices.into_iter().enumerate() {
            tri[i] = vertex(
                basis(*parsed.vertices.get(index).ok_or("Invalid STL index")?),
                basis(face.normal),
                DEFAULT_COLOR,
            );
        }
        out.push(tri)?;
    }
    out.finish("STL", "无纹理；使用统一材质；轴由 Z-up 转为 Y-up")
}

fn decode_embedded(uri: &str) -> Result<Vec<u8>, String> {
    let Some((prefix, encoded)) = uri.split_once(',') else {
        return Err("External glTF buffers are unsupported; export GLB or embed buffers".into());
    };
    if !matches!(
        prefix,
        "data:application/octet-stream;base64" | "data:application/gltf-buffer;base64"
    ) {
        return Err("External glTF buffers are unsupported; export GLB or embed buffers".into());
    }
    if encoded.len() > 64 * 1024 * 1024 {
        return Err("Embedded buffer exceeds limit".into());
    }
    STANDARD
        .decode(encoded)
        .map_err(|e| format!("Invalid embedded glTF buffer: {e}"))
}

fn gltf(bytes: &[u8], binary: bool) -> Result<Mesh, String> {
    if bytes.starts_with(b"glTF") != binary {
        return Err("Model content does not match declared GLTF/GLB extension".into());
    }
    let model = Gltf::from_slice(bytes).map_err(|e| format!("Invalid glTF: {e}"))?;
    if model.document.nodes().count() > 8192
        || model.document.meshes().count() > 4096
        || model.document.accessors().count() > 16000
        || model.document.buffers().count() > 128
    {
        return Err("glTF structural limit exceeded".into());
    }
    // Never call gltf::import(path); no secondary URI or image decoding.
    let mut buffers = vec![];
    let mut total = 0usize;
    for b in model.document.buffers() {
        let data = match b.source() {
            gltf::buffer::Source::Bin => model
                .blob
                .as_ref()
                .ok_or("GLB missing binary chunk")?
                .clone(),
            gltf::buffer::Source::Uri(uri) => decode_embedded(uri)?,
        };
        total = total
            .checked_add(data.len())
            .ok_or("glTF buffer size overflow")?;
        if total > 48 * 1024 * 1024 || data.len() < b.length() {
            return Err("glTF buffer truncated or size limit exceeded".into());
        }
        buffers.push(data);
    }
    // External image declarations are intentionally ignored (no path access).
    // Material base-color + vertex color is supported; textures and animations
    // are not sampled by the neutral static opaque preview.
    for a in model.document.accessors() {
        if a.count() > MAX_VERTICES * 3 {
            return Err("glTF accessor count limit exceeded".into());
        }
    }
    for v in model.document.views() {
        let buf = buffers
            .get(v.buffer().index())
            .ok_or("Invalid glTF buffer index")?;
        let end = v
            .offset()
            .checked_add(v.length())
            .ok_or("glTF view overflow")?;
        if end > buf.len() {
            return Err("Truncated glTF buffer view".into());
        }
    }
    let mut out = Builder::new();
    let scene = model
        .document
        .default_scene()
        .or_else(|| model.document.scenes().next())
        .ok_or("glTF has no scene")?;
    let mut visited = HashSet::new();
    let mut budget = 0usize;
    for n in scene.nodes() {
        walk(
            n,
            Mat4::IDENTITY,
            &buffers,
            &mut out,
            &mut visited,
            &mut budget,
            0,
        )?;
    }
    let name = if binary { "GLB" } else { "glTF" };
    out.finish(
        name,
        "静态场景、基础材质色和顶点色；不采样贴图、动画、透明度",
    )
}

fn walk(
    node: gltf::Node<'_>,
    parent: Mat4,
    buffers: &[Vec<u8>],
    out: &mut Builder,
    active: &mut HashSet<usize>,
    budget: &mut usize,
    depth: usize,
) -> Result<(), String> {
    if depth >= 64 || *budget >= 8192 || !active.insert(node.index()) {
        return Err("glTF cyclic scene or node hierarchy limit exceeded".into());
    }
    *budget += 1;
    let matrix = parent * Mat4::from_cols_array_2d(&node.transform().matrix());
    if !matrix.is_finite() {
        return Err("Invalid glTF transform".into());
    }
    if let Some(mesh) = node.mesh() {
        let mat = Mat3::from_mat4(matrix);
        let det = mat.determinant();
        let normal_matrix = if det.is_finite() && det.abs() > 1.0e-20 {
            mat.inverse().transpose()
        } else {
            Mat3::ZERO
        };
        for prim in mesh.primitives() {
            if !matches!(
                prim.mode(),
                Mode::Triangles | Mode::TriangleStrip | Mode::TriangleFan
            ) {
                continue;
            }
            let n = prim
                .get(&gltf::Semantic::Positions)
                .ok_or("glTF primitive missing positions")?
                .count();
            out.add_vertices(n)?;
            let index_count = prim.indices().map(|a| a.count()).unwrap_or(n);
            let triangles = match prim.mode() {
                Mode::Triangles => index_count / 3,
                _ => index_count.saturating_sub(2),
            };
            if triangles > out.remaining()
                || index_count > MAX_TRIANGLES * 3
                || (prim.mode() == Mode::Triangles && index_count % 3 != 0)
            {
                return Err("Invalid/oversized glTF triangle indices".into());
            }
            for semantic in [gltf::Semantic::Normals, gltf::Semantic::Colors(0)] {
                if prim.get(&semantic).is_some_and(|a| a.count() != n) {
                    return Err("glTF vertex attribute count mismatch".into());
                }
            }
            let reader = prim.reader(|b| buffers.get(b.index()).map(Vec::as_slice));
            let positions: Vec<_> = reader
                .read_positions()
                .ok_or("Cannot read glTF positions")?
                .map(|p| matrix.transform_point3(Vec3::from_array(p)))
                .collect();
            if positions.len() != n {
                return Err("Truncated glTF positions".into());
            }
            let normals: Option<Vec<_>> = reader
                .read_normals()
                .map(|a| a.map(|p| normal_matrix * Vec3::from_array(p)).collect());
            let colors: Option<Vec<_>> = reader.read_colors(0).map(|a| a.into_rgb_f32().collect());
            let indices: Vec<_> = match reader.read_indices() {
                Some(a) => a.into_u32().collect(),
                None if prim.indices().is_none() => (0..n as u32).collect(),
                None => return Err("Cannot read glTF indices".into()),
            };
            if indices.len() != index_count
                || normals.as_ref().is_some_and(|a| a.len() != n)
                || colors.as_ref().is_some_and(|a| a.len() != n)
            {
                return Err("Truncated glTF vertex attributes".into());
            }
            let base = prim.material().pbr_metallic_roughness().base_color_factor();
            let vertex_at = |i: u32| -> Result<_, String> {
                let i = i as usize;
                let p = *positions.get(i).ok_or("Invalid glTF vertex index")?;
                let normal = normals
                    .as_ref()
                    .and_then(|a| a.get(i))
                    .copied()
                    .unwrap_or(Vec3::ZERO);
                let factor = colors
                    .as_ref()
                    .and_then(|a| a.get(i))
                    .copied()
                    .unwrap_or([1.0; 3]);
                let rgb = [0, 1, 2].map(|k| (base[k] * factor[k]).clamp(0.0, 1.0).powf(1.0 / 2.2));
                Ok(vertex(p, normal, color(rgb)))
            };
            for i in 0..triangles {
                let (a, b, c) = match prim.mode() {
                    Mode::Triangles => (indices[i * 3], indices[i * 3 + 1], indices[i * 3 + 2]),
                    Mode::TriangleStrip if i % 2 == 0 => {
                        (indices[i], indices[i + 1], indices[i + 2])
                    }
                    Mode::TriangleStrip => (indices[i + 1], indices[i], indices[i + 2]),
                    Mode::TriangleFan => (indices[0], indices[i + 1], indices[i + 2]),
                    _ => unreachable!(),
                };
                let mut face = [vertex_at(a)?, vertex_at(b)?, vertex_at(c)?];
                if det < 0.0 {
                    face.swap(1, 2);
                }
                out.push(face)?;
            }
        }
    }
    for child in node.children() {
        walk(child, matrix, buffers, out, active, budget, depth + 1)?;
    }
    active.remove(&node.index());
    Ok(())
}
