# Freefall for Windows（托盘应用）

Tauri 2 应用：界面、设置、按住说话、确认弹窗和屏幕浮层；底层用 `../core`（共享核心）和 `../windows`（Windows 后端），大脑是仓库根目录的 Python 包。

- 在当前目录运行 `..\..\build.cmd` 即可生成 Windows 安装包。详见[环境准备与编译教程](../../README.md#从源码构建)。
- 开发运行：`$env:FREEFALL_PYTHON = "...\python.exe"; cd src-tauri; cargo run`
- 测试：`FREEFALL_PYTHON=... cargo test`（在 `src-tauri` 里）

完整说明见仓库根目录的 [README.md](../../README.md)。
