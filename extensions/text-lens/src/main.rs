use filelane_extension_sdk::{run_report, Report, ReportInput, ReportRequest};
use serde_json::Value;
use unicode_segmentation::UnicodeSegmentation;

const FILE_LIMIT: u64 = 8 * 1024 * 1024;
const TOTAL_LIMIT: u64 = 32 * 1024 * 1024;

struct Decoded {
    text: String,
    encoding: &'static str,
    bom: bool,
}

fn decode(input: &ReportInput) -> Result<Decoded, String> {
    let bytes = input.source(FILE_LIMIT)?;
    let unsupported = || format!("{} 不是有效 UTF-8 或带 BOM 的 UTF-16 文本", input.short_name());
    if bytes.starts_with(&[0xFF, 0xFE]) || bytes.starts_with(&[0xFE, 0xFF]) {
        let little = bytes[0] == 0xFF;
        if bytes.len() % 2 != 0 { return Err(unsupported()); }
        let units = bytes[2..].chunks_exact(2).map(|c| {
            if little { u16::from_le_bytes([c[0], c[1]]) } else { u16::from_be_bytes([c[0], c[1]]) }
        }).collect::<Vec<_>>();
        let text = String::from_utf16(&units).map_err(|_| unsupported())?;
        if text.contains('\0') { return Err(unsupported()); }
        Ok(Decoded { text, encoding: if little { "UTF-16 LE" } else { "UTF-16 BE" }, bom:true })
    } else {
        let bom = bytes.starts_with(&[0xEF, 0xBB, 0xBF]);
        let text = std::str::from_utf8(if bom { &bytes[3..] } else { &bytes })
            .map_err(|_| unsupported())?.to_string();
        if text.contains('\0') { return Err(unsupported()); }
        Ok(Decoded { text, encoding: "UTF-8", bom })
    }
}

#[derive(Default)]
struct Metrics {
    chars: usize,
    words: usize,
    han: usize,
    lines: usize,
    longest_line: usize,
    endings: &'static str,
    final_newline: bool,
}

fn metrics(text: &str) -> Metrics {
    let bytes = text.as_bytes();
    let (mut lf, mut crlf, mut cr) = (0usize,0usize,0usize);
    let mut i = 0usize;
    while i < bytes.len() {
        match bytes[i] {
            b'\r' if bytes.get(i+1) == Some(&b'\n') => { crlf += 1; i += 2; }
            b'\r' => { cr += 1; i += 1; }
            b'\n' => { lf += 1; i += 1; }
            _ => i += 1,
        }
    }
    let final_newline = text.ends_with(['\n', '\r']);
    let endings = match (lf != 0, crlf != 0, cr != 0) {
        (false,false,false) => "无",
        (true,false,false) => "LF",
        (false,true,false) => "CRLF",
        (false,false,true) => "CR",
        _ => "混合",
    };
    Metrics {
        chars: text.chars().count(),
        words: text.unicode_words().count(),
        han: text.chars().filter(|c| matches!(*c as u32, 0x3400..=0x4DBF | 0x4E00..=0x9FFF | 0xF900..=0xFAFF | 0x20000..=0x323AF)).count(),
        lines: lf + crlf + cr + usize::from(!text.is_empty() && !final_newline),
        longest_line: text.split(['\r','\n']).map(|line| line.chars().count()).max().unwrap_or(0),
        endings,
        final_newline,
    }
}

fn supported(input: &ReportInput) -> bool {
    matches!(input.extension().as_str(), "txt" | "md" | "markdown" | "json" | "xml" | "csv" | "tsv" | "log")
}
fn label(input: &ReportInput, index: usize, multiple: bool, field: &str) -> String {
    if multiple { format!("[{}] {} · {}",index+1,input.short_name(),field) } else { field.to_owned() }
}

fn json_report(req: &ReportRequest) -> Result<Report, String> {
    let mut report = Report::new("JSON 结构检查（不修改源文件）");
    let multiple = req.inputs.len() > 1;
    for (index,input) in req.inputs.iter().enumerate() {
        if input.extension() != "json" { return Err("JSON 结构检查仅接受 .json 文件".into()); }
        let decoded = decode(input)?;
        let value: Value = serde_json::from_str(&decoded.text).map_err(|e| format!("{}: {e}",input.short_name()))?;
        let name = |field| label(input,index,multiple,field);
        let (kind, entries) = match &value {
            Value::Object(m) => ("对象",m.len()),
            Value::Array(a) => ("数组",a.len()),
            Value::String(_) => ("字符串",0),
            Value::Number(_) => ("数字",0),
            Value::Bool(_) => ("布尔值",0),
            Value::Null => ("null",0),
        };
        let mut stack = vec![&value];
        let mut nodes = 0u64;
        while let Some(node) = stack.pop() {
            nodes += 1;
            match node {
                Value::Object(map) => stack.extend(map.values()),
                Value::Array(list) => stack.extend(list),
                _ => (),
            }
        }
        let keys = value.as_object().map(|m| m.keys().take(12).map(|k|k.chars().take(32).collect::<String>()).collect::<Vec<_>>().join("、")).unwrap_or_default();
        report.push(name("文件名"),input.file_name.clone());
        report.push(name("JSON 有效"),true);
        report.push(name("根类型"),kind);
        report.push(name("根项目数"),entries as u64);
        report.push(name("结构节点数"),nodes);
        report.push(name("根键示例"),keys);
    }
    Ok(report)
}

