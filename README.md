<p align="center">
  <img src="clients/windows-app/src-tauri/icons/128x128.png" width="96" alt="Freefall">
</p>

<h1 align="center">Freefall for Windows</h1>

<p align="center"><b>说话，它来点。</b>开源的 Windows 语音 + 屏幕 AI 操作助手，任意模型可用。</p>

<p align="center">
  <img src="https://img.shields.io/badge/Windows-10%202004%2B%20%2F%2011-0078D6?logo=windows" alt="Windows 10 2004+ / 11">
  <img src="https://img.shields.io/badge/license-MIT-blue" alt="MIT">
  <img src="https://img.shields.io/badge/Tauri-2-24C8DB" alt="Tauri 2">
</p>

这是开源项目 [walidboulanouar/freefall](https://github.com/walidboulanouar/freefall)（MIT，macOS 菜单栏应用）的 **Windows 桌面版**。上游的 Windows 部分只有一个命令行预览（只能演练、没有界面、没有语音、不能真正操作）；这个仓库在它的 Rust 底层之上做了一个完整的托盘应用：

- **托盘应用 + 中文面板**：输入或按住说话下任务，实时看到它的思考、每一步命令和结果。
- **按住说话**：默认 `Ctrl+Alt+Space`，松开即发送；中文识别（`zh`）。
- **四种模式**：演练（只标出要点哪里，默认）/ 指引（讲解并指给你看）/ 后台（只在选定的一个应用里用 UI 自动化操作，不动你的鼠标键盘）/ 接管（真实控制鼠标键盘，需先在设置里同意）。
- **屏幕浮层**：一个小水滴飞到它要点的位置，并画出圈、箭头和高亮；浮层和面板都不会出现在发给模型的截图里。
- **风险确认**：发送、删除、付款等步骤先弹窗问你，倒计时结束视为拒绝。
- **随时停止**：连按两次 `Esc` 停止一切；你一动鼠标或键盘，接管模式立即暂停。
- **LocModel 本机模型（默认）**：配合 [LocModel](https://locmodel.com) 在自己电脑上跑模型，截图和对话都不出电脑、不花钱；设置里一键“检测 LocModel”自动填好地址和模型。
- **任意模型**：OpenRouter、OpenAI、Anthropic、Gemini、DeepSeek，或本机的 Ollama / LM Studio，以及任意 OpenAI 兼容接口（硅基流动、阿里百炼、vLLM 等）。
- **Key 只存在 Windows 凭据管理器**里，只在启动“大脑”时交给它，不写入任何文件。

## 工作原理

```
麦克风 / 输入框 ──► 大脑（Python，127.0.0.1，随应用启动）──► 模型服务商
      ▲                     │  一行一条命令：click / type / press / scroll ...
      │                     ▼
  面板 + 浮层  ◄──  Windows 客户端（Rust）：截屏、UI 自动化、鼠标键盘、安全闸
```

- **大脑**就是上游的 Python 规划器（`freefall serve`），只监听本机回环地址，并用一次性的“主人令牌”（HMAC 证明）只为这个应用服务，其他本地程序连不上。
- **Windows 客户端**是上游的 Rust 共享核心（协议、会话、安全与隐私规则）加 Windows 后端：Windows.Graphics.Capture 截屏、UI Automation 读取控件（从不读取密码框）、SendInput / 窗口消息输入、低级键鼠钩子（两次 Esc、接管暂停）。
- **托盘应用**（`clients/windows-app`，Tauri 2）负责界面、设置、语音、确认弹窗和浮层。

## 安装

在 [Releases](../../releases) 下载 `Freefall_x.y.z_x64-setup.exe` 安装（按用户安装，无需管理员）。安装包还没有代码签名，SmartScreen 提示时点“更多信息 → 仍要运行”。

需要 Windows 10 2004 或更高版本（Windows 11 推荐），WebView2 运行时（Windows 10/11 已自带）。

## 快速上手

1. 打开 Freefall，右上角 ⚙ 进入设置。
2. 选择**规划模型**（必须是能看图的模型）：
   - **本机免费（默认）：LocModel**。打开 [LocModel](https://locmodel.com)，在“运行”页启动一个带“看图”标签的模型（如 Qwen3.6、Gemma 4），回到 Freefall 设置里点“检测 LocModel”，不用填 Key。
   - 想省事：OpenRouter，一个 Key 用几百个模型，默认 `google/gemini-3.1-flash-lite`。
   - 用 DeepSeek：选 DeepSeek，填 `DEEPSEEK_API_KEY`（注意 `deepseek-v4-pro` 不能看图）。DeepSeek Key 也能做语音识别。
   - 也支持 Ollama（`ollama pull qwen3-vl:8b`）和 LM Studio。
   - 只想先看看能不能跑：服务商选“演示”，不需要 Key。
3. **语音**：设置 → 语音 → “本机离线语音模型”，下载 Whisper Small（250 MB）或 Whisper Turbo（1.1 GB，更准）。下载一次就能离线识别中文，声音不出电脑；没翻墙就勾上“用国内镜像下载”。语音转文字保持“自动”：用 LocModel 等本机模型时只用本机语音模型；用在线模型时优先用 OpenAI / DeepSeek / Gemini 的 Key，没有 Key 就用本机语音模型。
4. 点“保存并重启大脑”，右上角变成绿色“就绪”。
5. 回到主面板，选模式，输入任务或按住 `Ctrl+Alt+Space` 说话。

关闭面板只是隐藏到托盘；`Ctrl+Alt+F` 或单击托盘图标重新打开。

## 模式说明

| 模式 | 它会做什么 | 适合 |
|---|---|---|
| 演练（默认） | 规划每一步并在屏幕上标出位置，**不点击、不输入** | 第一次用、试新模型 |
| 指引 | 讲解并在屏幕上指、圈、画箭头，**从不操作** | “这个按钮在哪？” |
| 后台 | 只操作你在“共享范围”里选的**一个应用**，用 UI 自动化和窗口消息，**不动你的鼠标键盘** | 让它在记事本、浏览器里干活，你继续用电脑 |
| 接管 | 真实移动鼠标、点击、打字 | 跨应用的完整任务 |

“共享范围”选“整个主屏幕”时，模型看到主显示器的全部画面；选某个应用时（私有模式），只有这个应用的窗口被截取，其他区域全黑，它也只能操作这个应用。

## 什么会离开你的电脑

- 你选的模型服务商会收到：你的请求文字、共享范围内的截图（缩放后的 JPEG），以及私有模式下目标应用的控件列表（不含密码框内容）。
- 语音转文字：用本机离线语音模型时录音不离开电脑；选 OpenAI / DeepSeek / Gemini 时，它们会收到你按住说话期间的录音。
- 判断模型选“本地规则”时不发送任何东西。
- 本应用没有任何统计或遥测；Key 只在 Windows 凭据管理器和大脑进程的环境变量里。

## 从源码构建

需要：

- Rust（MSVC 工具链）和 Visual Studio 生成工具（“使用 C++ 的桌面开发”）
- python.org 的 **Python 3.13**（用来给内置大脑安装依赖；安装包里带的是官方签名的嵌入式 Python）
- Windows 自带的 PowerShell 即可（5.1 或 7 都行）

```powershell
git clone https://github.com/lingdujieshuo/freefall-windows
cd freefall-windows
powershell -ExecutionPolicy Bypass -File clients\windows-app\scripts\build.ps1   # 自动找 Python 3.13，也可加 -HostPython 路径
```

脚本做两件事：

1. `clients\windows-app\scripts\build-brain.ps1`：下载并校验 python.org 嵌入式 Python 3.13（SHA-256 固定、逐个校验签名），按哈希锁文件 `scripts\brain-lock-windows.txt` 安装依赖，放到 `clients\windows-app\src-tauri\brain\`。
2. `cargo tauri build`：生成 NSIS 安装包，位置是 `C:\ff-target\release\bundle\nsis\Freefall_0.2.1_x64-setup.exe`（构建目录放在 `C:\ff-target`，避免 Windows 260 字符路径限制）。

已经生成过大脑、只改了界面或 Rust 代码时：`build.ps1 -SkipBrain`。

### 开发调试

```powershell
# 大脑用你自己的 Python（仓库根目录执行一次 pip install -e .）
$env:FREEFALL_PYTHON = "C:\path\to\venv\Scripts\python.exe"
cd clients\windows-app\src-tauri
cargo run
```

在 macOS / Linux 上也能运行整个应用（用核心自带的假后端，不会截屏也不会动键鼠），方便调界面：

```bash
pip install -e .                       # 仓库根目录
cd clients/windows-app/src-tauri
FREEFALL_PYTHON=$(which python) cargo run
```

### 测试

```bash
cd clients && cargo test --workspace                     # 上游核心 + Windows 后端的全部决策逻辑
cd clients/windows-app/src-tauri
FREEFALL_PYTHON=/path/to/python cargo test               # 应用自身 + 用真实大脑跑的端到端测试
```

端到端测试启动真实的 Python 大脑（脚本化的假模型，无需 Key），依次验证：演练任务、带主人证明的接管会话、无证明的连接被拒绝、按住说话的音频上传与转写、停止。

## 目录结构

```
clients/windows-app/          ← 本仓库新增：Windows 托盘应用
  src-tauri/src/
    lib.rs        托盘、窗口、浮层、快捷键、Tauri 命令
    agent.rs      任务线程：会话、确认、浮层事件、停止
    brain.rs      启动/重启 Python 大脑（空闲端口 + 主人令牌）
    voice.rs      麦克风采集，重采样为 24 kHz PCM16
    platform.rs   Windows 后端、应用列表、窗口不被截屏
    settings.rs   设置与大脑配置文件
    secrets.rs    Windows 凭据管理器
    owner.rs      主人令牌的 HMAC 证明
  ui/             面板和浮层（纯 HTML/CSS/JS）
  scripts/        build.ps1、build-brain.ps1
clients/core/     上游 Rust 共享核心（本仓库加了确认回调、浮层回调、音频上传、主人证明）
clients/windows/  上游 Windows 后端
src/freefall/     上游 Python 大脑
app/              上游 macOS 应用（Swift）
```

## 已知限制

- 安装包未签名（SmartScreen 会提示）。
- 浮层和全屏共享只覆盖**主显示器**；私有模式按应用窗口所在的显示器。
- 以管理员身份运行的窗口在前台时，Windows 不把键盘事件交给 Freefall 的钩子，两次 Esc 可能失效：先点一下普通窗口。
- Windows Terminal 不能作为私有模式目标（它的标签页里可能是别的程序），用独立的 `conhost.exe powershell` 窗口代替。
- 浮层只画上游的 v1 图形（点、圈、箭头、高亮）；上游 macOS 版的完整绘图（卡片、笔迹、答案卡片）还没有移植。

## 许可与致谢

MIT。Freefall 的大脑、协议、Rust 核心与 Windows 后端来自 [walidboulanouar/freefall](https://github.com/walidboulanouar/freefall)（Copyright (c) 2026 Freefall contributors），本仓库基于其 2026-12-16 的提交 `4ddb9ab`。上游英文说明见 [README.upstream.md](README.upstream.md)。
