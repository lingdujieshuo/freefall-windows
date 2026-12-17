# Freefall for Windows（托盘应用）

Tauri 2 应用：界面、设置、按住说话、确认弹窗和屏幕浮层；底层用 `../core`（共享核心）和 `../windows`（Windows 后端），大脑是仓库根目录的 Python 包。

- 构建安装包：`pwsh scripts\build.ps1 -HostPython "C:\Python313\python.exe"`
- 开发运行：`$env:FREEFALL_PYTHON = "...\python.exe"; cd src-tauri; cargo run`
- 测试：`FREEFALL_PYTHON=... cargo test`（在 `src-tauri` 里）

完整说明见仓库根目录的 [README.md](../../README.md)。
