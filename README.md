# FileLane Extensions

本仓库独立于 FileLane 主程序。每个扩展是可单独开发、构建、打包和版本发布的原生 Windows x64 EXE；**不在主程序里写文件格式特判，也不依赖主程序重新编译**。

官方入口：[仓库](https://github.com/sinnyun/FileLane-Extensions) · [所有扩展版本](https://github.com/sinnyun/FileLane-Extensions/releases) · [客户端发布目录](https://raw.githubusercontent.com/sinnyun/FileLane-Extensions/main/catalog.json)。

## 当前六个可直接安装的扩展

| 扩展（稳定 ID） | 文件格式 | 能力 |
| --- | --- | --- |
| SVG 矢量渲染（io.filelane.extensions.svg） | .svg | 真实矢量缩略图、PNG 预览；透明背景 |
| Netpbm 位图预览（io.filelane.extensions.pnm） | .pbm/.pgm/.ppm/.pnm/.pam | 真实像素缩略图、PNG 预览 |
| 文本分析与 JSON 检查（io.filelane.extensions.text-lens） | .txt/.md/.json/.xml/.csv 等 | 工具统计、格式/JSON/排版质量检查器、定时文本统计 |
| 文件完整性与校验（io.filelane.extensions.file-integrity） | 任意普通文件 | SHA256 指纹、校验单比对、检查器、定时完整性 |
| WAV 波形与音频属性（io.filelane.extensions.waveform） | .wav | PCM 波形缩略与预览、音频峰值/RMS 工具、音频检查器 |
| 3D 模型查看与缩略图（io.filelane.extensions.model-preview） | OBJ/STL/GLB/glTF/FBX/3DS/DAE/PLY | Assimp 导入与 three-d 材质缩略图、交互 UV/纹理及检查器 |

SVG 为自包含 UTF-8 静态矢量，暂不支持 SVGZ、嵌入位图或外部资源；Netpbm 支持 P1–P7；WAV 支持 RIFF/WAVE PCM。文本支持 UTF-8、带 BOM UTF-16。新的非媒体模式使用 V2 只读标量报告，不改变用户文件；后台是宿主调度的单次快照。各目录有实际原创样例。

另新增 V3/V4 模型网格交互；此前五种能力的初始覆盖，详细见 [多模式真实验收](docs/MULTIMODE_ACCEPTANCE.md)。

## 本地使用 / 重新开发

要求 Windows x64、Visual Studio C++ Build Tools（MSVC）、Python 3.12（标准库）、Rust 由 rust-toolchain.toml 固定。首次在线缓存依赖，之后可以离线编译；实际终端进入本仓库目录：

```powershell
.\build.bat
.\build.bat build svg-renderer --offline --catalog
.\build.bat build pnm-renderer --offline --catalog
python scripts/check_packages.py
```

打包到 `dist/<扩展目录>/<id>-<version>-windows-x86_64.zip`（同一扩展多个独立版本可以共存），同目录附带 ZIP 的 SHA256、发布索引条目和依赖许可证声明，本地 `--catalog` 只写入忽略提交的 `dist/catalog.json`。根目录 `catalog.json` 是客户端读取的正式索引；只记录已经成功发布的 GitHub Release 资产（含版本、平台、字节数与 SHA256），两者不会互相覆盖。

进入 FileLane 设置中的功能扩展管理，从 ZIP 安装，再用扩展对应的样例文件验证实际缩略图和预览。**不要解压后随意运行来历不明的 EXE，也不要安装不可信 ZIP**：worker 是在当前用户权限下运行的独立程序，不等于完全安全沙箱。安装、卸载及权限边界由主程序管理。包 SHA256 可以使用 `Get-FileHash -Algorithm SHA256` 与索引核对。

## 目录与扩展规范

```text
extensions/<slug>/
  manifest.json
  Cargo.toml
  Cargo.lock
  src/main.rs
  sample.*
  acceptance.py        # 本扩展自己的真实行为验收
  README.md
sdk/rust/               # 共享协议 SDK；无主程序源码依赖
scripts/extensions.py   # 独立构建、catalog 与变更矩阵
scripts/check_packages.py # 自动发现每扩展的验收，真 ZIP、原生 worker、真 PNG
scripts/test_release_planning.py # 一次性真实 Git 仓库测试发布矩阵和索引
catalog.json
.github/workflows/extensions.yml
dist/                    # 本地生成的 ZIP 和摘要（不提交二进制）
```

新增扩展：复制一个示例目录作为起点，分配新的稳定反域名 ID，独立 version，包执行文件命名不同也可以；将真实处理函数接入 SDK。完整协议见 [SDK 文档](sdk/README.md)。只提交源文件、锁定文件、manifest；ZIP 作为独立发布产物。

## 只构建变化的扩展 / 独立版本发布

GitHub Actions 检查提交的实际目录差异。仅变更 `extensions/xxx/` 时只构建这一个扩展；共享 SDK/构建脚本或工具链变化才重新验证全部相关扩展。不同扩展的版本号和 tag 相互独立，示例：`svg-renderer-v1.0.0`、`pnm-renderer-v1.1.0`。

- 合并到 main 后，变更扩展会单独编译、验证、打包。只有独立版本提升（或初次发布）才尝试新建对应 Release。
- 同版本源改动可以验证但不会覆盖历史发布；希望用户获取改动时，增加扩展自己的 `manifest.json` 和 `Cargo.toml` 版本号，更新 Cargo.lock 后再提交。
- GitHub Actions 的手动运行允许指定某一扩展目录验证、重试发布；不会覆盖不同内容的已发布同名版本。若官方 Release 已存在，只有相同 SHA256 才视为重试成功。
- 发布成功再合并对应条目到 catalog；另一个扩展的版本/URL/摘要不受影响。删除扩展时有意保留历史发布；如不再推荐安装，应同时移走该扩展发布目录并从 catalog 移除条目，以免后续待发布版本重新入库。
- PR 只构建和检查。不执行发布或更新主分支。

FileLane 内置官方仓库 `sinnyun/FileLane-Extensions`。进入 **设置 → 功能扩展**，刷新仓库即可发现新扩展或新版本，选择安装／更新后再按需启用；没有网络也可以从本地 ZIP 安装。发布时先上传各自独立的版本包，再写入主分支索引；只提交源代码但不提升版本，不会给现有用户推送更新。手动运行 Actions 时可勾选 `verify_only` 只构建和验收，不创建或替换 Release。


[首次正式上线与在线升级验收](docs/DISTRIBUTION.md)

[Windows 本地验收及版本更新证据](docs/LOCAL_ACCEPTANCE.md)：真实 ZIP/PNG、独立构建耗时、回归测试及 SHA256。
[3D 模型扩展发布与性能验收](docs/model-preview-acceptance.md)
