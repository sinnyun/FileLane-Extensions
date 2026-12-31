# 文本分析与 JSON 检查

- 工具：`text-statistics` 统计选中文件的 Unicode 字符、词、汉字、行数（含混合换行）和最长行，最多 16 文件。
- 检查器：`text-metadata` 显示 UTF-8 或 UTF-16 LE/BE BOM、换行风格和真实大小；`json-structure` 对 .json 验证是否能解析并报告根类型、根成员、递归节点和部分键。
- 后台：`text-snapshot` 定时生成当次所选文件的真实统计，不改变源文件；宿主调度和保存状态。插件只处理宿主明确提供的文件副本。
- 不支持无 BOM UTF-16、GBK、不可解析的文本，每文件最多 8 MiB、单次最多 32 MiB。Unicode 词边界并不是自然语言分词准确率保证，汉字独立统计。

`sample.txt` 和 `sample.json` 为原创样例。

## 1.1.0

新增同类检查器 `text-quality`：真实空白行、行尾空格/Tab、Tab 数、混合换行与最长行统计。原工具/检查器/后台 ID 不变，同一 V2 宿主无需重新构建即可加载。
