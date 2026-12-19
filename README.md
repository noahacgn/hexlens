<div align="center">

# HexLens · 海克斯视界

**面向《云顶之弈》（S19 国服独立客户端）的开源免费、免安装、极轻量级强化符文与装备武器库 OCR 评级悬浮工具**

[![下载最新版本](https://img.shields.io/github/v/release/noahacgn/hexlens?label=下载最新版本&color=d4a853&style=for-the-badge)](https://github.com/noahacgn/hexlens/releases/latest)
[![总下载量](https://img.shields.io/github/downloads/noahacgn/hexlens/total?label=总下载量&color=2ea043&style=for-the-badge)](https://github.com/noahacgn/hexlens/releases)
[![CI](https://img.shields.io/github/actions/workflow/status/noahacgn/hexlens/ci.yml?branch=main&label=CI&style=for-the-badge)](https://github.com/noahacgn/hexlens/actions/workflows/ci.yml)
[![Windows](https://img.shields.io/badge/Windows-10%20%2F%2011%20x64-0078d6?style=for-the-badge)](https://github.com/noahacgn/hexlens/releases/latest)
[![License](https://img.shields.io/github/license/noahacgn/hexlens?style=for-the-badge)](LICENSE)

</div>

基于 **Rust + Tauri v2 + React + Windows 原生 OCR（`Windows.Media.Ocr`）** 构建，单文件仅约 **6.5 MB**，无需安装 Python 或下载百兆级 OCR 模型。平时零后台抓帧占用，按一下快捷键即可在游戏卡片上方直接浮现 `S / A / B / C / D` 评级。

<p align="center">
  <img src="docs/images/augment-overlay-preview.webp" alt="HexLens 游戏内强化符文悬浮评级效果预览" width="100%" />
</p>
<p align="center">
  <sub>实机效果：在强化符文选择界面按下 <code>`</code> 键，卡片上方即时弹出评级、名称与标签（默认 3 秒自动隐藏，点击穿透游戏）</sub>
</p>

---

## 新手 3 步快速开始

### 第 1 步：下载绿色版（无需安装）

前往 **[GitHub Releases 最新版本页面](https://github.com/noahacgn/hexlens/releases/latest)**，展开底部 **Assets**，任选其一下载：

| 文件名 | 说明 | 推荐人群 |
| :--- | :--- | :--- |
| **`HexLens-vX.Y.Z-windows-x64.exe`** | 单文件绿色版，下载后**直接双击即可运行** | **绝大多数玩家（推荐）** |
| **`HexLens-vX.Y.Z-windows-x64.zip`** | 便携压缩包，内含 `hexlens.exe` 与中文《使用说明》 | 偏好打包收藏的用户 |

> **系统要求**：Windows 10 / 11（64 位）。程序配置与数据缓存保存在 `%LOCALAPPDATA%\HexLens`，无需安装，删除 `.exe` 即卸载。

### 第 2 步：首次运行放行提示

1. **若弹出蓝屏提示「Windows 已保护你的电脑」**：
   由于个人开源项目未购买商业代码签名证书，Windows SmartScreen 首次运行未签名程序时会自动拦截。请点击 **「更多信息」** → 点击 **「仍要运行」** 即可。
2. **弹出管理员权限授权（UAC）**：
   点击 **「是」**。因为腾讯国服《云顶之弈》客户端默认以管理员权限运行，本工具需同级权限才能在游戏前台稳定响应全局快捷键。

### 第 3 步：进游戏按快捷键看评级

1. 在《云顶之弈》视频设置中，将显示模式切换为 **「无边框」** 或 **「窗口模式」**（⚠️ **独占全屏**下 Windows 不会显示置顶悬浮窗）。
2. 对局中进入 **强化符文（3 选 1）** 或 **装备武器库 / 锻造器（3 / 4 / 5 选 1）** 界面时，按下键盘左上角 **`` ` ``**（波浪键，`Esc` 下方）。快捷键仅在游戏窗口处于前台时激活，切出游戏或未启动游戏时自动释放，不影响日常打字。
3. 卡片上方会立刻浮现 `S / A / B / C / D` 评级悬浮徽章，默认 **3 秒后自动消失**，点击直透游戏不抢焦点；刷新符文或换下一组时再按一次即可更新。

> 💡 **小贴士**：点击主窗口右上角 `×` 会最小化到右下角系统托盘静默运行；需要重新打开主界面时，双击桌面程序或左键点击托盘图标即可，右键托盘图标可彻底退出。

---

## 安全与透明说明

- **零内存读取、零进程注入、零游戏文件修改**：HexLens 仅在你主动按下快捷键的瞬间通过系统标准接口截取游戏窗口画面，使用 Windows 内置 OCR 识别文字并在屏幕顶层绘制透明提示，不调用 `OpenProcess`，不对游戏进程做任何写入或挂钩。
- **完全开源、云端透明构建**：所有 Release 产物均由本仓库 [GitHub Actions 发布工作流](.github/workflows/release.yml) 从公开源码自动编译生成，并随版本附带 `SHA256SUMS.txt` 校验值，无广告、无遥测、无闭源黑盒。

---

## 核心特性

- **按需触发与场景自动识别**：同时支持强化符文 3 选 1 与全品类装备武器库/锻造器（神器、光明、成装、纹章、辅助装与散件，兼容 3 / 4 / 5 选 1），普通对局误触仅顶部轻提示，不遮挡棋盘。
- **3 秒扫读透明悬浮层**：卡片上方叠加 `S / A / B / C / D` 评级与可选附注（符文显示名称与类型，装备显示名称、均名与前四率），点击穿透游戏、不抢焦点，支持自由切换显示时长（`2秒 / 3秒 / 5秒 / 10秒 / 常驻`）与信息密度（`仅徽章 / 含名称数据`）。
- **零模型体积 Windows 原生 OCR**：直接调用 Windows 10/11 内置 `Windows.Media.Ocr`，结合对比度增强、武器库动态卡槽探测、词库模糊匹配与符文银/金/彩阶位色系消歧。
- **MetaTFT 1:1 静默热更新**：启动自动后台同步 MetaTFT 强化符文榜与装备实时统计（钻石+ 近 3 天），结合国服官方 `hex.js` / `equip.js` 补全中文名称、别名与效果描述；内置 S19 离线种子数据兜底，支持 HTTP / SOCKS5 代理。
- **双视图低负担主界面**：精简为「总览」（高频开关即时生效 + 最近一次识别详情 + 自由录制任意单键/组合键）与「评级图鉴」（支持关键词搜索、阶位/品类筛选与装备数据表头排序）。

---

## 常见问题排查（FAQ）

<details>
<summary><strong>1. 双击提示「Windows 已保护你的电脑」或杀毒软件报毒怎么办？</strong></summary>

- **Windows SmartScreen**：点击弹窗里的 **「更多信息」→「仍要运行」**。
- **杀毒软件误报**：未签名的 Rust/Tauri 桌面工具且带有管理员清单时，偶发被部分安全软件启发式误报。你可以核对 Release 中的 `SHA256SUMS.txt`，或在确认来源为本仓库官方 Release 后添加到信任区；不放心也可以按文末说明自行从源码编译。

</details>

<details>
<summary><strong>2. 游戏里按 <code>`</code> 没反应，或看不到悬浮评级？</strong></summary>

请依次检查以下三项：
1. **游戏显示模式与前台焦点**：确认游戏已设为 **无边框** 或 **窗口模式**（不要使用独占全屏），且当前鼠标焦点位于游戏窗口内（HexLens 仅在游戏前台激活快捷键，避免游戏外占用按键）。
2. **连接与权限状态**：切回 HexLens 主界面，确认右上角显示 **「游戏已连接」**，且未出现普通权限警告（若出现，点击提示中的一键管理员重启）。
3. **快捷键冲突**：部分输入法或软件可能占用 `` ` `` 键，可在主界面「总览」里点击快捷键录制框，改为顺手的单键或组合键（例如 `F8`、`Alt + Q`），修改后立即生效。

</details>

<details>
<summary><strong>3. 提示「未检测到 Windows 简体中文 OCR 语言包」怎么办？</strong></summary>

点击 HexLens 提示条中的 **「打开语言设置」** 按钮（或手动进入 `Windows 设置 → 时间和语言 → 语言和区域`），确保已添加 **中文（简体，中国）**，点击其语言选项并下载 **光学字符识别（OCR）** / 基本输入组件，完成后重启 HexLens 即可。

</details>

<details>
<summary><strong>4. 双击无法打开或主界面白屏（部分旧版 Windows 10）？</strong></summary>

HexLens 依赖系统内置的 **Microsoft Edge WebView2 运行时**（Windows 11 及新版 Windows 10 已预装）。若精简版系统缺失该组件，请前往 [微软 Edge WebView2 官网](https://developer.microsoft.com/zh-cn/microsoft-edge/webview2/) 下载安装「常青引导程序（Evergreen Bootstrapper）」后重新打开即可。

</details>

<details>
<summary><strong>5. 启动同步 MetaTFT 数据超时或失败？</strong></summary>

若本地网络直连 MetaTFT 不稳定，点击主界面右上角 **「代理」**，填写本机 HTTP 或 SOCKS5 代理地址（例如 `http://127.0.0.1:7890`）并应用同步。即使完全不配置代理或离线状态，工具仍会自动使用本地缓存与内置 S19 种子数据正常工作。

</details>

<details>
<summary><strong>6. 遇到某个符文/装备识别错误或无法识别？</strong></summary>

欢迎提交 [问题反馈 (Issue)](https://github.com/noahacgn/hexlens/issues/new/choose)，附上你的分辨率、显示模式和当时画面截图（建议先遮挡个人 ID），我们会持续跟进优化。

</details>

---

## 开发与从源码构建

### 环境要求

- Windows 10 / 11（已安装简体中文系统语言包与 Edge WebView2 运行时）
- Rust（MSVC 工具链）
- Node.js 20+ 与 pnpm 10+

### 本地开发与测试

```bash
# 安装前端依赖
pnpm install

# 启动开发环境
pnpm tauri dev

# 运行 Rust 单元测试
cargo test --manifest-path src-tauri/Cargo.toml

# 可选：附带 MetaTFT 实时接口联调测试（PowerShell）
$env:HEXLENS_LIVE_SYNC="1"; cargo test --manifest-path src-tauri/Cargo.toml -- --nocapture
```

### 构建单文件 Release

```bash
pnpm tauri build
```

构建完成后，单文件可执行程序位于 `src-tauri/target/release/hexlens.exe`。

---

## 免责声明与开源协议

- 本项目为社区开源工具，与 Riot Games（拳头游戏）、腾讯游戏及 MetaTFT 无任何官方关联或背书；游戏相关名称、图标与数据归原权利方所有。
- 本项目基于 [MIT License](LICENSE) 开源。
