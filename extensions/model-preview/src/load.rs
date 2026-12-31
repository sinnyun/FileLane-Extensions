use crate::{
    mesh::{
        color, vertex, Builder, Mesh, SurfaceMaterial, MAX_MATERIALS, MAX_SOURCE, MAX_VERTICES,
    },
    textures::Textures,
};
use asset_importer::{
    io::MemoryFileSystem, material::TextureType, node::Node, postprocess::PostProcessSteps as P,
    Importer, Scene,
};
use filelane_extension_sdk::model::MAX_TRIANGLES;
use glam::{Mat3, Mat4, Vec3};

pub fn load(bytes: &[u8], extension: &str) -> Result<Mesh, String> {
    let format = match extension {
        "obj" => "OBJ",
        "stl" => "STL",
        "glb" => "GLB",
        "gltf" => "glTF",
        "fbx" => "FBX",
        "3ds" => "3DS",
        "dae" => "DAE",
        "ply" => "PLY",
        _ => return Err("Unsupported model extension".into()),
    };
    if bytes.is_empty() || bytes.len() as u64 > MAX_SOURCE {
        return Err("Empty or oversized model".into());
    }
    if matches!(extension, "glb" | "gltf") {
        crate::preflight::gltf(bytes, extension == "glb")?;
    }
    // Preflight plain OBJ and STL before C++ parsing can allocate large arrays.
    if extension == "obj" {
        let text = std::str::from_utf8(bytes).map_err(|_| "OBJ must be UTF-8")?;
        let mut faces = 0usize;
        let mut mutverts = 0;
        for line in text.lines() {
            if line.len() > 1024 * 1024 {
                return Err("Overlong OBJ line".into());
            }
            let mut tokens = line.split('#').next().unwrap_or("").split_whitespace();
            match tokens.next() {
                Some("v" | "vn" | "vt") => {
                    let max_fields = if line.trim_start().starts_with("vt") {
                        3
                    } else {
                        7
                    };
                    for t in tokens.take(max_fields) {
                        if t.parse::<f32>().ok().is_none_or(|x| !x.is_finite()) {
                            return Err("Invalid OBJ numeric vertex attribute".into());
                        }
                    }
                    mutverts += 1;
                    if mutverts > MAX_VERTICES * 3 {
                        return Err("OBJ vertex limit exceeded".into());
                    }
                }
                Some("f") => {
                    faces += tokens.count().saturating_sub(2);
                    if faces > MAX_TRIANGLES {
                        return Err("OBJ triangle limit exceeded".into());
                    }
                }
                _ => {}
            }
        }
    }
    if extension == "stl" && bytes.len() >= 84 {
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
        } else if std::str::from_utf8(bytes)
            .map_err(|_| "Invalid STL")?
            .split_whitespace()
            .filter(|x| *x == "facet")
            .take(MAX_TRIANGLES + 1)
            .count()
            > MAX_TRIANGLES
        {
            return Err("STL triangle limit exceeded".into());
        }
    }
    // Assimp receives a virtual filename and exactly one memory entry. Its IO
    // callbacks cannot read host files, even if the source requests absolute
    // paths, network URIs, or external sidecar data.
    let name = format!("model.{extension}");
    let mut fs = MemoryFileSystem::new();
    fs.add_file(name.clone(), bytes.to_vec());
    let flags = P::TRIANGULATE
        | P::JOIN_IDENTICAL_VERTICES
        | P::GEN_SMOOTH_NORMALS
        | P::SORT_BY_PTYPE
        | P::VALIDATE_DATA_STRUCTURE
        | P::FLIP_UVS;
    let scene = Importer::new()
        .read_file(&name)
        .with_file_system(fs)
        .with_property_float("PP_GSN_MAX_SMOOTHING_ANGLE", 60.0)
        .with_post_process(flags)
        .import()
        .map_err(|e| format!("Assimp import failed: {e}"))?;
    if scene.num_meshes() > 4096 || scene.num_materials() > MAX_MATERIALS {
        return Err("Assimp scene mesh or material count limit exceeded".into());
    }
    let is_linear = matches!(extension, "glb" | "gltf");
    let to_color = if is_linear {
        crate::mesh::linear_color
    } else {
        crate::mesh::color
    };
    let mut material_data = vec![];
    let mut textures = Textures::new();
    let mut channels = vec![];
    for mat in scene.materials() {
        let tex = mat
            .base_color_texture(0)
            .or_else(|| mat.texture(TextureType::Diffuse, 0));
        let t = tex
            .as_ref()
            .map(|t| textures.get(&scene, t))
            .transpose()?
            .flatten();
        channels.push(tex.as_ref().map(|x| x.uv_index as usize).unwrap_or(0));
        // Material factor and vertex tint are deliberately separate; renderer
        // multiplies those with the embedded texel.
        let color = mat
            .base_color()
            .map(|c| [c.x, c.y, c.z])
            .or_else(|| mat.diffuse_color().map(|c| [c.x, c.y, c.z]));
        let [r, g, b] = color.map(to_color).unwrap_or(crate::mesh::DEFAULT_COLOR);
        let finite = |v: Option<f32>, fallback: f32| {
            v.filter(|x| x.is_finite())
                .unwrap_or(fallback)
                .clamp(0.0, 1.0)
        };
        material_data.push(SurfaceMaterial {
            base_color: [r, g, b, 255],
            metallic: finite(mat.metallic_factor(), 0.0),
            roughness: finite(mat.roughness_factor(), 0.8),
            base_color_texture: t,
        });
    }
    if material_data.is_empty() {
        material_data.push(SurfaceMaterial::default());
        channels.push(0);
    }
    let mut b = Builder::new();
    let root = scene.root_node().ok_or("Assimp scene has no root")?;
    let mut budget = 0usize;
    let basis = if extension == "stl" {
        Mat4::from_rotation_x(-std::f32::consts::FRAC_PI_2)
    } else {
        Mat4::IDENTITY
    };
    walk(
        &scene,
        root,
        basis,
        &mut b,
        &channels,
        &mut budget,
        0,
        is_linear,
    )?;
    b.finish(format, material_data, textures.values, textures.unresolved)
}
fn walk(
    scene: &Scene,
    node: Node,
    parent: Mat4,
    b: &mut Builder,
    channels: &[usize],
    budget: &mut usize,
    depth: usize,
    is_linear: bool,
) -> Result<(), String> {
    if depth >= 64 || *budget >= 8192 {
        return Err("Model node hierarchy limit exceeded".into());
    }
    *budget += 1;
    let matrix = parent * Mat4::from_cols_array_2d(&node.transformation().to_cols_array_2d());
    if !matrix.is_finite() {
        return Err("Invalid Assimp node transform".into());
    }
    let mat = Mat3::from_mat4(matrix);
    let det = mat.determinant();
    let normal_mat = if det.is_finite() && det.abs() > 1e-20 {
        mat.inverse().transpose()
    } else {
        Mat3::ZERO
    };
    for idx in node.mesh_indices_iter() {
        let m = scene.mesh(idx).ok_or("Invalid Assimp mesh index")?;
        let n = m.num_vertices();
        b.add_vertices(n)?;
        if m.num_faces() > b.remaining() {
            return Err("Model triangle count limit exceeded".into());
        }
        let material = m.material_index();
        let channel = *channels
            .get(material)
            .ok_or("Invalid Assimp material index")?;
        let positions = m.vertices_raw();
        let normals = m.normals_raw();
        let uv = m.texture_coords_raw(channel);
        let colors = m.vertex_colors_raw(0);
        if positions.len() != n {
            return Err("Invalid Assimp vertex positions".into());
        }
        let make = |i: u32| -> Result<_, String> {
            let i = i as usize;
            let p = positions.get(i).ok_or("Invalid Assimp face index")?;
            let p = matrix.transform_point3(Vec3::new(p.x, p.y, p.z));
            let normal = normals
                .get(i)
                .map(|v| normal_mat * Vec3::new(v.x, v.y, v.z))
                .unwrap_or(Vec3::ZERO);
            let uv = uv.get(i).map(|v| [v.x, v.y]).unwrap_or([0.0; 2]);
            let tint = colors
                .get(i)
                .map(|c| {
                    if is_linear {
                        crate::mesh::linear_color([c.r, c.g, c.b])
                    } else {
                        color([c.r, c.g, c.b])
                    }
                })
                .unwrap_or([255; 3]);
            Ok(vertex(p, normal, tint, uv))
        };
        for f in m.faces() {
            let i = f.indices();
            if i.len() != 3 {
                continue;
            }
            let mut face = [make(i[0])?, make(i[1])?, make(i[2])?];
            if det < 0.0 {
                face.swap(1, 2);
            }
            b.push(face, material)?;
        }
    }
    for child in node.children() {
        walk(
            scene,
            child,
            matrix,
            b,
            channels,
            budget,
            depth + 1,
            is_linear,
        )?;
    }
    Ok(())
}
