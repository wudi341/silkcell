# silkcell

用 Rust 写的单图终端渲染器。支持 PNG、JPEG、GIF、WebP 和 BMP。能用 Kitty 图形协议时直接发像素，普通终端显示彩色 Unicode 字符。读取本地文件或标准输入，不需要常驻进程。

[English](README.en.md) · [实测数据](bench/README.md) · [终端兼容性](docs/platforms.md) · [原理与许可研究](docs/research.md)

![同一张 Chelsea 照片在 Kitty 窗口中的两种显示方式，左侧为四分块，右侧为图形协议](docs/images/native.png)

## 快速开始

需要 Rust 1.88 或更高版本。进入源码目录运行以下命令。

```sh
cargo install --locked --path .
silkcell bench/images/chelsea.png
silkcell -m quad -w 96 bench/images/coffee.png
silkcell -m half -c 256 --dither bench/images/rocket.jpg
silkcell bench/images/waves.gif
```

也可用 `cargo run --release --locked -- -m braille bench/images/coffee.png` 直接运行。

## 选一种输出

| 使用场景 | 命令 |
|---|---|
| 自动选择协议和颜色 | `silkcell image.png` |
| 用最常见的上下半块，限制在 80 列、24 行内 | `silkcell -m half -w 80 -H 24 image.jpg` |
| 用四分块表现斜线和细节 | `silkcell -m quad -c truecolor image.png` |
| 彩色点阵或无转义序列的文字 | `silkcell -m braille image.png` 或 `silkcell -m braille -c none --still image.png` |
| 在深蓝色背景上合成透明图 | `silkcell --background 101720 image.webp` |
| 强制 Kitty 直接传输 | `silkcell -m kitty image.png` |
| 从标准输入取图 | `silkcell - < image.png` |
| 只取 GIF 首帧 | `silkcell --still animation.gif` |
| 读取以短横线开头的文件名 | `silkcell -- -logo.png` |

![Coffee 实际终端截图，上排为真彩半块和 Braille，下排为 256 色普通输出和误差扩散](docs/images/symbols.png)

两张截图使用 [CC0 照片](bench/images/README.md)。[截图脚本](bench/demo.py) 把实际字符行与图形协议数据放在同一个 Kitty 窗口里，便于对照。

## 尺寸、颜色与动画

- `-w` 和 `-H` 是上限。按终端实际宽度和行数等比适配，通常给提示符留一行。有像素尺寸时估算字符宽高比，否则用 1/2。画面变形时可传 `--cell-ratio 9/19` 或 `--cell-ratio 0.5`。无终端尺寸时默认宽度为 80 列。
- `-m auto` 在有 Kitty 或 Ghostty 环境提示的交互终端使用图形协议。在 tmux、screen、重定向或能力不明时回退到半块。检测不读取键盘、不发送探测请求。环境变量可能过时，可显式指定模式。
- `-c auto|truecolor|256|none` 选择字符颜色。显式指定颜色深度就进入字符模式。`NO_COLOR` 非空或 `TERM=dumb` 时自动选择单色。`--dither` 启用 256 色误差扩散，可缓解色带，也会增加颗粒感和输出量。默认关闭。
- 缩小用面积平均，放大用双线性插值，在预乘透明度的线性光空间中计算。字符模式保留完全透明区域的默认背景，部分透明像素默认融合到黑色。浅色终端建议设置 `--background ffffff`。Kitty 默认保留透明通道。输入颜色按 sRGB 解释，不转换任意 ICC 配置。
- GIF 在交互终端播放一遍，尊重局部帧和恢复规则。小于 20 ms 的延迟按 20 ms 处理。按 Ctrl+C 取消。正常结束保留最后一帧。重定向或 `TERM=dumb` 默认只输出首帧。`--animate` 可显式输出含光标控制的动画流。WebP 和 PNG 只取静态画面。
- 标准输入缓存压缩数据，常规文件按路径读取。输入上限 128 MiB，单边最多 32,768 像素，总计最多 33,554,432 像素。每个输出方向最多 4,096 格，整图上限 524,288 格。Kitty 传输最多 4,194,304 个像素。具体内存消耗还取决于解码器和输出尺寸。

## 性能与质量

在 Debian 13 x86-64 虚拟机上，三张公开照片统一到 96×32 格，真彩半块模式各运行 31 次。下表取各图中位耗时和各图典型峰值内存的算术平均。时间包括进程启动、解码、缩放和编码，输出写入空设备，不包括终端绘制。

| 程序 | 耗时 ms | 峰值 RSS KiB | 理想半块 PSNR dB | SSIM-Y |
|---|---:|---:|---:|---:|
| silkcell 0.1.0 | 7.21 | 2,500 | 27.24 | 0.784 |
| Chafa 1.18.3 | 24.42 | 5,325 | 27.40 | 0.784 |
| Viu 1.8.0 | 9.80 | 4,131 | 25.75 | 0.763 |

在相同测试下，silkcell 四分块的 SSIM-Y 为 0.826，耗时为 7.79 ms。质量指标来自独立解码的理想字形，字体和终端会影响肉眼效果。详见[方法与原始 CSV](bench/README.md)、[优化前后对照](bench/tuning.md)和[黑盒审查](docs/review.md)。

## 构建与验证

```sh
cargo build --release --locked
cargo test --locked
cargo fmt --all --check
cargo clippy --locked --all-targets -- -D warnings
```

Linux 上的真实终端测试覆盖 Kitty、XTerm 和 tmux。Windows 和 macOS 在开发机上只做了交叉目标检查。完整的 [CI 配置](.github/workflows/ci.yml) 还定义了三个平台的原生测试。更多信息见[平台说明](docs/platforms.md)和[开发交接记录](HANDOFF.md)。

## 许可

原创代码采用 [MIT](LICENSE)。这是独立项目，与 Chafa、Viu 无隶属关系。两者仅用作独立对照程序。未复制其实现或字形表，也不链接或捆绑它们。[研究记录](docs/research.md)总结了 Chafa 的渲染模型及 LGPLv3+ 许可。

再分发时请保留[第三方声明](THIRD-PARTY-NOTICES.txt)，并查阅[分发说明](docs/distribution.md)和[照片授权](bench/images/README.md)。
