# 3D 独立扩展验收

## 发布验证

- 版本 1.0.0；源代码提交 `8c23425`，[正式 Release](https://github.com/sinnyun/FileLane-Extensions/releases/tag/model-preview-v1.0.0)。
- [真实 Windows CI](https://github.com/sinnyun/FileLane-Extensions/actions/runs/52977308288)：六个扩展独立 build 与验收成功；只发布新增 3D 扩展；其他五个已发行版本未重新发布。
- 在线目录自动写回 `d4f6977`，共六项。实际匿名请求目录，再从该版本 URL 下载 ZIP，628,044 bytes，SHA-256 `c1f6188a9466a7e39090817c843968cd5b095462a38b0e14a2c0dd68a1d4057e` 校验通过。
- 本地重新编译的 1.0.0 ZIP 与 CI 官方版本的摘要不同。官方 Release 字节固定；请使用在线源安装，不要把本机同版本构建当官方包。

## 独立 worker 测试

运行于真实 Windows（100% 合成测试模型，未读取用户项目文件）。48 项：原生 EXE 对 OBJ / 二进制 STL / ASCII STL / GLB / 内嵌 glTF 生成真实 PNG 缩略图、预览、FLMESH 网格；检查模型三角形数、材质颜色、父子节点变换与尺寸、像素透明度、抗锯齿；拒绝空模型/非有限坐标/越限/循环/外部 buffer/非法协议/输出覆盖。发布计划 9/9。

```powershell
.\build.bat build model-preview --offline --catalog
python scripts/check_packages.py model-preview
python scripts/test_release_planning.py
python docs/benchmark-model-preview.py
```

## 小型与密集模型性能

本机三次冷启动 worker 中位数（包含 EXE 启动、解析、编码与临时文件写入；不含宿主缓存和 WebGL）：

合成球面，3,881,660 bytes OBJ，99,320 非退化三角形。

| 操作 | 中位 ms | 三次 ms | 输出 bytes |
| --- | ---: | --- | ---: |
| 256×256 PNG 缩略图 | 90.0 | 88.8 / 90.3 / 90.0 | 40,088 |
| 640×480 PNG 预览 | 97.4 | 93.9 / 97.4 / 98.4 | 100,611 |
| V3 网格 | 95.9 | 85.8 / 95.9 / 97.2 | 8,342,892 |

小型 OBJ/STL/GLB/glTF 模型 PNG 单次约 27–64ms。性能仅代表这些测试样本及该机器，不声称所有模型、显卡或系统相同。静态三角网格，不提供完整材质贴图或动画渲染；格式/资源上限见 [插件 README](../extensions/model-preview/README.md)。

## 1.1.0 成熟库迁移本地验收

- Assimp 6.0.6 / asset-importer 0.9.0 原生静态导入；three-d 0.19.0 / mozangle 0.7.1 原生 D3D11 硬件/软件渲染。真实静态 EXE 13,360,640 bytes，ZIP 5,613,876 bytes（本机编译）。`dumpbin /DEPENDENTS` 只有 Windows API / D3D / DXGI 和标准 Microsoft VC++ Runtime DLL，非 Assimp/ANGLE/LLVM 或浏览器 DLL。
- 83 项独立 Windows 验收：11 个编码实例（OBJ、STL Binary/ASCII、GLB/gltf、FBX Binary/ASCII、3DS、DAE、PLY Binary/ASCII）真实 PNG/V3/V4，另含 GLB bufferView 与内嵌 glTF PNG 四色透明纹理原始 RGBA/UV、基础色与金属度/粗糙度检查；安全边界包含有效绝对 MTL 存在/不存在的输出完全一致，以及外部 glTF buffer、异常 graph、源文件不变。发布计划 9/9。
- 原生 EXE 用合成的 4 材质含内嵌图片工具箱 GLB 实际渲染 RTX 4070 Ti & 强制 Microsoft WARP：640×640，第一次样例各 628/316ms，图片边界完全一致，像素通道差均值 0.046/255。这是针对合成样本的真实图像验证，不当作广泛性能基准。
- 旧协议 V3 保持，V4 丰富数据必须使用支持协议 4 的 FileLane 版本。1.0.0 原始旧版保留。

同一 99,320 三角面的本机性能复测（新 worker 每次重新启动，真实读/渲染/写入，共三次，以下中位 ms）：

| 操作 | 中位 ms | 三次 ms | 输出 bytes |
| --- | ---: | ---: | ---: |
| 256×256 three-d 缩略图 | 719.5 | 1197.8 / 707.4 / 719.5 | 22,669 |
| 640×480 three-d 材质预览 | 725.7 | 725.7 / 745.1 / 713.7 | 49,436 |
| V3 简化网格 | 345.9 | 345.9 / 343.0 / 355.7 | 8,342,892 |
| V4 材质网格 | 316.9 | 333.5 / 316.9 / 293.9 | 10,726,608 |

与 1.0.0 手写 CPU 相比冷启动变重，换来真实材质、纹理和多格式支持；避免宣称所有缩略图更快。宿主同源同版本命中缓存，鼠标交互复用网格而非反复启动 worker。独立性能命令仍为 `python docs/benchmark-model-preview.py`，会自动记录 V3/V4。


1.1.0 已经通过 [正式 Windows CI 四阶段](https://github.com/sinnyun/FileLane-Extensions/actions/runs/52985059014)，官方目录 commit `d17bedd`，匿名下载官方包 5,585,129 bytes，SHA256 `6a8571b9b3096a33ed39bc925ae2d50ce25aa11a710e6dda215f43cdf74d5abc`。保留 [v1.1.0](https://github.com/sinnyun/FileLane-Extensions/releases/tag/model-preview-v1.1.0) 以及旧 1.0.0，不覆盖同版本。

## 冷启动阶段诊断与 1.1.1 速度优化

隔离计时源码副本，四次中位 ms。RTX 小 OBJ：整个进程 469.5，Assimp 3.8，ANGLE Context 316.4，shader/draw/readback 63.1，编码 1.0。相同小模型强制 WARP 170.1、ANGLE 32.1。99,320 面 RTX 681.9、Assimp 175.9、ANGLE 311.8；WARP 417.2、Assimp 182.1、ANGLE 36.4。未修改 1.1.0 正式字节。结论瓶颈主要为每进程硬件上下文启动，非 PNG 压缩。1.1.1 根据低倍缩略图任务、几何/纹理/材质以及投影覆盖程度选用低冷启动成本后端；保留实际 PBR shader，缓存与 V4 协议不变。[详见双档策略实测及可复现方法](model-preview-tier-benchmark.md)。


## 1.1.1 正式独立发布

[正式自动 CI](https://github.com/sinnyun/FileLane-Extensions/actions/runs/52987259632) 全部成功。此次只构建 3D 模块，恢复 1.1.0 原生依赖缓存（258,575,743 bytes，VS2022/Ninja/LLVM 同工具链）；云日志只有 worker 自身 Rust 编译，Cargo release 15.32s，包内 83 项验证 PASS，build job 合计 1m51s。未重新编译主程序、其他扩展或 Assimp/ANGLE，1.1.0 首次完整云 build job 10m50s。1.1.1 [官方 Release](https://github.com/sinnyun/FileLane-Extensions/releases/tag/model-preview-v1.1.1) 随目录 commit `a8000c4` 上线；匿名回下载 5,580,498 bytes，SHA256 `f58da01ee579a7e151af4db081094c348b70bf3ddd49e486c58c448ac9fa43ba`。包完整 CRC 和 manifest V4 校验通过。保留 1.1.0 与 1.0.0 历史发行版。

Windows 原生工具链踩坑复盘：使用 GitHub 官方 Windows 2022 runner（VS2022/LLVM20.1.8）及 Ninja，短独立 Cargo target；`CLANG_PATH`、`LIBCLANG_PATH` 与 `BINDGEN_EXTRA_CLANG_ARGS` 必须来自同一份 LLVM 安装，避免 Microsoft VS 较新 STL 与不同版本 clang resource headers 混用。工作流先执行 `scripts/check_clang_pair.py` 的真实 Clang driver 和 libclang 语法预检，再编译 C++。这些只影响开发/构建，不是应用运行时要求。
