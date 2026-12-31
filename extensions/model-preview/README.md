# 3D 模型查看与缩略图 · 1.1.1

独立 Windows x64 worker。此次从小型分格式 parser + 手写 CPU 光照迁移到成熟库：**Assimp 6.0.6** 负责统一模型导入、细分三角面与法线；**three-d 0.19.0** 负责 offscreen 光照、材质、深度缓冲及纹理渲染。使用 Rust 绑定 [asset-importer 0.9.0](https://github.com/Latias94/asset-importer)（vendored [Assimp 6.0.6](https://github.com/assimp/assimp/releases/tag/v6.0.6)），与 russimp 属同类 Assimp 绑定；选择前者是由于当前维护版本提供明确的自定义内存文件系统与静态 C++ 绑定，Windows 端无须用户单独安装 assimp DLL。不是继续用自写格式解析或依赖 Blender。

## 支持格式及实际能力

| 扩展格式 | 导入能力 |
| --- | --- |
| OBJ | 三角化、法线、顶点色；不读取外部 MTL 文件及贴图 |
| STL | Binary / ASCII，三角形与面法线，Y-up 显示 |
| GLB / glTF | 静态场景层级/变换，内嵌 buffer、基础颜色因子、金属度/粗糙度标量、顶点颜色、UV 与内嵌 PNG/JPEG 贴图 |
| FBX | Binary / ASCII 真实网格导入、静态变换及可用材质 |
| 3DS | Binary 三角网格及静态材质 |
| DAE | Collada XML 网格、场景变换及静态材质 |
| PLY | ASCII / binary 网格及可用顶点色 |

不同格式具体材质和元数据能力取决于实际模型，验收覆盖所有已声明格式的真实三角网格。当前并非完整建模或视频动画软件。未承诺动画/骨骼动态姿态、正常/粗糙度等额外 PBR 贴图、外部 sidecar、KTX2/其他纹理压缩或所有模型版本。动态视图 V4 使用不透明基础材质、纹理 RGB 与基础金属粗糙度表达；完整半透明排序/特殊材质尚未提供。预览使用真正静态像素渲染。

## 使用和架构

FileLane 需要支持 V4 丰富模型协议版本。V3 `FLMESH01` 的简化顶点色回退仍在 worker 接口中保留，但旧版主程序不识别 V4 manifest；旧 1.0.0 发布包保持不变。主程序交互数据由 V4 FLMESH02 自动适配，模型生成和材料解析不会按每种新格式修改 UI。缩略图和 PNG 材质预览继续使用既有 V1 接口；V2 检查器给出真实三角形、顶点数、单位边界、材质与内嵌/缺失贴图数量。

- [three-d](https://github.com/asny/three-d) + [mozangle](https://github.com/servo/mozangle) 静态 ANGLE D3D11，普通低尺寸缩略图优先 WARP，复杂或高分辨率预览优先硬件 GPU，任一失败时尝试另一后端一次，不打开桌面窗口，不搜索浏览器安装目录；
- Assimp 仅读取宿主当前文件的虚拟内存文件系统（仅一条精确虚拟文件路径）。源文件中 MTL、外部 buffer 与纹理 URI 不得访问其他磁盘或网络。
- 内嵌图像用 Rust image 0.25.10 安全限尺寸解码 PNG/JPEG，着色和光照交由 three-d。
- 48 MiB 单输入、250,000 三角面、750,000 解析顶点、128 材质、32 纹理，纹理最大 2048×2048 且合计 RGBA 32 MiB，V4 FLMESH02 总长 ≤64 MiB。GLTF 结构、循环/多父节点与 buffer 数预检；宿主工作进程另限制超时和进程内存，源文件不变。

## Windows 开发、构建与授权

Rust 1.94.1、MSVC C++17、CMake ≥3.22、Python 3.12、LLVM/libclang.dll（仅 mozangle 构建时生成绑定）。当前本地已有完整 MSVC 环境可指定 Ninja，官方 CI 为该扩展固定 [GitHub Windows Server 2022 runner](https://github.com/actions/runner-images/blob/main/images/windows/Windows2022-Readme.md)（Visual Studio 2022、LLVM20.1.8，Ninja），避免最新 VS 的 STL 头文件与较旧 clang 生成绑定不匹配。发布原生构建缓存按依赖锁文件隔离。Libclang **不是用户运行时依赖**。Assimp 和 ANGLE 静态构建，包内附 Rust crate 许可证、Assimp 与 ANGLE 上游 vendored 原生第三方许可证以及固定上游绑定许可文本。

```powershell
# 仅开发者首次编译需要 LLVM；已有 LLVM 时设置其 bin 路径。
$env:LIBCLANG_PATH="C:\Program Files\LLVM\bin"
.\build.bat build model-preview --catalog
python scripts/check_packages.py model-preview
python docs/benchmark-model-preview.py
```

如果 CMake 自动选择不可用的 Visual Studio / SDK 组合，先进入有效 MSVC developer shell，设置 `CMAKE_GENERATOR=Ninja` 后重建该扩展的独立 target，勿全量重编主程序。部署后的 worker 不需安装编译器、LLVM 或 Assimp。

[通用模型协议](../../sdk/MODEL.md)

1.1.1 的缩略图策略：至 256px、10 万三角形、4 MiB 解码纹理、16 材质且投影重叠预算合格时走 WARP；其余和平面异常高重叠模型保留 GPU。两档仍使用相同 three-d 材质渲染，不降低画质，保留 V4 ABI 和所有格式。[专项冷启动/并发验证](../../docs/model-preview-tier-benchmark.md)。
