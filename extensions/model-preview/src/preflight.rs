//! Cheap structural checks before passing potentially abusive files to Assimp.
use crate::mesh::{MAX_MATERIALS, MAX_VERTICES};
use filelane_extension_sdk::model::MAX_TRIANGLES;
use serde_json::Value;

pub fn gltf(bytes: &[u8], binary: bool) -> Result<(), String> {
    let mut bin_size = None;
    let json = if binary {
        if bytes.len() < 20 || &bytes[..4] != b"glTF" {
            return Err("Invalid GLB magic/header".into());
        }
        let n = |off| u32::from_le_bytes(bytes[off..off + 4].try_into().unwrap()) as usize;
        if n(4) != 2 || n(8) != bytes.len() || n(12) > bytes.len() - 20 || &bytes[16..20] != b"JSON"
        {
            return Err("Invalid GLB chunk".into());
        }
        let json_end = 20 + n(12);
        let mut pos = json_end;
        while pos < bytes.len() {
            if bytes.len() - pos < 8 {
                return Err("Truncated GLB chunk header".into());
            }
            let len = n(pos);
            let end = pos
                .checked_add(8)
                .and_then(|x| x.checked_add(len))
                .ok_or("GLB chunk overflow")?;
            if end > bytes.len() || len % 4 != 0 {
                return Err("Invalid GLB chunk length".into());
            }
            if &bytes[pos + 4..pos + 8] == b"BIN\0" {
                if bin_size.replace(len).is_some() {
                    return Err("Duplicate GLB BIN chunk".into());
                }
            }
            pos = end;
        }
        &bytes[20..json_end]
    } else {
        if bytes.starts_with(b"glTF") {
            return Err("glTF content/extension mismatch".into());
        }
        bytes
    };
    let root: Value =
        serde_json::from_slice(json).map_err(|e| format!("Invalid glTF JSON: {e}"))?;
    let array = |key: &str| {
        root.get(key)
            .and_then(Value::as_array)
            .map(Vec::as_slice)
            .unwrap_or(&[])
    };
    let nodes = array("nodes");
    let meshes = array("meshes");
    let accessors = array("accessors");
    let buffers = array("buffers");
    if nodes.len() > 8192
        || meshes.len() > 4096
        || accessors.len() > 16000
        || buffers.len() > 128
        || array("materials").len() > MAX_MATERIALS
    {
        return Err("glTF structure count limit exceeded".into());
    }
    for b in buffers {
        let size = b
            .get("byteLength")
            .and_then(Value::as_u64)
            .ok_or("Invalid glTF buffer length")?;
        if size > 48 * 1024 * 1024 {
            return Err("glTF buffer size limit exceeded".into());
        }
        if let Some(uri) = b.get("uri") {
            let uri = uri.as_str().ok_or("Invalid glTF buffer URI")?;
            if !uri.starts_with("data:application/octet-stream;base64,")
                && !uri.starts_with("data:application/gltf-buffer;base64,")
            {
                return Err(
                    "External glTF buffers are not loaded; export GLB or embedded glTF".into(),
                );
            }
        } else if !binary || bin_size.is_none_or(|n| (n as u64) < size) {
            return Err("glTF buffer missing or truncated embedded data".into());
        }
    }
    for a in accessors {
        if a.get("count").and_then(Value::as_u64).unwrap_or(u64::MAX) > MAX_VERTICES as u64 * 3 {
            return Err("glTF accessor count limit exceeded".into());
        }
    }
    // Validate cycles from all nodes, even unreachable ones. Don't hand an
    // invalid graph to a native recursive importer.
    let mut states = vec![0u8; nodes.len()];
    fn visit(i: usize, nodes: &[Value], state: &mut [u8], depth: u32) -> Result<(), String> {
        if i >= nodes.len() || depth >= 64 {
            return Err("glTF hierarchy depth or index limit exceeded".into());
        }
        if state[i] == 1 {
            return Err("Cyclic glTF scene".into());
        }
        if state[i] == 2 {
            return Ok(());
        }
        state[i] = 1;
        if let Some(children) = nodes[i].get("children") {
            let children = children.as_array().ok_or("Invalid glTF children")?;
            for child in children {
                let index = child.as_u64().ok_or("Invalid glTF child index")?;
                if index >= nodes.len() as u64 {
                    return Err("Invalid glTF child index".into());
                }
                visit(index as usize, nodes, state, depth + 1)?;
            }
        }
        state[i] = 2;
        Ok(())
    }
    // Enforce the glTF single-parent hierarchy before walking from roots.
    // This also avoids a malicious multiply-parented graph causing exponential
    // instancing allocations in Assimp.
    let mut parents = vec![0u8; nodes.len()];
    for n in nodes {
        if let Some(children) = n.get("children") {
            for child in children.as_array().ok_or("Invalid glTF children")? {
                let index = child.as_u64().ok_or("Invalid glTF child")?;
                if index >= nodes.len() as u64 {
                    return Err("Invalid glTF child".into());
                }
                parents[index as usize] += 1;
                if parents[index as usize] > 1 {
                    return Err("glTF node has multiple parents".into());
                }
            }
        }
    }
    for (i, p) in parents.iter().enumerate() {
        if *p == 0 {
            visit(i, nodes, &mut states, 0)?;
        }
    }
    if states.contains(&0) {
        return Err("Cyclic glTF hierarchy".into());
    }
    // Bound potential triangle fan/strip/index counts from declared accessors.
    for mesh in meshes {
        let primitives = mesh
            .get("primitives")
            .and_then(Value::as_array)
            .ok_or("Invalid glTF primitives")?;
        if primitives.len() > 4096 {
            return Err("glTF primitive limit exceeded".into());
        }
        for p in primitives {
            if let Some(index) = p.get("indices").and_then(Value::as_u64) {
                let a = accessors
                    .get(index as usize)
                    .ok_or("Invalid glTF index accessor")?;
                if a.get("count").and_then(Value::as_u64).unwrap_or(u64::MAX)
                    > (MAX_TRIANGLES * 3) as u64
                {
                    return Err("glTF triangle limit exceeded".into());
                }
            }
        }
    }
    Ok(())
}
