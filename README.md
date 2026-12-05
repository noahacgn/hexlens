# HexLens · 海克斯视界

面向《云顶之弈》（S19 国服独立客户端）的轻量级、免安装强化符文快捷键 OCR 评级工具。

基于 **Rust + Tauri v2 + React + Windows 原生 OCR（`Windows.Media.Ocr`）** 从零构建，无需打包百兆级 OCR 模型或 Python 环境，按快捷键即时截屏识别，不占后台性能。

## 核心特性

- **极简按需触发**：平时零后台抓帧占用，在强化符文选择界面按下全局快捷键（默认 `Alt+Q`，已避开国服阵容助手 `F2`，支持在系统设置中自由录制任意单键如 `` ` ``、`F3`、小键盘或组合键并立即生效）即可瞬间识别。
- **透明鼠标穿透悬浮层**：直接在 3 张强化符文卡片上方叠加 `S / A / B / C / D` 彩色评级徽章与极简附注（匹配符文名、类型、出现阶段），不抢占游戏焦点、点击直透游戏，刷新符文后再按一次快捷键即时更新。
- **零模型体积原生 OCR**：直接调用 Windows 10/11 内置 `Windows.Media.Ocr`（自动检测简体中文语言包状态），结合对比度增强、词库模糊匹配与卡片银/金/彩阶位色系消歧。
- **MetaTFT 直连热更新**：客户端直接请求 MetaTFT 前端评级接口与中文词库，辅以国服官方静态库补全别名与描述，内置 S19 离线种子数据兜底，支持配置 HTTP/SOCKS5 代理或自定义镜像前缀。
- **可视化拖框校准 + 本地截图测试**：自动锚定游戏窗口物理客户区并兼容任意 DPI 缩放；内置 16:9 初始坐标，支持导入本地截图或实机抓帧拖拽校准（带鱼屏、16:10 或游戏改版均可自助微调）。
- **绿色免安装单文件**：下载单个 `hexlens.exe` 双击即用。默认将配置和缓存保存在 `%LOCALAPPDATA%\HexLens` 保持桌面整洁；在程序同级目录新建名为 `portable` 或 `portable.txt` 的空文件即可切换为同目录便携存储。

## 使用说明

1. 将《云顶之弈》显示模式设置为 **无边框窗口** 或 **窗口模式**（独占全屏下系统不会渲染桌面置顶悬浮窗）。
2. 启动 `hexlens.exe`（Release 版内置管理员权限清单，确保在管理员权限运行的国服游戏前台也能稳定响应全局快捷键），确认仪表盘中 **Windows OCR（zh-Hans-CN）** 状态正常。
3. 对局进入强化符文选择界面后，按下 `Alt+Q` 查看卡片上方悬浮评级；若使用了刷新，再按一次 `Alt+Q` 即可重新识别。
4. 若屏幕比例非 16:9 或卡片位置有偏移，前往 **识别校准** 页面抓取游戏画面（或导入截图）拖动选框并保存即可。

> **网络提示**：若国内直连 MetaTFT 较慢或超时，可在 **系统设置 → MetaTFT 数据同步与网络** 中填写本机代理（如 `http://127.0.0.1:7890` / `socks5://127.0.0.1:7891`）或自定义反代镜像地址；即使完全离线也会使用内置 S19 种子数据与本地缓存。

## 开发与构建

### 环境要求
- Windows 10 / 11（已安装简体中文系统语言包与 Edge WebView2 运行时）
- Rust（MSVC 工具链）
- Node.js 20+ 与 pnpm

### 本地开发
```bash
pnpm install
pnpm tauri dev
```

### 运行测试
```bash
# 单元测试
cargo test --manifest-path src-tauri/Cargo.toml

# 附带 MetaTFT 实时接口联调测试
$env:HEXLENS_LIVE_SYNC="1"; cargo test --manifest-path src-tauri/Cargo.toml -- --nocapture
```

### 构建绿色单文件 Release
```bash
pnpm tauri build
```
构建完成后，可直接分发单文件绿色可执行程序：`src-tauri/target/release/hexlens.exe`。

## 架构扩展性

后端已按职责解耦为独立模块：
- `src-tauri/src/data/`：`DataProvider` 抽象（当前实现 `MetaTftProvider`，支持后续扩展或替换数据源）
- `src-tauri/src/tasks/`：`RecognitionTask` 抽象（当前实现 `AugmentRecognitionTask`，后续扩展装备评级可直接接入统一截图与悬浮层管线）

## 开源协议

本项目基于 [MIT License](LICENSE) 开源。
