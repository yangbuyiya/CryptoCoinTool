# Design

## Context

- 刻度 TICK 当前的 Tauri 2 安装包版本为 `0.1.0`，目标为 Windows NSIS。客户端没有注册 updater，GitHub Releases 当前为空。[本项目的正式发布页](https://github.com/yangbuyiya/Crypto-Coin-Tool/releases)
- 本地参考项目 `trend-workbench` 在 `docs/tauri-desktop-roadmap.md` 将自动更新留在桌面首版之后。其 Tauri 壳和旧打包入口未发现应用版本检查或更新包安装链路。
- CLI-Manager 已实现「检查 → 下载并显示进度 → 确认安装并重启」。它配置 R2 兼容镜像优先，GitHub Releases 兜底。CI 为 R2 副本改写清单中的安装包 URL，原 GitHub 清单继续指向 GitHub。用户发来的 fork 使用上游 `dark-hxx/CLI-Manager` 的正式发布。此处参考其流程，使用刻度 TICK 自己的发布资产和签名密钥。[客户端更新流程](https://github.com/yangbuyiya/CLI-Manager/blob/master/src/features/settings/api/updateStore.ts) · [发布配置](https://github.com/yangbuyiya/CLI-Manager/blob/master/src-tauri/tauri.conf.json) · [镜像清单生成](https://github.com/yangbuyiya/CLI-Manager/blob/master/.github/scripts/prepare-r2-release.mjs)

## Decisions

1. **交互复用现有设置窗口。** 在设置中加「版本更新」，显示当前版本、发布时间（有值时）、更新说明、检查与重试。首屏就绪后每次启动静默检查一次，新版只在设置入口或设置内提示。用户点「下载更新」才传输安装包，验签完成后再确认「安装并重启」。确认提示说明安装期间行情及到价提醒会短暂停止。发布说明以文本安全呈现，未知总大小时显示已下载大小。关闭面板后，同一次运行仍能回到下载进度或待安装状态。
2. **沿用 Tauri 官方 Windows 更新及验签。** 用 Rust 接入 Tauri Updater，通过现有 Tauri IPC 报告状态和进度，复用原生 NSIS 包与 `passive` 安装模式。Rust 持有当前候选及已验证的安装包，下载与安装串行，失败后释放准备状态并允许重试。生产端仅使用 HTTPS，应用内置本项目签名公钥。发布私钥只交给维护者管理和 CI Secrets。Windows 安装和重启使用插件与 NSIS 的交接路径，在调用安装前完成状态持久化，实测单实例恢复。开发包照常可本地构建，开启正式签名由发布配置控制。[Tauri Updater](https://v2.tauri.app/plugin/updater/)
3. **使用项目自己的发布源。** GitHub 主渠道为 `https://github.com/yangbuyiya/Crypto-Coin-Tool/releases/latest/download/latest.json`，正式版使用 SemVer，清单以 Windows x64 NSIS 安装包为目标。首版默认使用 GitHub。项目有自有 R2 或 HTTPS 镜像后，可将其放在首选位置，GitHub 保留为第二个入口。镜像托管同一份已签名安装包，镜像清单使用镜像的版本化安装包地址。先上传版本化资产，再更新该源的稳定清单。清单故障与安装包传输故障各有回退策略。后者应显式对另一个来源重新检查并绑定同一版本、平台和签名，插件的清单地址列表自身只负责清单检查。签名失败立即结束当前尝试并报告。
4. **正式版由 Windows 发布流水线产出。** 校验 Git 标签、Tauri、Cargo 和 npm 版本一致。沿用 NSIS 安装目标与应用标识 `com.cryptocointool.desktop`，用 Tauri 的 GitHub Action 或等效发布步骤附上 NSIS `.exe`、对应的 `.sig` 与 `latest.json`。先在草稿 Release 校验产物齐全和清单一致，发布后从客户端使用的公开 URL 复查。保留项目 Releases 页面手动下载入口。镜像由维护者配置时启用，发布质量检查同时核对两份清单引用同一签名。[CLI-Manager 发布流程](https://github.com/yangbuyiya/CLI-Manager/blob/master/.github/workflows/release.yml)

5. **遵循 Windows 手动代理设置。** 为 Tauri Updater 启用 `system-proxy`，用于更新清单和安装包请求。项目配置自有 R2 镜像时，和 CLI-Manager 一样优先使用镜像，遇到连接问题再尝试 GitHub Releases。

## Migration Plan

1. 用户从现有 `0.1.0` 手动覆盖安装第一个带 updater 的版本。安装前后比对自选顺序、提醒规则及状态、历史记录、窗体参数，复查托盘、任务栏恢复和通知链接。
2. 用隔离身份、测试签名及两个递增版本演练应用内更新。正式发布前由维护方配置项目签名密钥。首次正式发布后，应用内升级链路在下一版开放时用正式资产复核。
3. 发布产物有异常时暂停提供有问题的新版，随后以更高版本号发布签名修正版。
