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

- **托盘应用 + 简体中文、繁體中文和英文面板**：输入或按住说话下任务，实时看到它的思考、每一步命令和结果。
- **按住说话**：默认 `Ctrl+Alt+Space`，松开即发送；中文识别（`zh`）。
- **四种模式**：演练（只标出要点哪里，默认）/ 指引（讲解并指给你看）/ 后台（只在选定的一个应用里用 UI 自动化操作，不动你的鼠标键盘）/ 接管（真实控制鼠标键盘，需先在设置里同意）。
- **屏幕浮层**：一个小水滴飞到它要点的位置，并画出圈、箭头和高亮；默认向 Windows 请求从屏幕捕获中隐藏浮层和主面板，可分别开启录制。
- **本次任务授权**：接管和后台模式开始时可选择“允许本次任务”或“逐步确认”。60 秒未选择自动取消。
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

### Windows x64 下载 · [v0.2.8 发布说明](https://github.com/lingdujieshuo/freefall-windows/releases/tag/v0.2.8)

| 版本 | 使用方法 |
|---|---|
| [安装版 EXE](https://github.com/lingdujieshuo/freefall-windows/releases/download/v0.2.8/Freefall_0.2.8_x64-setup.exe) | 按当前用户安装，无需管理员权限。 |
| [免安装版 ZIP](https://github.com/lingdujieshuo/freefall-windows/releases/download/v0.2.8/Freefall_0.2.8_x64-portable.zip) | 完整解压到较短的路径，例如 `D:\Freefall`，双击 `freefall-desktop.exe`。保留同目录的 `brain` 文件夹。 |

**想自己编译？** 查看[从 GitHub 拉取源码并一键生成 Windows 安装包](#从源码构建)。准备好环境后，在仓库根目录运行 `.\build.cmd` 即可。

两个版本均内置 Python 运行环境，视觉模型和离线语音模型需要另行准备。免安装版沿用当前 Windows 用户的设置、缓存和凭据。切换版本前，请先从系统托盘退出正在运行的 Freefall。

程序尚未签名。可用 PowerShell 的 `Get-FileHash` 对照 [SHA256SUMS.txt](https://github.com/lingdujieshuo/freefall-windows/releases/download/v0.2.8/SHA256SUMS.txt) 验证文件。

需要 Windows 10 2004 或更高版本（Windows 11 推荐），WebView2 运行时（Windows 10/11 已自带）。

### macOS 下载（Apple 芯片 M1/M2/M3/M4，macOS 14+）

下载 **[Freefall-0.2.8-mac-arm64.dmg](https://github.com/lingdujieshuo/freefall-windows/releases/download/v0.2.8/Freefall-0.2.8-mac-arm64.dmg)**（[所有版本](https://github.com/lingdujieshuo/freefall-windows/releases)）。Mac 版是上游原生的菜单栏应用（语音、指引绘图、接管、后台模式），本仓库给它加上了 **LocModel** 本机模型和与 Windows 版相同的大脑改进。界面目前是英文。Intel Mac 不支持。

**安装（Mac 版没有苹果签名，第一次要多一步）：**

1. 双击 DMG，把 **Freefall** 拖进“应用程序”文件夹。
2. 打开“终端”，粘贴下面这行并回车（去掉“从网上下载”的隔离标记，否则 macOS 会提示“已损坏，无法打开”）：
   ```bash
   xattr -dr com.apple.quarantine /Applications/Freefall.app
   ```
   不想用终端：先双击打开一次，被拦后去 **系统设置 → 隐私与安全性**，在底部点 **仍要打开**。
3. 打开 Freefall（在屏幕右上角菜单栏）。按提示允许 **屏幕录制**、**辅助功能**、**麦克风** 权限；改完权限后退出 Freefall 再打开一次。
4. 用本机模型：在 [LocModel](https://locmodel.com) 里启动一个能看图的模型，Freefall 设置 → Models 选 **LocModel**，模型名留 `local`（自动用 LocModel 正在跑的模型）。也可以选 OpenRouter、OpenAI、Claude、Gemini、DeepSeek 并填 Key。

可用 `shasum -a 256 Freefall-*.dmg` 对照 Release 里的 `SHA256SUMS-mac.txt` 验证文件。

**自己打包 Mac 版**（需要 Xcode 命令行工具 `xcode-select --install` 和 Python 3.11+）：

```bash
git clone https://github.com/lingdujieshuo/freefall-windows
cd freefall-windows
bash build-mac.sh --unsigned            # 生成 dist/Freefall-<版本>-mac-arm64.dmg
bash build-mac.sh --unsigned --upload   # 同时上传到 GitHub Release（需要 gh auth login）
```

不加 `--unsigned` 时，钥匙串里的 Developer ID 证书会自动用来签名；再设 `FREEFALL_NOTARY_PROFILE` 还会公证（见 `build-mac.sh` 开头的说明）。

## 快速上手

1. 打开 Freefall，右上角 ⚙ 进入设置。
2. 选择**规划模型**（必须是能看图的模型）：
   - **本机免费（默认）：LocModel**。打开 [LocModel](https://locmodel.com)，在“运行”页启动一个带“看图”标签的模型（如 Qwen3.6、Gemma 4），回到 Freefall 设置里点“检测 LocModel”，不用填 Key。
   - 想省事：OpenRouter，一个 Key 用几百个模型，默认 `google/gemini-3.1-flash-lite`。
   - 用 DeepSeek：选 DeepSeek，填 `DEEPSEEK_API_KEY`（注意 `deepseek-v4-pro` 不能看图）。DeepSeek Key 也能做语音识别。
   - 也支持 Ollama（`ollama pull qwen3-vl:8b`）和 LM Studio。
   - 只想先看看能不能跑：服务商选“演示”，不需要 Key。
3. **语音**：设置 → 语音 → “离线语音模型”，下载 Whisper Small（250 MB）或 Whisper Turbo（1.1 GB，更准）。下载一次就能离线识别中文，声音不出电脑；没翻墙就勾上“用国内镜像下载”。语音转文字保持“自动”：用 LocModel 等本机模型时只用本机语音模型；用在线模型时优先用 OpenAI / DeepSeek / Gemini 的 Key，没有 Key 就用本机语音模型。
4. 点“保存并重启大脑”，右上角变成绿色“就绪”。
5. 回到主面板，选模式，输入任务或按住 `Ctrl+Alt+Space` 说话。

关闭面板只是隐藏到托盘；`Ctrl+Alt+F` 或单击托盘图标重新打开。

### 0.2.8 繁體中文

在 **设置 → 外观 → 界面语言** 选择 **繁體中文**。切换后立即保存，不需要重新启动。也可以从英文界面的 **Settings → Appearance → Interface language** 切换。

**繁體中文** · 從「設定 → 外觀 → 介面語言」選擇語言。主面板、設定頁面、授權視窗、浮動提示與系統匣選單都支援繁體中文。介面語言與語音辨識語言分開設定。接管整個主螢幕時，可輸入「開啟記事本」或「打開記事本」來啟動 Windows 內建的記事本。

[繁體中文介面預覽](clients/windows-app/screenshots/traditional.png)

### 0.2.7 界面与模型设置

<p align="center">
  <img src="clients/windows-app/screenshots/main.png" width="31%" alt="简体中文浅色任务页">
  <img src="clients/windows-app/screenshots/dark.png" width="31%" alt="English dark theme">
  <img src="clients/windows-app/screenshots/display.png" width="31%" alt="语言、主题和录屏设置">
</p>

- **设置 → 模型**。选择服务商后，规划模型只显示该服务商需要的字段。[LocModel 示例](clients/windows-app/screenshots/models.png)中可检测模型和地址。[云端示例](clients/windows-app/screenshots/api.png)中可填写对应的 API Key。兼容接口还可自定义 Base URL。
- **凭据**。已保存的密钥不会回填。留空保留，点“清除”后需保存才会删除。切换服务商会临时保留当前编辑内容，保存时只提交规划、判断及语音当前选中的服务所需的密钥。返回任务页会丢弃未保存的模型和密钥修改。
- **设置 → 外观**。可切换简体中文、繁體中文和 English，选择浅色、深色或跟随系统。主面板右上角的太阳和月亮按钮可以快速切换。语言与主题即时保存，语音识别语言可在“语音”里单独配置。
- **任务页**。点击示例可将文字填入输入框，编辑后按 Enter 发送。Shift+Enter 换行。
- **English**. Open Settings → 外观 (Appearance) → 界面语言 (Interface language) and choose English. Theme and language changes apply immediately.

以上截图使用示例配置。

### 0.2.6 删除键与 OBS 录屏

- 在 Windows 接管和后台模式中，`press del`、`press delete`、`press forwarddelete` 都对应 Delete。编辑文本时删除光标右侧字符。退格请用 `press backspace` 或 `press bksp`。
- 打开 **设置 → 外观 → 浮层与录屏**，按需勾选 **允许 OBS 等录屏软件录制主面板** 和 **允许录制操作浮层**，保存后立即生效。若要展示鼠标落点，保留“显示操作落点和标注”。
- 主面板与浮层是不同窗口。在 OBS 使用“显示器采集”并选择主屏幕，能同时录制桌面上可见的面板和操作提示。若只采集浏览器窗口，录制范围仅限该窗口。
- 录屏选项默认关闭。开启后，整屏共享时视觉模型也可能看到任务内容。录制结束后可关闭这些选项。授权弹窗始终请求从屏幕捕获中排除。录制敏感内容前请检查预览。

### 0.2.5 任务授权、记事本和滚动

接管和后台模式在任务开始时只显示一个授权窗口。核对任务与共享范围后再选择。按住说话时先在本机暂存录音，松开按键后再询问授权。

- **允许本次任务**会跳过常规步骤的逐次确认，包括可能发送、删除或付款的动作。只对可信任务使用。关闭窗口、标签页和退出程序的快捷键仍需确认，禁止操作仍会被拦截。
- **逐步确认**保留风险步骤的单独提示。涉及敏感数据、账号和交易时建议选择此项。
- **取消**或等待 60 秒会放弃任务。运行期间可双按 Esc 停止。任务结束、停止或失败后，授权随会话失效。演练和引导不需要任务授权。

选择“接管”和整个主屏幕后，可用以下指令验证。

1. 输入“打开记事本”。客户端直接启动 Windows 系统目录中的 notepad.exe，核对前台进程，避免误选 Notepad++。输入“打开记事本，输入 Freefall 测试”会将后半句交给模型。语音和其他自由表述由模型理解。
2. 将较长网页置于前台，输入“在网页正文向下滚动约 500 像素一次，然后结束”。Windows 客户端会将像素换算为滚轮刻度，实际距离随系统设置和应用变化。

### 0.2.4 接管模式排查

旧版在 Windows 上同时启用离线语音和屏幕识别时，监控父进程的管道读取可能阻塞 NumPy 加载，首帧截图无法解码。此时本机模型和云端 API 都收不到任务。0.2.4 改用非阻塞管道检查，保留 Whisper 预加载。升级时请一并更新 `brain` 目录，单独替换桌面 EXE 无法修复旧版 Python 进程。

1. 在 LocModel 启动带视觉组件的模型。设置里点“检测 LocModel”，核对正在运行的模型和地址，保存后等待“就绪”。
2. 选择“演练”，发送“只移动鼠标到屏幕正中心一次，然后结束”。面板应依次显示连接、截取画面、发送、思考和执行。演练只会显示规划结果。
3. 切到“接管”后，可以用同样的任务验证鼠标移动。操作行下方显示“已执行（鼠标/键盘）”表示系统接受了输入。若仅有模型回复，任务末尾会提示未执行操作。
4. “已发送”后 15 秒仍未收到文字任务的接收确认，程序会报错。点击右上角状态可查看日志并重启大脑。若已到“思考中”，请核对模型服务运行状态和任务时限。

“设置”里的“在本机保存运行日志”控制本地诊断记录。日志可能包含任务和输入文字，不保存截图。分享日志前请先检查敏感内容。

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

在 Windows 10/11 x64 上，用 PowerShell 从 GitHub 拉取源码，就能在本机生成可双击安装的 `.exe`。编译时无需配置 API Key、启动 LocModel、下载模型或安装 Node.js。

### 1. 准备编译环境（首次）

需要 Git、64 位 Python **3.13**、Visual Studio 2022 的 **使用 C++ 的桌面开发** 工作负载（含 MSVC 和 Windows SDK），以及 Rust 的 x64 MSVC 工具链。已装好的项目可以跳过。

使用 WinGet 的电脑可以在 PowerShell 里逐行执行以下命令。安装生成工具时，按 Windows 提示授权并等待安装完成。

```powershell
winget install -e --id Git.Git
winget install -e --id Python.Python.3.13
winget install -e --id Microsoft.VisualStudio.2022.BuildTools --override "--wait --passive --norestart --add Microsoft.VisualStudio.Workload.VCTools --includeRecommended"
winget install -e --id Rustlang.Rustup
```

已有 Visual Studio 或 Build Tools 的电脑，可在 Visual Studio Installer 中选择「修改」，勾选「使用 C++ 的桌面开发」。也可参考 [Tauri 的 Windows 环境说明](https://v2.tauri.app/start/prerequisites/)和 [Microsoft 的 C++ 生成工具组件清单](https://learn.microsoft.com/en-us/visualstudio/install/workload-component-id-vs-build-tools?view=vs-2022)。

安装后若提示重启，请先重启电脑。然后**重新打开 PowerShell**，检查工具是否可用。

```powershell
git --version
py -3.13 --version
rustc -vV
cargo --version
```

确认 Python 显示 `3.13.x`，Rust 的 `host` 为 `x86_64-pc-windows-msvc`。如果 Rust 使用其他工具链，可在当前窗口运行下面两行，关闭窗口后恢复原有选择。

```powershell
rustup toolchain install stable-x86_64-pc-windows-msvc
$env:RUSTUP_TOOLCHAIN = "stable-x86_64-pc-windows-msvc"
```

### 2. 首次拉取并编译

复制下面整段到 PowerShell。源码会放在当前用户目录的 `freefall-windows` 文件夹里。如果已经用 Git 拉取过，请直接用第 4 步。

> 一键脚本随 `main` 分支提供。v0.2.8 发布时的源码压缩包中还没有根目录的 `build.cmd`，请使用下面的命令获取包含脚本的源码。

```powershell
$repo = Join-Path $HOME "freefall-windows"
git clone --branch main https://github.com/lingdujieshuo/freefall-windows.git "$repo"
if ($LASTEXITCODE -eq 0) { & "$repo\build.cmd" }
```

也可以在仓库根目录双击 [build.cmd](build.cmd)，或在该目录打开 PowerShell 执行以下命令。

```powershell
.\build.cmd
```

请保持联网。[构建脚本](clients/windows-app/scripts/build.ps1)会下载并校验嵌入式 Python，按[锁定清单](scripts/brain-lock-windows.txt)安装依赖，再调用 Tauri 编译并打包。缺少 Tauri CLI 2 时脚本会自动安装。首次编译耗时较长，建议在 PowerShell 中运行，方便查看进度和错误。

### 3. 找到安装包

看到 `Running makensis` 时，脚本正在压缩安装文件。这一步可能几分钟都没有新输出，请等到出现 `built` 和 `sha256` 两行再打开安装包。

成功后，终端的 `built` 行会显示安装包的完整路径，`sha256` 行会给出本次构建的校验值。以 v0.2.8 为例，默认生成的文件如下。

```text
C:\ff-target\release\bundle\nsis\Freefall_0.2.8_x64-setup.exe
```

双击 `Freefall_版本号_x64-setup.exe` 安装。版本号取自 [tauri.conf.json](clients/windows-app/src-tauri/tauri.conf.json)。本地构建的安装包未签名，Windows 可能会显示 SmartScreen 提示。

如果设置过 `CARGO_TARGET_DIR`，请以终端输出为准。下面的命令可以打开安装包目录。

```powershell
$target = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { "C:\ff-target" }
Invoke-Item (Join-Path $target "release\bundle\nsis")
```

### 4. 以后更新源码并重新编译

在 `main` 分支上使用以下命令。如果源码放在其他位置，请把第一行改成实际的仓库目录。更新失败时不会继续编译。

```powershell
$repo = Join-Path $HOME "freefall-windows"
git -C "$repo" pull --ff-only
if ($LASTEXITCODE -eq 0) { & "$repo\build.cmd" }
```

### 常见问题

- **找不到 Python 3.13**。在仓库根目录运行 `.\build.cmd -HostPython "C:\Python313\python.exe"`，将路径换成实际的 64 位 Python 3.13 解释器。
- **找不到 `link.exe` 或 Windows SDK**。打开 Visual Studio Installer，检查是否已安装 C++ 桌面开发工作负载和 Windows SDK。缺少 `msvcp140.dll` 或 `msvcp140_1.dll` 时运行 `winget install -e --id Microsoft.VCRedist.2015+.x64`。
- **默认输出目录不可写**。在当前窗口执行 `$env:CARGO_TARGET_DIR = "D:\ff-target"`，换成自己有写入权限的短路径，再运行 `.\build.cmd`。
- **只改了界面或 Rust 代码**。同一份源码已完整编译成功后，可在仓库根目录运行 `.\build.cmd -SkipBrain` 复用内置 Python 环境。拉取更新或修改 Python 代码、依赖后请运行完整的 `.\build.cmd`。

### 可选的本地视觉模型测试

要验证本机的视觉模型，可启动 LocModel 和支持看图的 Qwen4，安装好 Whisper Small，在仓库根目录运行下列测试。第一项用固定的蓝色矩形图片和模拟输入测试接管，第二项只在本机演练模式连续截取五次真实屏幕，使用脚本模型，不发送真实输入。

```powershell
$env:CARGO_TARGET_DIR = "C:\ff-target"
Set-Location clients\windows-app\src-tauri
$env:FREEFALL_PYTHON = (Resolve-Path brain\python\python.exe).Path
cargo test --release --test brain_e2e local_vision_drive_with_speech_enabled -- --ignored --nocapture
cargo test --release --test brain_e2e repeated_windows_capture -- --ignored
```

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
build.cmd         Windows 一键编译入口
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
app/              上游 macOS 应用（Swift，本仓库加了 LocModel）
build-mac.sh      macOS 一键打包 DMG
```

## 已知限制

- 安装包未签名（SmartScreen 会提示）。
- 浮层和全屏共享只覆盖**主显示器**；私有模式按应用窗口所在的显示器。
- 以管理员身份运行的窗口在前台时，Windows 不把键盘事件交给 Freefall 的钩子，两次 Esc 可能失效：先点一下普通窗口。
- Windows Terminal 不能作为私有模式目标（它的标签页里可能是别的程序），用独立的 `conhost.exe powershell` 窗口代替。
- 浮层只画上游的 v1 图形（点、圈、箭头、高亮）；上游 macOS 版的完整绘图（卡片、笔迹、答案卡片）还没有移植。

## 许可与致谢

MIT。Freefall 的大脑、协议、Rust 核心与 Windows 后端来自 [walidboulanouar/freefall](https://github.com/walidboulanouar/freefall)（Copyright (c) 2026 Freefall contributors），本仓库基于其 2026-12-16 的提交 `4ddb9ab`。上游英文说明见 [README.upstream.md](README.upstream.md)。
