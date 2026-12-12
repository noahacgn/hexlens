param(
    [Parameter(Mandatory = $true)]
    [string]$Tag,
    [string]$ExePath = "src-tauri/target/release/hexlens.exe",
    [string]$OutDir = "release-artifacts"
)

$ErrorActionPreference = "Stop"

if (-not (Test-Path $ExePath)) {
    throw "未找到构建产物: $ExePath"
}

if (Test-Path $OutDir) {
    Remove-Item -Recurse -Force $OutDir
}

$zipStage = Join-Path $OutDir "zip-stage"
New-Item -ItemType Directory -Force -Path $zipStage | Out-Null

$singleExeName = "HexLens-$Tag-windows-x64.exe"
$zipName = "HexLens-$Tag-windows-x64.zip"

$singleExeOut = Join-Path $OutDir $singleExeName
$zipOut = Join-Path $OutDir $zipName

Copy-Item $ExePath $singleExeOut
Copy-Item $ExePath (Join-Path $zipStage "hexlens.exe")

$guideTemplate = @'
HexLens · 海克斯视界 (__TAG__) 快速上手
========================================

1. 首次运行弹窗放行
   - 如 Windows 弹出「Windows 已保护你的电脑」，点击「更多信息」->「仍要运行」即可。
   - 弹出管理员权限（UAC）提示请点击「是」（用于兼容管理员运行的国服云顶客户端快捷键）。

2. 游戏显示设置（关键）
   - 请将《云顶之弈》设为「无边框」或「窗口模式」（独占全屏下系统不会显示桌面悬浮窗）。

3. 对局使用方法
   - 在强化符文选择（3 选 1）或装备武器库/锻造器（3/4/5 选 1）界面，按键盘左上角 ` （波浪键，Esc 下方）。
   - 卡片上方将自动弹出 S / A / B / C / D 评级标签，默认 3 秒自动隐藏；刷新后可再次按键更新。
   - 主界面点击右上角 X 会最小化至右下角系统托盘，双击程序或左键托盘图标可重新打开，右键托盘可退出。

4. 常见问题
   - 提示缺少简体中文 OCR 语言包：点击软件内「打开语言设置」安装简体中文 OCR 组件后重启。
   - 直连 MetaTFT 超时：点击右上角「代理」配置本机 HTTP/SOCKS5 代理；不配代理也可使用内置 S19 数据。
   - 项目主页与问题反馈：https://github.com/noahacgn/hexlens
'@

$guideContent = $guideTemplate.Replace("__TAG__", $Tag)
$utf8Bom = New-Object System.Text.UTF8Encoding($true)
$utf8NoBom = New-Object System.Text.UTF8Encoding($false)

$resolvedZipStage = (Resolve-Path $zipStage).Path
[System.IO.File]::WriteAllText((Join-Path $resolvedZipStage "使用说明.txt"), $guideContent, $utf8Bom)

Compress-Archive -Path (Join-Path $zipStage "*") -DestinationPath $zipOut -Force

$hashLines = @($singleExeName, $zipName) | ForEach-Object {
    $file = Join-Path $OutDir $_
    $hash = (Get-FileHash -Path $file -Algorithm SHA256).Hash.ToLowerInvariant()
    "$hash  $_"
}

$resolvedOutDir = (Resolve-Path $OutDir).Path
[System.IO.File]::WriteAllLines((Join-Path $resolvedOutDir "SHA256SUMS.txt"), $hashLines, $utf8NoBom)

$notesTemplate = @'
## 下载说明（小白直接看这里）

> **推荐下载单文件绿色版**：无需安装，下载后双击即可使用（支持 Windows 10 / 11 64 位）。

- **`__SINGLE_EXE__`**（推荐）：单文件绿色版，下载后直接双击运行。
- **`__ZIP_NAME__`**：便携压缩包，内含 `hexlens.exe` 与中文《使用说明》。
- **`SHA256SUMS.txt`**：文件完整性校验值（由 GitHub Actions 云端透明编译生成）。

---

## 3 步快速上手

1. **放行系统提示**：首次双击如遇 Windows SmartScreen 蓝屏提示「Windows 已保护你的电脑」，点击 **「更多信息」→「仍要运行」**；弹出管理员权限（UAC）提示点击 **「是」**。
2. **游戏设为无边框 / 窗口模式**：在《云顶之弈》视频设置中关闭独占全屏，否则桌面悬浮窗无法显示。
3. **按 `` ` `` 键查看评级**：在强化符文或装备武器库界面按下键盘左上角 **`` ` ``**（波浪键，`Esc` 下方），即可在卡片上方查看 `S / A / B / C / D` 评级（默认 3 秒自动隐藏，可在主界面自由改键与调整显示时长）。

> 详细使用指南、常见问题排查与源码安全说明请查看 [项目主页 README](https://github.com/noahacgn/hexlens#readme)。

---

### 文件校验值（SHA256）

```text
__HASHES__
```
'@

$notesContent = $notesTemplate.Replace("__SINGLE_EXE__", $singleExeName)
$notesContent = $notesContent.Replace("__ZIP_NAME__", $zipName)
$notesContent = $notesContent.Replace("__HASHES__", ($hashLines -join "`n"))

[System.IO.File]::WriteAllText((Join-Path $resolvedOutDir "release-notes.md"), $notesContent, $utf8NoBom)

Write-Output "已生成发布产物到 $OutDir :"
Get-ChildItem $OutDir -File | Select-Object Name, Length | Format-Table -AutoSize
