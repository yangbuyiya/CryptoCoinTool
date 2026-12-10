# Proposal

## Why

刻度 TICK 的 Windows 安装版目前需要用户自行获取新版安装包。在设置中加入版本更新后，用户可以看到更新内容，在应用内下载并确认安装。

## What Changes

- 在现有设置窗口提供当前版本、手动「检查更新」、新版说明和下载进度。启动后可异步检查一次，通过设置内提示告知有新版。
- 使用签名的 Windows x64 NSIS 安装包更新。下载和安装由用户确认，安装及重新打开期间会短暂停止看盘和提醒。
- 在刻度 TICK 自己的 GitHub Releases 发布安装包、签名和 `latest.json`，提供手动下载入口，并支持维护方配置自己的 HTTPS 备用源。

## Capabilities

### New Capabilities

- `windows-app-updater` 提供版本检查、下载和签名验证、覆盖安装与发布。

### Modified Capabilities

无。

## Impact

涉及 Rust Tauri 启动与命令、设置面板、Windows NSIS 安装包和 GitHub Actions 发布。旧版用户手动覆盖安装首个支持更新的版本，后续版本可在应用内更新。覆盖安装须继承现有自选、提醒规则、触发历史和窗口偏好。
