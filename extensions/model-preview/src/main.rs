mod load;
mod mesh;
mod preflight;
mod render;
mod textures;

use crate::mesh::MAX_SOURCE;
use filelane_extension_sdk::{
    model::{run_model_extension, ModelRequest},
    Report, ReportRequest, Request,
};
use std::path::Path;

fn extension(p: &Path) -> String {
    p.extension()
        .and_then(|x| x.to_str())
        .unwrap_or("")
        .to_ascii_lowercase()
}
fn render_png(req: &Request) -> Result<Vec<u8>, String> {
    let model = load::load(&req.source()?, &extension(&req.path))?;
    render::png(
        &model,
        req.max_width,
        req.max_height,
        req.operation == "thumbnail",
    )
}
fn model(req: &ModelRequest) -> Result<Vec<u8>, String> {
    let mesh = load::load(&req.source()?, &extension(&req.path))?;
    if req.protocol_version == 4 {
        mesh.encode_v4()
    } else {
        Ok(mesh.encode_v3())
    }
}
fn report(req: &ReportRequest) -> Result<Report, String> {
    if req.operation != "inspector" || req.capability_id != "model-metadata" {
        return Err("Unknown model capability".into());
    }
    if req.inputs.len() > 4 || req.inputs.iter().map(|i| i.size_bytes).sum::<u64>() > MAX_SOURCE * 2
    {
        return Err("Model inspector limited to four files / 96 MiB total".into());
    }
    let mut result = Report::new("实际读取源模型并计算静态网格属性");
    for (i, input) in req.inputs.iter().enumerate() {
        let mesh = load::load(&input.source(MAX_SOURCE)?, &input.extension())?;
        let label = |n: &str| {
            if req.inputs.len() > 1 {
                format!("[{}] {} · {n}", i + 1, input.short_name())
            } else {
                n.to_owned()
            }
        };
        result.push(label("格式"), mesh.format);
        result.push(label("三角形数"), mesh.triangles.len() as u64);
        result.push(label("解析顶点数"), mesh.source_vertices as u64);
        for (key, size) in ["X 宽度", "Y 高度", "Z 深度"]
            .into_iter()
            .zip(mesh.dimensions)
        {
            result.push(label(key), size);
        }
        result.push(label("材质"), mesh.material_note);
        result.push(label("材质数"), mesh.materials.len() as u64);
        result.push(label("已加载内嵌贴图"), mesh.textures.len() as u64);
        result.push(label("未加载的外部贴图"), mesh.unresolved_textures as u64);
    }
    Ok(result)
}
fn main() {
    run_model_extension(render_png, report, model);
}
