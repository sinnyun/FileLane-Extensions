# 3D 模型查看与缩略图

Windows x64 原生 ZIP，稳定 ID `io.filelane.extensions.model-preview`，独立版本 1.0.0。使用官方 Rust 库： [tobj](https://github.com/Twinklebear/tobj) 4.0.3、[stl_io](https://crates.io/crates/stl_io) 0.8.5、[gltf](https://github.com/gltf-rs/gltf) 1.4.1、[glam](https://github.com/bitshifter/glam-rs) 0.30.9；像素输出使用 `png` 0.17.16。无需 Blender、Assimp DLL、GPU 或三维编辑器即可生成缩略图。按通用 V3 FLMESH01 导出归一化网格供主程序旋转/缩放，加载一次几何，不为每次鼠标拖动重新解析文件。

| 文件格式 | 能力 |
| --- | --- |
| .obj | 三角/可扇形剖分的多边形、法线、顶点色。引用外部 MTL/贴图不读取。 |
| .stl | 二进制、ASCII；统一材质，按 STL 常见 Z-up 转 Y-up。 |
| .glb | glTF 2.0 二进制，场景层级和局部变换、基础材质色、顶点色。 |
| .gltf | glTF 2.0 的内嵌 base64 buffer；没有外部 .bin 文件访问。 |

真实几何、深度缓冲、双面光照、透明背景、自动居中等比适应尺寸。静态网格，不解释模型动画/蒙皮后的姿态、材质贴图、透明/金属/粗糙度等高级 PBR，普通 glTF 若依赖外部缓冲应先导出为 GLB。只读检查器计算三角形、解析顶点、真实源单位宽高深等。OBJ 复杂凹多边形应先用建模工具三角化。FBX/STEP/3DS/点云等未宣布支持。

限制：输入 48 MiB（检查器一次最多四个、合计 96 MiB）、250,000 三角形、750,000 解析顶点、GLTF 场景节点深度 64 与数量 8192。拒绝非有限坐标、循环场景、缺失和越限 buffer；源文件不变；不加载源模型潜在外部路径。PNG 最大 1024×1024（有独立像素访问预算），超限模型不悄悄截断成错误缩略图。该限制是此 SDK 与 worker 的保守边界，并不代表格式本身上限。

## 本地验收

```powershell
.\build.bat build model-preview --offline --catalog
python scripts/check_packages.py model-preview
```

`acceptance.py` 用原创非对称房子、两种 STL、实际含父子变换的 GLB 和内嵌 glTF 验证渲染像素、透明度、网格、材质、真实检查器尺寸、拒绝坏包等。测试不接触真实用户模型。软件 Z 深度渲染模块与文件解析、几何、报告分文件维护。
