# 官方在线扩展仓库

**用户入口：FileLane → 设置 → 功能扩展。** 在支持仓库的 FileLane 版本中刷新目录，可查看未安装、可更新及已是最新的扩展。点击安装或更新后按需启用。无需手填网址或先下载 ZIP。旧版 FileLane 仍可在 [Releases](https://github.com/sinnyun/FileLane-Extensions/releases) 下载 ZIP 后本地安装。

## 如何让用户看到新扩展或新版

1. 新插件在 `extensions/<slug>` 中提供独立源码、manifest、Cargo.toml、Cargo.lock、测试及样例。既有扩展升级时同时提升 manifest、Cargo.toml 中的版本，更新 Cargo.lock，保持 ID 不变。
2. 提交到本仓库的 main。CI 检查哪些扩展需要构建；共享代码改动会重新验收相关扩展。没有提升版本的代码改动，不会覆盖已发布的同版本字节。
3. 构建和真实 worker 验收通过后，为该扩展创建版本独立的 Release，上传 ZIP 和 SHA256，再把成功发布的最新版本合并到根目录 `catalog.json`。之后 FileLane 刷新即可发现。失败的构建不会先行进入目录。
4. 本地 `build.bat ... --catalog` 只写 `dist/catalog.json`，不会改发布源。安装在线版本应以 GitHub Release 附件及其对应摘要为准；手工重新编译的同版本 EXE 可能因编译环境而与官方字节不同，不能替换已发布的附件。
5. 补发时进入 Actions → Build and release changed FileLane extensions → Run workflow → 填扩展目录名。只想验证构建，勾选 `verify_only`。查看失败日志，先修复实际原因，不要重写同版本 Release。

## 在线验证记录（2026-12-31）

- 最初 5 个最新版本和 2 个历史版本使用已有本地验收包发布。7 个 Release 逐一回下载验证 SHA256。可不登录 GitHub 从正式目录拉取全部 5 种最新包。
- 首次五扩展 [Windows CI](https://github.com/sinnyun/FileLane-Extensions/actions/runs/52972774170) 中 4 个成功，SVG 1.0.0 在字体较多的 runner 上因启动时全量扫描系统字体超时，未放宽 15 秒超时。SVG 1.0.1 改为通过 DirectWrite 按需查询字体，并实际检查 Arial 普通和 Times New Roman 加粗字形均有像素输出。
- SVG 补丁 [真实 push 工作流](https://github.com/sinnyun/FileLane-Extensions/actions/runs/52973342453) 独立通过 plan、build、publish、update-catalog。应用源码不变，在线目录由 `1.0.0` 更新到 `1.0.1`，其他 4 个插件条目保持不变。匿名回下载：1,420,995 bytes，SHA256 `dc0cf80389a029fefcd56711ef9e6a1f787a511794b299ec961033251c46c3b6`。旧版包未覆盖。
- 本机同一 SVG 每次新开独立 worker，3 次中位数：有文字的样例 778→61ms，纯图形 631→34ms；这些是合成样例，不代表所有文件与主机。
