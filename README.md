# rythm

> 基于 Rust 的高性能终端音乐播放器 · 异步架构 · 实时频谱可视化
> 
> **注**: 本项目目前仅在 Windows 10 系统上进行过完整测试，其他平台（如 Linux/macOS）可能需要自行验证兼容性。

`rythm` 是一个使用 Rust 编写的 TUI（终端用户界面）音乐播放器。它采用 `ratatui` 构建界面，`symphonia` + `rodio` 驱动音频播放，并通过 `rustfft` 实现实时 FFT 频谱可视化动画。整体架构基于 `tokio` 异步运行时，确保 UI 渲染、键盘输入与音频处理互不阻塞。

---

## 功能特性

- **多格式支持** — MP3、FLAC、WAV（通过 symphonia 纯 Rust 解码）
- **TUI 终端界面** — 基于 ratatui + crossterm，风格致敬 Catppuccin Mocha 配色
- **实时频谱可视化** — 1024 点 FFT → 40 频段柱状图，色彩从绿→黄→橙→红渐变
- **异步事件循环** — `tokio::select!` 驱动 60 FPS 渲染，键盘输入通过 `spawn_blocking` + `mpsc` 解耦
- **播放控制** — 播放 / 暂停 / 停止 / 音量调节 / 进度条（Gauge）
- **播放模式** — 4种模式：Normal（正常）、RepeatOne（单曲循环）、RepeatAll（列表循环）、Shuffle（随机播放）
- **快速跳转** — 上一首 / 下一首快速切换
- **可滚动播放列表** — 自动居中选中项，当前播放曲目标记 ▶
- **响应式布局** — 终端窗口缩放时自动适配，过小时显示占位提示
- **零阻塞加载** — 大文件元数据解析在 `spawn_blocking` 中后台执行，不冻结界面
- **进度回传** — 后台任务每 250ms 回传播放进度，实时更新进度条
- **安全生命周期** — `Drop` 实现确保 `OutputStream` 在 `Sink` 之后释放，避免音频流意外中断

---

## 架构概览

```
┌─────────────────────────────────────────────────────────────────┐
│                          main.rs                                │
│  ┌──────────────────────┐    ┌──────────────────────────────┐  │
│  │  Keyboard Task       │    │  Event Loop (tokio::select!) │  │
│  │  (spawn_blocking)    │───▶│  • Command Channel (mpsc)    │  │
│  │  • crossterm::poll   │    │  • Render Tick (16ms)        │  │
│  │  • PlayerCommand     │    │  • 60 FPS Refresh            │  │
│  └──────────────────────┘    └───────────────┬──────────────┘  │
│                                              │                 │
│  ┌───────────────────────────────────────────┼──────────────┐  │
│  │                  app.rs                   │              │  │
│  │  ┌────────────────────────────────────────▼────────────┐ │  │
│  │  │              AppState (Arc<RwLock>)                 │ │  │
│  │  │  • Player State    • Play Mode    • Volume          │ │  │
│  │  │  • Current Track   • Playlist    • Selected Index  │ │  │
│  │  │  • Spectrum Bins                                  │ │  │
│  │  └───────────────────────────────────────────────────┘ │  │
│  └───────────────────────────────────────────────────────┘  │
│                                             │                 │
│  ┌──────────────────────────────────────────┼────────────────┐ │
│  │              audio_engine.rs             │                │ │
│  │  ┌───────────────────────────────────────▼──────────────┐ │ │
│  │  │                    MusicPlayer                       │ │ │
│  │  │  • _stream: OutputStream (cpal audio device)         │ │ │
│  │  │  • sink: Arc<Sink>         (rodio playback)          │ │ │
│  │  │  • sample_buf           (FFT ring buffer)            │ │ │
│  │  │  • spectrum: SpectrumBins  (frequency data)          │ │ │
│  │  │                                                      │ │ │
│  │  │  ┌──────────────────┐  ┌──────────────────────┐     │ │ │
│  │  │  │  SymphoniaSource │──▶│      SampleTap       │     │ │ │
│  │  │  │  (Audio Decoder) │  │  • Sample Intercept  │     │ │ │
│  │  │  └──────────────────┘  │  • → FFT Task        │     │ │ │
│  │  │                        └──────────────────────┘     │ │ │
│  │  └─────────────────────────────────────────────────────┘ │ │
│  └──────────────────────────────────────────────────────────┘ │
└─────────────────────────────────────────────────────────────────┘
```

### 线程模型

| 线程 / 任务 | 职责 |
|---|---|
| **主线程** | 持有 `OutputStream`（`!Send`），运行 `tokio::block_on` |
| **键盘任务** (`spawn_blocking`) | 轮询 crossterm 事件 → `PlayerCommand` → `mpsc` |
| **渲染循环** (`tokio::select!`) | 16ms 间隔绘制 TUI，同时消费命令 |
| **进度回传任务** (`tokio::spawn`) | 每 250ms 读取 `TimingState` + `Sink` 状态 → `mpsc` |
| **频谱分析任务** (`tokio::spawn`) | 每 28ms 从 `SampleTap` 缓冲区取 1024 样本 → FFT |

