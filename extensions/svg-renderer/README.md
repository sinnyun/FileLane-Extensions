# SVG 矢量渲染

独立 Rust EXE。采用 resvg/usvg 渲染静态、自包含、UTF-8 SVG（形状、路径、文字、渐变、变换、透明背景）。有意不支持 SVGZ、脚本、嵌入图片及外部资源；遇到图片资源引用会拒绝而非生成残缺预览。文字依赖本机字体。`sample.svg` 为原创样例。初始版本以 Git 提交和 manifest 记录。
