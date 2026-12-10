# 刻度 TICK

Windows 轻量级加密货币桌面小窗。自选列表使用 Binance 的 USDT 现货行情，支持多档买入价和预计止盈价提醒。Rust 负责行情和提醒，Tauri 负责显示和系统通知。

## 使用

- 点击顶栏自选数量或按 `/` 搜索 Binance USDT 现货交易对。拖动管理列表左侧手柄排序，首位用于任务栏报价。聚焦手柄后也可用方向键调整。
- 默认小窗为 312 × 180，紧凑小窗为 280 × 140。两种尺寸均可查看三行报价，滚动可查看其余自选。
- 点击行情行或顶栏铃铛可进入到价提醒。窗口设置可查看触发记录。每档每次启用后触发一次。
- 拖动顶栏移动，拖动边缘缩放。图钉切换置顶，设置可调节背景不透明度。窗口位置、尺寸和偏好自动保存。点击行情顶栏「×」收起，后台继续更新报价并判定提醒。设置中可退出应用。
- 移出自选会暂停该交易对的全部提醒，配置和记录会保留。重新加入后可手动启用规则。
- 在窗口设置的「版本更新」中检查、下载新版。下载时继续看盘，确认安装后应用会短暂停止并自动重开。已安装 0.1.0 的用户从 [GitHub Releases](https://github.com/yangbuyiya/Crypto-Coin-Tool/releases) 手动覆盖安装一次，后续可在设置中升级。

## 本地构建

在 Windows 安装 Rust、Node.js 和 Tauri 构建依赖。[Tauri 构建环境](https://v2.tauri.app/start/prerequisites/)

```sh
npm ci
npm run dev
npm run build
```

NSIS 安装程序输出到 `src-tauri/target/release/bundle/nsis/`。系统通知应使用安装后的应用验证。

## 发布 Windows 更新

在干净的 `main` 分支运行 `npm run release`。脚本默认将版本从 `0.1.1` 升到 `0.1.2`，同步 npm、Cargo、Tauri 的版本与锁文件，根据上一个标签后的提交生成 `release-notes/v0.1.2.md`，再一次推送发版提交和标签。GitHub Actions 会读取该说明，签名打包并发布到 Releases。

运行 `npm run release -- --dry-run` 可预览新版本和发布说明。需要增加次版本或主版本时，分别运行 `npm run release -- minor` 或 `npm run release -- major`。如果提交和标签已经生成但推送失败，修复网络后再次运行 `npm run release` 会续推该版本。

开发阶段需要重发已有版本时，运行 `npm run release -- --republish v0.1.1`。脚本将当前代码的版本文件和发布说明同步到指定版本，重建本地与远端的同名标签。标签推送会触发 Action，为同一条 GitHub Release 更新安装包、签名、清单和说明。重发较早版本时，最新更新入口继续提供较高版本。可追加 `--dry-run` 预览。推送失败后，重复同一条命令可续推。

应用内更新只提示更高版本。已经安装同一版本的用户可从 Releases 下载重发的安装包并覆盖安装。

在 GitHub 的 **Actions → Windows Build and Release** 手动运行，留空 `release_tag` 可下载 `tick-windows-x64-test` 中的 NSIS 测试包。若标签构建在公开前失败，可从默认分支手动传入现有 `release_tag`，用标签对应的应用源码继续发布。

在项目仓库配置 GitHub Actions 变量 `TICK_UPDATER_PUBLIC_KEY`，值为 Tauri signer 生成的公钥。将配对私钥存入 Secret `TAURI_SIGNING_PRIVATE_KEY`。密钥有密码时同时配置 `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`。保管现有私钥，使已经安装的版本可以验证后续更新。

工作流生成 Windows x64 NSIS 安装包、签名和 `latest.json`，核对草稿资产后发布。维护者也可在本地注入签名环境变量并运行 `node scripts/build-windows-release.mjs v0.1.2 release-notes/v0.1.2.md` 产出发布附件。

有自己的 HTTPS 镜像时，可配置 `TICK_UPDATER_MIRROR_ORIGIN`（只填源站地址）。构建会为该镜像生成同一份签名的安装包和单独的清单，GitHub Actions 将它们保存为 `tick-windows-mirror` 附件。将附件按目录发布到镜像，先上传 `Crypto-Coin-Tool/releases/<标签>/` 的安装包和签名，确认可下载后再更新 `Crypto-Coin-Tool/releases/latest/latest.json`。客户端优先查镜像，GitHub Releases 提供备用下载。

## 测试

```sh
cargo test --manifest-path src-tauri/Cargo.toml --features custom-protocol
cargo test --manifest-path src-tauri/Cargo.toml --features custom-protocol live_catalog_snapshot_and_subscription -- --ignored
```

第一条命令运行离线回归。第二条命令访问公共行情，验证现货目录、实时订阅和断流后的快照回退。

[查看桌面验收记录](docs/verification.md)