---

## 技术栈与依赖

| 类别 | crate | 用途 |
|---|---|---|
| **异步运行时** | `tokio` (full) | 事件循环、`spawn_blocking`、`mpsc` |
| **TUI 框架** | `ratatui` 0.29, `crossterm` 0.28 | 终端 UI 渲染与事件捕获 |
| **音频解码** | `symphonia` 0.5 (mp3, flac, wav) | 纯 Rust 格式解析与解码 |
| **音频输出** | `rodio` 0.20 | 基于 cpal 的跨平台音频播放 |
| **频谱分析** | `rustfft` 6 | 实时 FFT 变换 |
| **并发原语** | `parking_lot` 0.12 | 高性能 `RwLock` / `Mutex` |
| **CLI** | `clap` 4 (derive) | 命令行参数解析 |
| **错误处理** | `anyhow` 1, `thiserror` 2 | 应用级与库级错误 |
| **序列化** | `serde` 1, `serde_json` 1 | 播放列表存储 |
| **日志** | `tracing` 0.1 | 结构化异步日志 |

---

## 快速开始

### 前置要求

- Rust 工具链 **1.80+**（推荐使用 [rustup](https://rustup.rs) 安装）
- Windows 10（已测试）
- 终端需支持 **真彩色（True Color）**，推荐 Windows Terminal、iTerm2、kitty 等

**注意**: 本项目目前仅在 Windows 10 系统上进行过完整测试，其他平台可能需要自行验证。

### 编译与运行

```bash
# 克隆仓库
git clone <repo-url>
cd rythm

# 编译（Debug 模式，含调试符号）
cargo build

# 直接运行（扫描当前目录）
cargo run

# 指定文件或目录运行
cargo run -- ~/Music

# Release 优化编译
cargo build --release
./target/release/rythm ~/Music
```

### 安装

```bash
cargo install --path .
```

---

## 使用说明

### 命令行参数

```
rythm [PATH]

PATH    可选的音频文件或目录，默认为当前目录 "."
```

### 键盘快捷键

| 按键 | 功能 |
|---|---|
| `Space` / `p` | 播放 / 暂停 |
| `s` | 停止播放 |
| `Enter` | 播放选中的歌曲 |
| `↑` `↓` / `j` `k` | 导航播放列表 |
| `+` / `=` | 增加音量（+5%） |
| `-` | 减少音量（-5%） |
| `h` | 显示 / 隐藏帮助面板 |
| `q` | 退出程序 |

### 界面布局

```
┌─────────────────────────────────────────────────────────────┐
│  [1]  ♪ Song Name.flac ♪                                    │  ← 当前播放 (2行)
│                                                              │     边框颜色：
├─────────────────────────────────────────────────────────────┤     ▶ 绿色=播放
│  [2]  █████████████████░░░░░░  01:23 / 03:45               │  ← 进度条 (3行)
│                                                              │     ⏸ 黄色=暂停
├─────────────────────────────────────────────────────────────┤     ⏹ 灰色=停止
│  [3]  ▂▃▅▆█▇▆▅▃▂▁                                           │  ← 频谱可视化 (5行)
│       ▃▅▆███▇▆▅▄▂                                            │     颜色渐变：
│       ▄▆█████▇▆▅▃                                            │     绿→黄→橙→红
│       ▅▇██████▇▆▄                                            │
│       ████████▇▆▄▂                                           │
├─────────────────────────────────────────────────────────────┤
│  [4]   ♫ 01. Song A.mp3                                    │  ← 播放列表 (剩余空间)
│       > 02. Song B.flac                                    │     ♫ = 当前播放
│         03. Song C.wav                                      │     > = 选中项
│         04. Song D.mp3                                      │
│         ...                                                  │
├─────────────────────────────────────────────────────────────┤
│  [5]  Vol 20% │ → Normal │ ♫ Playing │ h:Help q:Quit       │  ← 状态栏 (1行)
└─────────────────────────────────────────────────────────────┘

[1] 标题区域：显示当前播放曲目
[2] 进度条：可视化播放进度和时间
[3] 频谱：实时 FFT 音频可视化
[4] 播放列表：可滚动的歌曲列表
[5] 状态栏：音量、播放模式、状态提示
```

### 播放模式

| 模式 | 符号 | 说明 |
|---|---|---|
| Normal | `→` | 正常播放，结束后停止 |
| RepeatOne | `🔁` | 单曲循环播放 |
| RepeatAll | `🔄` | 列表循环播放 |
| Shuffle | `🔀` | 随机播放 |

---

## 项目结构

```
src/
├── main.rs              # 入口：tokio runtime + CLI + 事件循环
├── app.rs               # 应用状态 (AppState) + 命令调度 (handle_command)
├── audio_engine.rs      # 核心音频引擎
│   ├── MusicPlayer      #   rodio OutputStream + Sink 封装
│   ├── SampleTap        #   样本拦截器（喂给 FFT）
│   ├── SymphoniaSource  #   symphonia → rodio Source 适配器
│   ├── spectrum_loop    #   FFT 频谱分析任务
│   ├── progress_reporter#   播放进度回传任务
│   └── Drop impl        #   安全释放顺序（Sink → Stream）
├── player/
│   ├── mod.rs
│   └── decoder.rs       # AudioFile 元数据解析（格式、码率、时长）
├── ui/
│   ├── mod.rs
│   ├── render.rs        # 布局骨架（5 区域：标题 / 进度 / 频谱 / 列表 / 状态栏）
│   └── components.rs    # 各区域渲染 + Catppuccin 调色板
├── playlist/
│   ├── mod.rs
│   └── manager.rs       # 异步目录扫描（tokio::fs）
└── error.rs             # 统一错误类型（thiserror）
```

---

## 核心技术细节

### 1. 音频管道

```
文件 → symphonia(解码器) → f32 PCM 样本流
     → SampleTap(拦截)    → rodio::Sink → cpal → 扬声器
     → VecDeque(环形缓冲) → FFT 任务 → 频谱数据
```

`symphonia` 的 `Decoder` trait 和 `FormatReader` trait 均标注 `Send`，因此 `SymphoniaSource` 可以在 `spawn_blocking` 中创建（用于异步文件加载），然后传回主线程加入 `Sink`。主线程上的 `SampleTap` 极轻量（每次 `next()` 仅做一次 `push_back` + 可选 `pop_front`），不会影响音频性能。

### 2. Sink 生命周期

`rodio::OutputStream` 必须后于 `Sink` 释放，否则音频流会被意外切断。Rust 的 struct 字段按**声明顺序**析构，因此 struct 中的字段顺序隐含了析构顺序。本项目的 `MusicPlayer` 额外实现了 `Drop`，在字段析构前显式调用 `sink.stop()` / `sink.clear()` / `spectrum_task.abort()`，确保多道保险。

### 3. 事件循环（FPS 保证）

```
tokio::select! {
    biased;                                    // 命令优先于渲染

    Some(cmd) = cmd_rx.recv() => {             // 键盘事件
        app.handle_command(cmd).await;
    }

    _ = render_tick.tick() => {                // 16ms = 62.5 FPS
        app.drain_progress();                  // 同步进度 + 频谱
        terminal.draw(|f| ui::render(f, …))?; // 重绘
    }
}
```

`biased` 模式确保按键响应零延迟：只要命令队列非空，就持续处理命令；命令队列清空后才进行一次渲染。渲染间隔固定在 16ms，即使无事件也保持帧率稳定。`drain_progress()` 在每次渲染前执行，将最新的播放进度和频谱数据写入 `AppState`。

### 4. 非阻塞文件加载

用户按下 Enter 或 Space 触发播放时：

1. `handle_command` 立即释放 `AppState` 读锁（用块作用域限定）
2. 调用 `tokio::task::spawn_blocking` 将 `AudioFile::open()` 放到阻塞线程池
3. 主循环继续渲染，界面不受影响
4. `spawn_blocking` 返回后，调用 `play_with_duration()` 开始播放
5. 文件第二次被打开时因 OS 页缓存命中而极快（< 1ms）

### 5. FFT 频谱算法

- **窗函数**: Hann 窗，抑制频谱泄漏
- **变换**: 1024 点复数 FFT（`rustfft::FftPlanner`），~23ms 音频窗口 @ 44.1kHz
- **幅值**: `√(Re² + Im²)` 取前 512 个频点（实输入对称）
- **降采样**: 512 频点分块平均 → 40 显示柱
- **对数映射**: `ln(1 + magnitude)` 模拟人耳感知
- **归一化**: 除以最大幅值，截断至 `[0.0, 1.0]`
- **渲染**: 将 `[0,1]` 映射为 8 级 Unicode 方块字符 `▁▂▃▄▅▆▇█`，5 行堆叠

### 6. 色板

界面使用 **Catppuccin Mocha** 暗色调色板（`src/ui/components.rs:theme`），共 22 个命名颜色常量。频谱区域额外使用四段色阶：

| 频率区间 | 颜色 | 含义 |
|---|---|---|
| 0–25% | 绿色 `#a6e3a1` | 低频（贝斯/鼓） |
| 25–50% | 黄色 `#f9e2af` | 中低频（人声基频） |
| 50–75% | 桃色 `#fab387` | 中高频（泛音） |
| 75–100% | 红色 `#f38ba8` | 高频（镲片/空气感） |

---

## 构建与开发

```bash
# 编译（debug）
cargo build

# 带日志运行（显示 info 及以上级别）
RUST_LOG=info cargo run -- ~/Music

# 带详细日志
RUST_LOG=debug cargo run

# Lint 检查
cargo clippy

# Release 优化（LTO + 单 codegen unit）
cargo build --release
```

### 可选特性

```toml
# 启用文件系统监控（播放列表自动刷新）
cargo build --features watch
```

---

## 许可协议

MIT License
