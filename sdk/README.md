# FileLane 外部扩展 SDK

外部 EXE 与 FileLane 的 Cordis 宿主/子实例内部解耦；独立扩展版本和协议版本互不绑定。支持 V1 媒体、V2 多文件只读报告、V3 中性三角形网格。同一 worker 可以兼容多种协议。

## 包清单

ZIP 根目录：UTF-8 `manifest.json`、`bin/worker.exe`（Windows x64 原生 EXE）、可选许可证等。包内路径必须相对，不能使用 ..、绝对路径或链接。清单 schemaVersion 仍为 1。仅媒体旧包无需 worker.protocolVersion；声明可运行的非媒体能力必须注明 2 或更高：

```json
{
  "schemaVersion": 1,
  "id": "io.filelane.extensions.example",
  "name": "示例",
  "version": "1.0.0",
  "worker": {"entry": "bin/worker.exe", "protocolVersion": 2},
  "capabilities": [
    {"kind": "thumbnail", "extensions": ["example"]},
    {"kind": "preview", "extensions": ["example"]},
    {"kind": "tool", "id": "count-content", "label": "内容统计", "extensions": ["example"]},
    {"kind": "inspector", "id": "metadata", "label": "文件属性", "extensions": ["example"]},
    {"kind": "background", "id": "audit-snapshot", "label": "校验快照", "extensions": []}
  ]
}
```

同一种 kind 可有多个能力，用稳定 id 区分；缺省 id 取 kind，缺省 label 取扩展名。媒体 extensions 必须非空；非媒体 extensions 空数组表示支持任意普通文件。声明非媒体但 worker 为旧 V1 时，仅作为预留声明，不会被宿主调度。

## V1：thumbnail / preview

每次操作启动单次 worker，从 stdin 读取 JSON 至 EOF。老包和混合新包的媒体请求完全相同：

```json
{"protocolVersion":1,"operation":"thumbnail","path":"C:\\Temp\\input.example","outputPath":"C:\\Temp\\request\\output.png","maxWidth":256,"maxHeight":256}
```

输入为宿主私有只读副本路径，输出为宿主工作目录内尚不存在的 PNG 文件绝对路径。成功时仅写入该指定 PNG 并输出一行 `{"ok":true}`，失败时 `{"ok":false,"error":"原因"}`。不要返回自定义文件路径。尺寸 1–2048，SDK 媒体输入 48 MiB，最终 PNG ≤32 MiB。

## V2：tool / inspector / background

每次发送一次明确选中的文件（1–16 个、总 ≤512 MiB），不允许自行扫描其他目录。宿主提供私有只读路径、原始文件名与字节数。工具、检查器和后台模式使用同一个报告协议：

```json
{
  "protocolVersion": 2,
  "operation": "tool",
  "capabilityId": "count-content",
  "inputs": [{"path":"C:\\Temp\\private\\input.txt","fileName":"源文件.txt","sizeBytes":32}]
}
```

只返回结构化数据，不生成/写入文件、不改变原件或临时副本。格式示例：

```json
{"ok":true,"report":{"summary":"统计结果","fields":[{"label":"行数","value":3},{"label":"字节数","value":32,"unit":"B"},{"label":"可解析","value":true},{"label":"无数据","value":null}]}}
```

失败只输出 `{"ok":false,"error":"原因"}`。单次响应 ≤64 KiB、最多 128 个字段，value 必须是标量（string/number/boolean/null），不得返回 HTML、路径操作命令或任意嵌套对象。summary 可选；unit 可选。不要把输入里的文件名当新路径打开；读取只能调用本次 inputs 中的 path。后台能力是由宿主显式设置路径及周期后调用的**单次快照**，不是插件进程自行常驻、扫描、修改或计时。

## 共享 Rust SDK 入口

```rust
use filelane_extension_sdk::{run_report, Report, ReportRequest};
fn inspect(req: &ReportRequest) -> Result<Report, String> {
    // 必须核对 req.operation / capability_id 是否为本包声明的能力。
    let mut report = Report::new("选中文件属性");
    for input in &req.inputs {
        report.push("文件名", input.file_name.clone());
        report.measure("大小", input.size_bytes, "B");
    }
    Ok(report)
}
fn main() { run_report(inspect); }
```

- V1 入口 `run(render)` 与原 SDK 相同；纯 V2 用 `run_report(handler)`；混合包用 `run_extension(render,handler)`。
- `ReportInput::open`、`source(max)` 帮助验证大小并只读打开，插件仍须限制自己解码器的输入和资源消耗。媒体和报告均验证 protocol、文件名、文件数量、字节数、输出限制和单行 JSON 响应。
- 不需要主程序源码、GUI 或 Electron，也不强制 Rust。原生 EXE 仍在宿主的受限运行模式中执行，不代表绝对隔离；只安装信任的包，并核对 SHA256。

工作流与测试见 [仓库说明](../README.md)；[多模式真实验收](../docs/MULTIMODE_ACCEPTANCE.md)。

[V3 通用交互模型协议](MODEL.md)
