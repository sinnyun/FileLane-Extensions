# FileLane 外部扩展 SDK，协议 v1

外部 EXE 只是一项能力实现，与 FileLane 的 Cordis 主宿主/子实例内部代码解耦。协议版本与扩展自身三段版本独立。当前宿主实现 thumbnail/preview；tool、inspector、background 可作为未来 manifest 能力种类，但当前不能通过它们执行功能。

根 ZIP 的约定是 UTF-8 manifest.json + bin/worker.exe（Windows x64 原生 EXE）+ 可选许可证等文件。路径必须是包内相对路径，不可含 ..、绝对路径、链接。声明类型例如：

```json
{
  "schemaVersion": 1,
  "id": "io.filelane.extensions.example",
  "name": "示例",
  "version": "1.0.0",
  "description": "真实实现说明",
  "worker": {"entry":"bin/worker.exe"},
  "capabilities": [
    {"kind": "thumbnail", "extensions": ["example"]},
    {"kind": "preview", "extensions": ["example"]}
  ]
}
```

每次操作启动一个 worker 进程，不带命令行参数。进程从 stdin 接收 UTF-8 JSON（结束后 EOF）：

```json
{"protocolVersion":1,"operation":"thumbnail","path":"C:\\Temp\\source.example","outputPath":"C:\\Temp\\request\\output.png","maxWidth":256,"maxHeight":256}
```

宿主传入的输入和输出是绝对路径，输入为只读源文件副本或路径，输出为宿主专用请求目录中尚不存在的 PNG 文件。Worker 成功时仅在成功渲染后创建并写入该路径（失败结果由宿主丢弃），且仅 stdout 输出一行 `{"ok":true}`；失败则输出 `{"ok":false,"error":"原因"}`，诊断日志须写 stderr。禁止自行返回/读取新的目标路径、写入源文件或调用其它应用。

SDK 仅依赖 serde/serde_json，检查协议、操作、尺寸上限 2048、输入上限 48 MiB、输出上限 32 MiB、绝对路径和拒绝覆盖，渲染器返回 PNG 字节。真正的图片与尺寸限制也由宿主重新验证。独立程序不等于沙箱：只安装信任的扩展。通用 worker 函数：

```rust
use filelane_extension_sdk::{run, Request};
fn render(req: &Request) -> Result<Vec<u8>, String> {
    let source = req.source()?;
    // 透过合适的库解码/渲染 source；
    // 按 req.fit(..) 的尺寸约束返回实际 PNG 编码数据。
    todo!()
}
fn main() { run(render); }
```

新 EXE 可以使用任何语言，前提是完全遵守该协议；不强制 Rust SDK，不需复制宿主。SDK 不含主程序 API、GUI 框架或 Electron。
