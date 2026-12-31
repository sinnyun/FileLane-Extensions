use filelane_extension_sdk::{run_report, Report, ReportInput, ReportRequest};
use sha2::{Digest, Sha256};
use std::{collections::{BTreeMap,BTreeSet}, io::Read};

fn hash(input: &ReportInput) -> Result<String,String> {
    let mut file = input.open()?.take(input.size_bytes + 1);
    let mut digest = Sha256::new();
    let mut buffer = [0u8; 128 * 1024];
    let mut bytes = 0u64;
    loop {
        let n = file.read(&mut buffer).map_err(|e|e.to_string())?;
        if n == 0 { break; }
        bytes += n as u64;
        digest.update(&buffer[..n]);
    }
    if bytes != input.size_bytes { return Err(format!("文件读取时变化：{}",input.short_name())); }
    Ok(format!("{:x}",digest.finalize()))
}

fn sidecar(input: &ReportInput) -> bool {
    matches!(input.extension().as_str(),"sha256"|"sha256sum")
}
fn name_key(name: &str) -> String { name.to_lowercase() }
fn plain_name(name:&str) -> bool {
    !name.is_empty() && name != "." && name != ".." && !name.chars().any(|c|c.is_control() || matches!(c,'/'|'\\'|':'))
}
fn field_label(input: &ReportInput, index: usize, multiple: bool, field: &str) -> String {
    if multiple { format!("[{}] {} · {}",index+1,input.short_name(),field) } else { field.to_string() }
}

fn verify(req: &ReportRequest) -> Result<Report,String> {
    let mut targets = BTreeMap::new();
    let checks = req.inputs.iter().filter(|i|sidecar(i)).collect::<Vec<_>>();
    for input in req.inputs.iter().filter(|i|!sidecar(i)) {
        if targets.insert(name_key(&input.file_name),input).is_some() {
            return Err("选中文件中存在重复文件名，无法安全区分校验目标".into());
        }
    }
    if checks.is_empty() || targets.is_empty() {
        return Err("请同时选择 SHA256/.sha256sum 校验单和相应原文件".into());
    }
    let mut expected = BTreeMap::<String,String>::new();
    for input in checks {
        let bytes = input.source(128 * 1024)?;
        let text = std::str::from_utf8(&bytes).map_err(|_|"SHA256 校验单必须为 UTF-8 文本")?.trim_start_matches('\u{feff}');
        for line in text.lines().map(str::trim).filter(|s|!s.is_empty()&&!s.starts_with('#')) {
            if line.len() < 64 || !line.as_bytes()[..64].iter().all(u8::is_ascii_hexdigit) {
                return Err(format!("无效的 SHA256 校验单：{}",input.short_name()));
            }
            let hex = line[..64].to_ascii_lowercase();
            let rest = line[64..].trim_start().trim_start_matches('*').trim();
            let derived;
            let name = if rest.is_empty() {
                derived = input.file_name.rsplit_once('.').map(|(base,_)|base).unwrap_or("");
                derived
            } else {
                if line.as_bytes().get(64).is_some_and(|b| !b.is_ascii_whitespace()) {
                    return Err("SHA256 校验单的摘要与文件名需要空白分隔".into());
                }
                rest
            };
            if !plain_name(name) {
                return Err("校验单不得包含绝对路径、相对目录或控制字符；只匹配选中文件名".into());
            }
            let key = name_key(name);
            if !targets.contains_key(&key) {
                return Err(format!("校验单包含未选中的文件：{name}"));
            }
            if let Some(old)=expected.insert(key,hex.clone()) {
                if old != hex { return Err(format!("同一文件存在冲突的 SHA256：{name}")); }
            }
        }
    }
    if expected.len() != targets.len() {
        return Err("校验单未覆盖所有选中的原文件".into());
    }
    let mut report=Report::new("SHA256 校验单与所选原文件比较（不从校验单路径打开文件）");
    let mut matched=0u64;
    let multiple=targets.len()>1;
    for (index,(key,input)) in targets.iter().enumerate() {
        let actual=hash(input)?;
        let expected_hash=&expected[key];
        let equal=&actual == expected_hash;
        matched += u64::from(equal);
        let label=|field|field_label(input,index,multiple,field);
        report.push(label("文件名"),input.file_name.clone());
        report.push(label("期望 SHA256"),expected_hash.clone());
        report.push(label("实际 SHA256"),actual);
        report.push(label("一致"),equal);
    }
    let total=targets.len() as u64;
    report.push("校验一致",matched==total);
    report.push("匹配数",matched);
    report.push("不匹配数",total-matched);
    Ok(report)
}

fn handler(req:&ReportRequest)->Result<Report,String>{
    if req.operation == "tool" && req.capability_id == "verify-sha256" { return verify(req); }
    let summary=match (req.operation.as_str(),req.capability_id.as_str()) {
        ("tool","sha256-report")=>"SHA256 内容指纹报告",
        ("inspector","file-fingerprint")=>"文件内容指纹与大小",
        ("background","integrity-snapshot")=>"当前文件 SHA256 完整性快照（本次采样；宿主保存计划及状态）",
        _=>return Err("未声明的文件校验能力".into()),
    };
    let mut report=Report::new(summary);
    let multiple=req.inputs.len()>1;
    let mut seen=BTreeSet::new();
    let mut total=0u64;
    for (index,input) in req.inputs.iter().enumerate() {
        if !seen.insert(input.path.clone()) { return Err("同一输入文件被重复传入".into()); }
        let label=|name|field_label(input,index,multiple,name);
        let fingerprint=hash(input)?;
        report.push(label("文件名"),input.file_name.clone());
        report.measure(label("文件大小"),input.size_bytes,"B");
        report.push(label("SHA256"),fingerprint);
        total += input.size_bytes;
    }
    report.push("文件数",req.inputs.len() as u64);
    report.measure("总字节数",total,"B");
    Ok(report)
}
fn main(){run_report(handler);}
