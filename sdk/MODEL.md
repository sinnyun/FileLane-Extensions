# V3/V4 通用交互模型协议

V1 PNG、V2 报告兼容原有。Manifest 仍为 schemaVersion 1；`worker.protocolVersion=3` 或 4，capability `{"kind":"preview","previewMode":"mesh","extensions":["obj"]}`。宿主只读取安全中性网格。

```json
{"protocolVersion":4,"operation":"model","path":"C:\\Temp\\private\\input.obj","outputPath":"C:\\Temp\\request\\preview.flmesh"}
```

仅宿主提供的绝对路径，单个私有源副本限 48 MiB；输出必须为尚不存在的 `.flmesh` 文件。成功 `{"ok":true}`；主程序再次独立严格校验。所有数据无路径、URI、脚本或任意嵌套对象。

## V3 FLMESH01

头 8 字节 ASCII `FLMESH01` + u32LE 非零三角面数 N（≤250,000）。随后 N×3 个顶点，每顶点 28 字节：位置与法线共 6 个 f32LE + RGBA8（A=255）。输出最大 21,000,012 字节。V4 worker 仍可响应 V3 request，纹理降级为采样顶点色。

## V4 FLMESH02

头 24 字节：8 字节 ASCII `FLMESH02`，四个 u32LE 分别为三角面数（1..250,000）、非空材质 run 数（1..128）、纹理数（0..32）、reserved 0。

材质 run 记录各 24 字节：u32LE 起始三角形索引、三角形数、纹理索引（UINT32_MAX 表示无纹理）；f32LE 金属度、粗糙度（均 [0,1]）；RGBA8 基准色（A=255）。按 run 顺序无间隙覆盖所有面。

全部顶点顺序紧接其后，每顶点 36 字节：XYZ 3 个 f32LE，法线 XYZ 3 个 f32LE，UV 2 个 f32LE（每项有限且 abs≤8192，U右/V下，repeat），RGBA8 顶点 tint（A=255）。

随后纹理，每纹理 u32LE width,height（1..2048）与恰好 width×height×4 RGBA8，按行自上而下。总体纹理字节 ≤32 MiB，总 payload ≤64 MiB。无额外尾随字节。基础材质 RGB、顶点 tint、纹理 RGB 字节使用 sRGB 表示，物理渲染时解码到线性混色；素材既有线性 glTF 色因子应先转换 sRGB。纹理 alpha 保留，交互透明混合策略取决于 viewer 能力。

两协议位置均为右手 Y-up，源模型包围盒中心置零、按最大半边长统一归一化 [-1,1]。法线各分量有限且 [-1,1]，长度 [0.9,1.1]。主程序验证协议、整个文件再解析，任何失败保持静态 PNG 回退。

Rust SDK `filelane_extension_sdk::model::run_model_extension(media,report,model)` 根据版本分发并检查 output。未来新增模型格式扩展仍使用同一种 UI 交互能力。
