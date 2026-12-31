# 3D 双档缩略图性能与复测

本记录为 Windows x64 / NVIDIA GeForce RTX 4070 Ti（D3D11 32.0.16.2124）与 Microsoft Basic Render Driver WARP（D3D11 10.0.26100.10068）的本机合成模型验收，不代表所有显卡。

## 路由规则

每次读取缩略图任务后，从 Assimp 已解析的场景获得三角形数、实际解码纹理字节、材质数；仅 thumbnail、所有输出尺寸 ≤256px、三角形 ≤100,000、总内嵌 RGBA 纹理 ≤4 MiB、全部材质 ≤16 时，优先使用静态 ANGLE D3D11 的 Microsoft WARP 后端。任一条件超出，或完整材质预览 operation=preview，继续硬件 GPU 优先。初步符合快档、且超过128个三角形时，再沿同一相机方向累计各个三角形投影面积；总面积超过64个模型屏幕包围矩形的面积，则改为 GPU。这是一次有界线性扫描，不改变模型或渲染。

失败回退双向尝试一次，不伪装失败为无图 PNG。不可捕获的原生驱动崩溃或超过请求超时仍由宿主处理。三维光照、纹理、裁切、抗锯齿、透明背景、V3/V4 网格以及 Three.js 互动预览不变。WARP 依然执行相同 three-d PBR 渲染流程，而非旧手写软件绘图器。外部输入不可选择 EGL 后端或 DLL 路径。

FileLane LOD0=64、LOD1=256、LOD2=1024、Original=2048。LOD0/1 普通场景符合快档；高分辨率和复杂场景保留 GPU，有利于控制最坏情况下的并发 CPU 开销。未改变宿主缓存逻辑：原始目录缓存命中不会新建 worker；扩展版本不同会有独立缓存命名空间，升级后第一次查看仍需生成新版本缓存。

## 五次冷进程（交错硬件、WARP）实测

真执行 1.1.0 已编译 EXE，每次读取一个源文件并创建一个新 PNG，经过正常 SDK；包含进程启动、Assimp、EGL、绘制、编码和文件写入。没有计入已缓存读图时间。数值为中位毫秒。

| 256×256 缩略图合成样本 | GPU | WARP |
|---|---:|---:|
| 小 OBJ | 484.1 | 184.9 |
| 6,016 三角形 | 537.7 | 192.4 |
| 23,760 三角形 | 534.6 | 228.8 |
| 99,320 三角形 | 733.3 | 435.7 |
| 248,004 三角形（保守走 GPU） | 1286.3 | 1049.4 |
| 32×32 纹理 4 材质工具箱 GLB | 628.7 | 317.0 |
| 512×512 纹理 GLB | 642.1 | 337.2 |
| 1024×1024 纹理 GLB | 664.9 | 358.9 |
| 2048×2048 纹理 GLB（保守走 GPU） | 781.9 | 463.2 |

四个并发 worker 三轮（当前 FileLane 池最大=4）：整个批次中位毫秒 / Windows GetProcessTimes 累计 kernel+user CPU 毫秒。

| 样本 | GPU 批次 / CPU | WARP 批次 / CPU |
|---|---:|---:|
| 小 OBJ | 640 / 2188 | 218 / 750 |
| 99,320 三角形 | 995 / 3422 | 571 / 2281 |
| 1024×1024 纹理 GLB | 917 / 2969 | 461 / 2062 |

下一版实际自动路由（独立静态候选 EXE）三轮、18 种场景/操作组合全部选择了预期后端。其中与 1.1.0 相同的 15 种基准组合，同后端结果逐像素一致；另有复测脚本 15 种场景的自动与强制对应后端逐像素一致。图像尺寸、透明边界一致。跨 GPU/WARP 每通道平均绝对差最大 0.048/255。单元测试验证所有阈值，以及双向尝试一次、两次失败后的真实错误。未模拟操作系统原生显卡崩溃。

高过绘制反例：400张重叠三角片（不透明输入），旧 1.1.0 GPU 554ms / WARP 673ms；1500张重叠片 GPU 588ms / WARP 2046ms，alpha=0.5 输入 GPU 599ms / WARP 1820ms。下一版实际自动选择 GPU，1500张两种输入中位559.5ms、571.3ms；同一正常99,320面球仍 WARP、中位415.2ms。这个反例说明成本不能仅看三角形数。

复杂模型的基准也有 WARP 更快的样本，但样本使用简单球面和小箱体，不能据此将所有复杂、严重覆盖或巨大纹理的模型强制压到 CPU，故保留上述保守界限。交互式 Three.js 视口复用机制不动。加入常驻宿主或流式 Worker 协议会改变现有隔离与超时语义，目前不引入。

详细每次结果见 [model-preview-tier-benchmark.json](model-preview-tier-benchmark.json)。

## 未来如何复测

```powershell
# 从项目根目录执行，需已有当前 manifest 版本的 SHA256 校验过的 ZIP
python docs/benchmark-model-preview-tiers.py
# 比较双后端和自动路由、4 jobs 并发
python docs/benchmark-model-preview-tiers.py --parallel 4 --output D:\filelane-3d-tier-result.json
# 对指定开发 EXE，不需先发布 ZIP
python docs/benchmark-model-preview-tiers.py --worker extensions/model-preview/target/x86_64-pc-windows-msvc/release/filelane-model-preview-worker.exe
```

脚本仅使用 Python 标准库与项目已有校验帮助函数，自动构造模型和纹理，在临时目录内输出；新进程交错测量 auto/hardware/warp，验证路由、像素同一性和跨后端差异。机器必须能够独立启动硬件 GPU 与 Microsoft WARP；否则基准会明确失败而不是宣称两种后端均成功。单次真实输出可设置 `FILELANE_MODEL_PREVIEW_DIAGNOSTICS=1` 在 stderr 查看驱动；`FILELANE_MODEL_PREVIEW_FORCE_WARP=1` 或 `FILELANE_MODEL_PREVIEW_FORCE_HARDWARE=1` 为测试专用强制方式，不建议日常设置。实际 UI 缓存与 WebView 交互需要另用宿主测试。