# Netpbm 位图预览

独立 Rust EXE，使用 image crate 的 Netpbm 解码器读取实际 P1—P7（PBM/PGM/PPM/PNM/PAM）数据并输出 PNG，不使用系统安装的软件。缩略图按原始纵横比、等比限制尺寸，不把微小源图强行放大。1.0.0 使用最近邻缩放。`sample.ppm` 为原创样例。


## 1.1.0

预览改为三角滤镜，减少高频图案缩小的锯齿；缩略图仍保持最近邻快速缩放，稳定 ID 和 SDK 协议不变。