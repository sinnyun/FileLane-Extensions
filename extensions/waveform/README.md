# WAV 波形与音频属性

使用 Symphonia 的 WAV PCM 解码器读取实际采样，以时间分桶计算所有声道的最大/最小包络，用 tiny-skia 绘制真实 PNG 波形，而非文件类型占位图。支持 thumbnail、preview（V1），以及同一独立 EXE 中的 inspector `audio-metadata` 和 tool `audio-levels`（V2）。报告包括采样率、声道数、帧数、时长、位深、峰值和 RMS dBFS；不是 LUFS 标准响度测量，也不改写音频。

- 只支持 RIFF/WAVE PCM（具体 PCM 编码取决于 Symphonia），单文件 ≤48 MiB；报告单次 ≤8 文件、合计 ≤96 MiB。
- 浮点音频可超出 0 dBFS，预览显示裁切提醒色；静音的 dBFS 值为 null。
- 样例 `sample.wav` 是本地合成的两秒非音乐测试信号，用于核对实际波形、帧数和振幅。
