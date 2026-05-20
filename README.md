# Powder Game - Rust Physics Sandbox - 0.1.0 version

基于 Rust 和 Pixels 构建的高性能像素粉末沙盒物理引擎。

![1779264594877](image/README/1779264594877.png)

## ✨ 核心特性 / Features

* **数据导向设计 (SoA)**: 分离物理属性，极致的 CPU 缓存命中率。
* **区块休眠系统 (Chunk Sleeping)**: 32x32 智能区块划分，结合 `rayon` 多线程预处理，满屏元素依然保持 60+ FPS。
* **流体动力学**: 基于压力迭代的真实水流计算与波浪模拟。
* **物理风场交互**: 动态风速模拟，支持吹飞粉末（DDA射线防穿模）、吹偏水流、风助火势与强风折断植物。
* **轻量级自定义 UI**: 无第三方臃肿依赖，纯手写 IMGUI 与点阵字体。

## 🎮 操控指南 / Controls

* **鼠标左键**: 绘制选定物质或使用工具
* **UI 面板**:
  * `SET`: 切换工具（画笔/橡皮）、调节笔刷大小、调节游戏流速、切换目标帧率。
  * `PAL`: 展开物质调色盘（沙子、水、火、风、种子等）。

## 🛠️ 本地编译 / Build from Source

确保你安装了 [Rust](https://www.rust-lang.org/tools/install)。

```bash
cd powdergame
cargo run --release
```
