# 多模式独立扩展真实验收（2026-12-31）

这次增加三套**真正独立的原生 Windows x64 扩展**，不是界面占位。五套包覆盖全部五种模式，每种至少两个不同包，宿主不用为某个文件类型或插件 ID 写单独逻辑。

| 独立包 | Thumbnail | Preview | Tool | Inspector | Background |
| --- | --- | --- | --- | --- | --- | --- |
| SVG 渲染 | 静态 SVG PNG | 高分辨率矢量 PNG | — | — | — |
| Netpbm | PBM/PGM/PPM/PNM/PAM 真像素 | 等比 PNG | — | — | — |
| 文本分析 | — | — | Unicode/BOM 文本统计 | 文本格式；JSON 结构；排版质量 | 文本统计快照 |
| 文件完整性 | — | — | SHA256；校验单比对 | 文件大小/内容指纹 | SHA256 完整性快照 |
| WAV 波形 | 实际 PCM 波形 | 高清波形 | 峰值/RMS | 采样率/声道/时长等 | — |

模式覆盖包数为 3／3／3／3／2。Tool 有 4 个、Inspector 最新版有 5 个独立能力 ID，且同一包可以暴露多种模式或同一模式的多个能力。

## 新包（v1.0.0）与 SHA256

| 文件 | 字节数 | SHA256 |
| --- | ---: | --- |
| `dist/text-lens/io.filelane.extensions.text-lens-1.0.0-windows-x86_64.zip` | 231951 | `19e61178be0d160a70256b504273bc591623dafd4fb189161be6cd723b92123e` |
| `dist/file-integrity/io.filelane.extensions.file-integrity-1.0.0-windows-x86_64.zip` | 274319 | `5937582deac7e31695ae46f38f304a210f90a62cf5c29bf82e0b05e2e52d9354` |
| `dist/waveform/io.filelane.extensions.waveform-1.0.0-windows-x86_64.zip` | 680854 | `0208a380ab9002c769274aa92666f227d0d8470fe9f0654663f269c2baaf0ba9` |

各包 SHA256 文件与独立 catalog 条目位于相应 dist 子目录；仓库 catalog 同时保留 SVG/PNM。文本/完整性首次离线编译 7.59/7.70 秒；WAV 编译末次增量修正 1.30 秒。没有构建 FileLane 主程序。

## 验收方法

```powershell
.\build.bat build text-lens --offline --catalog
.\build.bat build file-integrity --offline --catalog
.\build.bat build waveform --offline --catalog
python scripts/check_packages.py --update
python scripts/test_release_planning.py
```

初始三个新增包实测 **94/94**，独立 Text Lens v1.1.0 更新后全五包及旧、新版本合计 **99/99** 原生 worker/包协议与真实文件验收、**7/7** 发布计划（含 V2 多能力同类 ID/wildcard 与 V1 旧清单）。旧 SVG/PNM 源码基于新 SDK 已重新增量编译 1.96s/1.72s，三个原有发布 ZIP 均未重打包且 SHA256 逐字节保持原值；V1 原生接口与 V2 报告并存。

关键验证：
- 文本：混合 CR/LF、中文统计、Unicode 词、UTF-16 BOM、合法/无效 JSON、16 个文件与单文件 8 MiB 超限；两次背景采样间真实修改测试文件，统计随数据变化。
- SHA256：二进制/空文件真实摘要与 Python hashlib 对照，多文件累加，通过及失败的真实校验单、摘要单中目录越界/未选中文件/重复名称拒绝，背景两次采样实际摘要变化。
- WAV：原创合成测试信号（非音乐）2s、8000 Hz、2 声道、16bit、16000 帧；PNG 真 waveform 128×46 和 640×230、响/静音段像素差异，峰值、RMS，静音值为 null，坏文件和截断文件拒绝。
- 通用 V2 协议：严格一行 JSON、标量字段、有无来源、0/17 文件、错误大小、操作或能力、相对路径/越界文件名、原件及目录不被修改。
- 旧 V1 原始图片及版本升级用例同时通过。

这些测试直接运行解包后的 EXE；全部输入临时创建/复制，不触及用户真实档案。对于真实 FileLane 的右键菜单、详情与后台调度/禁用/更新生命周期，由主仓库宿主测试单独验证；本仓库的原生测试不能替代该层。GitHub 远程未创建/未推送，远程 CI 尚未运行。

## V2 扩展独立升级证据

Text Lens 的 1.0.0 与 1.1.0 原包均保留，稳定 ID 未改变。
- 1.1.0 包：`dist/text-lens/io.filelane.extensions.text-lens-1.1.0-windows-x86_64.zip`，233650 字节，SHA256 `de89d935312a242018a59424d0c829ddcd08f4be1190a398c5943d2c55caacc3`。
- 仅独立构建 Text Lens 1.26s（规范化 manifest 后重打包编译检查 0.12s），其它扩展和宿主不编译。
- 旧版 worker 对新 `inspector:text-quality` 正确拒绝；新版本真实读取含 CRLF/LF、Tab、尾部空白的文件，报告空白行1、尾部空白行2、混合换行 true。原有工具结果旧/新版完全相同。
- 独立更新阶段 Git 变更矩阵只选 Text Lens v1.1.0 作为新发布项，catalog 其它四条不变。
- `--update` 测试要求本地 dist 下同时存在旧版 ZIP 和 SHA256（本机已保留）；新克隆若缺少旧包，可从旧提交 `ea48b9d`（PNM1.0.0）及 `b9e4796`（Text Lens1.0.0）通过独立临时 Git worktree 构建，再复制对应 ZIP 和 .sha256 到当前仓库的同名 dist 子目录，避免切换正在开发的工作区。
