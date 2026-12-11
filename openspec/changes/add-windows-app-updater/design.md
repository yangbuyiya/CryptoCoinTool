# Design

## Context

- Windows 正式版 `0.1.2` 已通过签名安装包发布。客户端启动后异步检查新版，发现新版时标记设置入口。设置页的下载、安装和确认是独立操作。[更新界面](../../../ui/updates.js) · [Rust 更新实现](../../../src-tauri/src/updates.rs)

## Decisions

1. **行情小窗与设置共享更新状态。** 首屏启动后的静默检查复用现有逻辑。发现新版时在小窗显示紧凑提示，展示版本变化、重启提示和「更新并重启」。发布说明按需展开并以纯文本显示。「稍后」收起本次运行中该版本的小窗提示，设置里仍能立即更新。两个入口都能看到同一次更新的进度与失败原因，未知总大小时显示已下载大小。
2. **一次授权绑定当前候选版本。** 由 Rust 将下载、验签、保存窗口偏好和安装交接串为一次操作。收到请求时检查该候选是否仍可用，并在下载开始前阻止并行操作。下载失败或验签失败时回到可重试状态。若安装器启动失败，可在当前会话内重用已经验签的同版安装包。窗口设置与托盘切换只改变进度的显示位置，Rust 继续执行已经发起的操作。继续复用 Tauri Updater、现有进度事件、NSIS `passive` 模式及单实例恢复。正式更新使用 HTTPS、内置的项目公钥和已签名的版本元数据。发布私钥由维护者和 CI Secrets 管理。[Tauri Updater](https://v2.tauri.app/plugin/updater/)
3. **使用项目自己的发布源。** GitHub 主渠道为 `https://github.com/yangbuyiya/Crypto-Coin-Tool/releases/latest/download/latest.json`，正式版使用 SemVer，清单以 Windows x64 NSIS 安装包为目标。首版默认使用 GitHub。项目有自有 R2 或 HTTPS 镜像后，可将其放在首选位置，GitHub 保留为第二个入口。镜像托管同一份已签名安装包，镜像清单使用镜像的版本化安装包地址。先上传版本化资产，再更新该源的稳定清单。清单故障与安装包传输故障各有回退策略。后者应显式对另一个来源重新检查并绑定同一版本、平台和签名，插件的清单地址列表自身只负责清单检查。签名失败立即结束当前尝试并报告。
4. **正式版由 Windows 发布流水线产出。** 校验 Git 标签、Tauri、Cargo 和 npm 版本一致。沿用 NSIS 安装目标与应用标识 `com.cryptocointool.desktop`，用 Tauri 的 GitHub Action 或等效发布步骤附上 NSIS `.exe`、对应的 `.sig` 与 `latest.json`。先在草稿 Release 校验产物齐全和清单一致，发布后从客户端使用的公开 URL 复查。保留项目 Releases 页面手动下载入口。镜像由维护者配置时启用，发布质量检查同时核对两份清单引用同一签名。[CLI-Manager 发布流程](https://github.com/yangbuyiya/CLI-Manager/blob/master/.github/workflows/release.yml)

5. **遵循 Windows 手动代理设置。** 为 Tauri Updater 启用 `system-proxy`，用于更新清单和安装包请求。项目配置自有 R2 镜像时，和 CLI-Manager 一样优先使用镜像，遇到连接问题再尝试 GitHub Releases。

## Migration Plan

1. 从已经发布的客户端升级到带一键交互的版本时，操作由旧客户端决定。用户可以完成旧版已有的确认流程，也可以用 Windows 安装包覆盖安装。
2. 使用隔离身份、测试签名及两个递增版本，从带一键交互的较低版本演练完整更新。核对自选、提醒、历史、窗口偏好和安装后单实例恢复。
3. 发布产物有异常时暂停提供有问题的新版，随后以更高版本号发布签名修正版。
