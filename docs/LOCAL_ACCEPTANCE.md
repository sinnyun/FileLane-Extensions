# 独立扩展仓库的 Windows 本地验收

验收日期：2026-12-31。测试运行于 Windows x86_64，Rust 1.94.1，Python 3.12。不使用 FileLane 主程序源码或构建产物；以下全部是独立 EXE/ZIP、真实文件和真实像素。原始文件 SHA256 验证未变。

## 包与摘要

| 资产 | 大小（bytes） | SHA256 |
| --- | ---: | --- |
| `dist/svg-renderer/io.filelane.extensions.svg-1.0.0-windows-x86_64.zip` | 1385743 | `3f01e35c447a577e5ca0840f9141612d51afb7f1b79025c09a972bd66837398c` |
| `dist/pnm-renderer/io.filelane.extensions.pnm-1.0.0-windows-x86_64.zip` | 440383 | `91290c197ad9607cec3e16a87a8fb604c620dceca6242733f3d17f03ec35f8e7` |
| `dist/pnm-renderer/io.filelane.extensions.pnm-1.1.0-windows-x86_64.zip` | 440421 | `1118a79480d9ba38634b692b1d7ed72ba4a8737ecfa3c9d3c13a6da07428a28f` |

初次离线编译 SVG 与 PNM 分别用时 16.98s 和 19.22s；PNM 单独更新至 1.1.0 的增量编译 2.13s，未编译 SVG 或宿主。旧、新版本 ZIP 共存。源码最初两个提交 `ea48b9d` 和 `301c23e`。

## 验收命令与真实结果

```powershell
.\build.bat build-all --offline --catalog
python scripts/check_packages.py
# 初始版本 25/25（初次快照）。最新版本与旧包比较：
python scripts/check_packages.py --update
# 26/26
python scripts/test_release_planning.py
# 6/6
python scripts/extensions.py plan --base ea48b9d --head 301c23e
# {"include":[{"slug":"pnm-renderer","version":"1.1.0","publish":true}]}
```

协议/包测试：ZIP SHA256、CRC 与解包路径、PE x64、无覆盖保护、中文文件名、非法协议、非法操作、输出尺寸限制、缺失源文件、私有路径；SVG 验证 128×64/640×320 PNG、梯度/路径/字体/透明像素、拒绝破坏或引用资源的 SVG；PNM 验证 P1–P7（包含 PAM alpha）、等比尺寸、原始像素和拒绝恶意尺寸。真实更新比较测试用高频棋盘 PPM，旧版与新版预览尺寸相同而像素确实变化，确认升级不是只改 manifest。

发布计划测试采用一次性真实 Git 仓库，涵盖首次发布、单插件中文路径改动、单插件版本提升、共享 SDK 改动、文档-only、手动指定、无法获取历史基线时仅验证不猜测发布、版本回退或重复 ID 拒绝、更新 catalog 只改本插件、旧/本地版本不覆盖远程同版本、远程同版本不同 SHA 拒绝。

GitHub Actions YAML 已在本机解析通过；计划、建包、发布、索引四个阶段已定义。**未创建 GitHub 远程、未推送、未触发实际远程 Action**。GitHub 端鉴权、runner、Release 和最后索引回写必须在后续连接仓库时实际验证，不把本地脚本测试冒充远程上线。

主程序中的真实安装、更新、卸载和媒体调用由宿主集成验收另行记录；本文只证明可独立构建、分发与执行的真实插件。
