# V3 通用可交互模型预览（mesh）

清单中 `worker.protocolVersion=3` 且包含 `{"kind":"preview","previewMode":"mesh","extensions":["obj"]}` 时，宿主读取可交互网格；仍保留 V1 缩略图与 PNG 预览、V2 检查器。SDK 入口 `filelane_extension_sdk::model::run_model_extension(media,report,model)`。

```json
{"protocolVersion":3,"operation":"model","path":"C:\\Temp\\private\\input.obj","outputPath":"C:\\Temp\\request\\preview.flmesh"}
```

只允许宿主提供的绝对路径，只读单个副本，源文件限 48 MiB；指定尚不存在的 `.flmesh` 输出。成功后响应仍只含 `{"ok":true}`。文件为精确二进制结构：

| 字节位置 | 内容 |
| --- | --- |
| 0..8 | ASCII `FLMESH01` |
| 8..12 | u32 LE 三角形数 N，1…250,000 |
| 12..12+84*N | 各三角形 3 个顶点，每个顶点恰好 28 字节 |

顶点为 6 个 float32 LE：归一化 x/y/z、单位法线 nx/ny/nz；再附 4 个 RGBA 无符号字节（alpha 必须 255）。坐标以原始包围盒中心为零点，除以最大半边长，[-1,1]，右手 Y-up 坐标。法线分量有限且在 [-1,1]，长度 0.9–1.1。最大 21,000,012 字节。无外链、任意路径、HTML、脚本、纹理或嵌套格式。主程序独立校验，不信任 worker 的声明。

通用前端网格查看器接入此协议，所有未来发布的模型格式扩展都使用同一交互能力，不在主程序按格式单独处理。