fn quality_report(req: &ReportRequest) -> Result<Report, String> {
    let mut report = Report::new("文本排版质量：核对空白行、行尾空格/Tab、混合换行和最长行");
    let multiple = req.inputs.len() > 1;
    for (index, input) in req.inputs.iter().enumerate() {
        if !supported(input) { return Err(format!("不支持的文本格式：{}", input.short_name())); }
        let doc = decode(input)?;
        let metrics = metrics(&doc.text);
        let normalized = doc.text.replace("\r\n", "\n").replace('\r', "\n");
        let mut blank = 0u64;
        let mut trailing = 0u64;
        for line in normalized.split_terminator('\n') {
            if line.trim().is_empty() { blank += 1; }
            if line.ends_with([' ', '\t']) { trailing += 1; }
        }
        let tabs = doc.text.chars().filter(|&c| c == '\t').count();
        let name = |field| label(input, index, multiple, field);
        report.push(name("文件名"), input.file_name.clone());
        report.push(name("行数"), metrics.lines as u64);
        report.push(name("空白行数"), blank);
        report.push(name("尾部空白行数"), trailing);
        report.push(name("制表符数"), tabs as u64);
        report.push(name("最长行字符数"), metrics.longest_line as u64);
        report.push(name("混合换行"), metrics.endings == "混合");
    }
    Ok(report)
}
fn handler(req: &ReportRequest) -> Result<Report,String> {
    if req.inputs.iter().map(|i|i.size_bytes).sum::<u64>() > TOTAL_LIMIT {
        return Err("文本分析单次最多 32 MiB、每文件最多 8 MiB".into());
    }
    if req.operation == "inspector" && req.capability_id == "json-structure" {
        return json_report(req);
    }
    if req.operation == "inspector" && req.capability_id == "text-quality" {
        return quality_report(req);
    }
    let mode = match (req.operation.as_str(),req.capability_id.as_str()) {
        ("tool","text-statistics") => "tool",
        ("inspector","text-metadata") => "inspector",
        ("background","text-snapshot") => "background",
        _ => return Err("未声明的文本分析能力".into()),
    };
    let mut report = Report::new(match mode {
        "tool" => "文本统计（词数依据 Unicode 分词边界；汉字另计）",
        "inspector" => "文本格式属性",
        _ => "当前文件文本统计快照（仅本次采样，不写入源文件）",
    });
    let multiple = req.inputs.len() > 1;
    let mut total = Metrics::default();
    let mut total_bytes = 0;
    for (index,input) in req.inputs.iter().enumerate() {
        if !supported(input) { return Err(format!("不支持的文本格式：{}",input.short_name())); }
        let doc = decode(input)?;
        let m = metrics(&doc.text);
        let name = |field| label(input,index,multiple,field);
        total_bytes += input.size_bytes;
        total.chars += m.chars;
        total.words += m.words;
        total.han += m.han;
        total.lines += m.lines;
        report.push(name("文件名"),input.file_name.clone());
        report.measure(name("文件大小"),input.size_bytes,"B");
        if mode == "inspector" {
            report.push(name("编码"),doc.encoding);
            report.push(name("含 BOM"),doc.bom);
            report.push(name("换行符"),m.endings);
            report.push(name("末尾换行"),m.final_newline);
            report.push(name("行数"),m.lines as u64);
            report.push(name("字符数"),m.chars as u64);
        } else {
            report.push(name("行数"),m.lines as u64);
            report.push(name("字符数"),m.chars as u64);
            report.push(name("词数"),m.words as u64);
            report.push(name("汉字数"),m.han as u64);
            if mode == "tool" {
                report.push(name("最长行字符数"),m.longest_line as u64);
            }
        }
    }
    if mode != "inspector" {
        report.push("文件数",req.inputs.len() as u64);
        report.measure("总字节数",total_bytes,"B");
        report.push("总字符数",total.chars as u64);
        report.push("总词数",total.words as u64);
        report.push("总汉字数",total.han as u64);
        report.push("总行数",total.lines as u64);
    }
    Ok(report)
}
fn main() { run_report(handler); }
