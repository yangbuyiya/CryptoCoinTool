<p align="center">
  <img src="src-tauri/icons/icon.png" width="96" height="96" alt="刻度 TICK Logo">
</p>

<h1 align="center">刻度 TICK</h1>

<p align="center"><strong>Windows 桌面加密货币行情小窗</strong><br>随时扫一眼自选，价格到位时收到提醒。</p>

<p align="center">
  <strong>简体中文</strong> · <a href="README.en-US.md">English</a>
</p>

<p align="center">
  <a href="https://github.com/yangbuyiya/Crypto-Coin-Tool/releases/latest"><strong>下载 Windows x64 安装包</strong></a> ·
  <a href="#功能特性">功能</a> · <a href="#界面预览">预览</a> ·
  <a href="#性能实测">性能</a> · <a href="#快速开始">快速开始</a>
</p>

## 功能特性

- **桌面看盘**。实时查看 Binance USDT 现货的最新价和 24 小时涨跌幅。支持置顶、拖动、缩放和独立调节背景不透明度。默认和紧凑预设分别为 312 × 180 和 280 × 140 逻辑像素。
- **自选与任务栏**。搜索并添加交易对，拖动排序。第一项会显示在 Windows 任务栏，隐藏标签时可悬停查看报价。最小化后全部自选继续更新，点击任务栏或托盘可恢复同一个小窗。
- **多档到价提醒**。同一交易对可设置多个买入价和止盈价。每档在每次启用后仅触发一次，Windows 通知可打开触发记录。行情过期时保留最后报价，暂停对应交易对的提醒判定。
- **应用内更新**。在窗口设置查看版本和发布说明，下载并验证签名后确认安装。

## 界面预览

<table>
  <tr>
    <th width="50%">紧凑看盘</th>
    <th width="50%">任务栏悬停报价</th>
  </tr>
  <tr>
    <td align="center"><img src="docs/screenshots/compact-preview.png" width="420" alt="紧凑行情小窗显示 BTC、SHIB、ETH 的最新价和 24 小时涨跌幅"></td>
    <td align="center"><img src="docs/screenshots/taskbar-preview.png" width="420" alt="任务栏悬停预览显示 BTC 的最新价、涨跌幅和更新时间"></td>
  </tr>
  <tr>
    <th>管理自选</th>
    <th>多档到价提醒</th>
  </tr>
  <tr>
    <td align="center"><img src="docs/screenshots/watchlist-preview.png" width="420" alt="交易对搜索和自选排序面板"></td>
    <td align="center"><img src="docs/screenshots/price-alerts-preview.png" width="420" alt="ETH 的买入价和止盈价提醒档位及其状态"></td>
  </tr>
</table>

以上界面预览使用示例行情。[默认小窗实机截图](docs/screenshots/tick-default.png) · [紧凑小窗实机截图](docs/screenshots/tick-compact.png)

[阅读带图的项目介绍](docs/project-introduction.md)

## 性能实测

刻度 TICK 使用 Rust 和 Tauri 2，界面由 Windows WebView2 渲染。

| 指标 | Windows 11 x64 样本 |
| --- | --- |
| `v0.1.1` NSIS 安装包 | 2.90 MiB |
| 首个 WebView 文档就绪 | 646–684 ms |
| BTC、ETH、SOL 首份实时报价到齐 | 782–1,076 ms |
| 预热后最小化的平均 CPU | 单个逻辑核的 0.54%–1.08% |
| 同期应用和 WebView2 进程组私有工作集 | 118.9–124.5 MiB |

启动和报价耗时各取三次测量。CPU 和工作集取同一台机器预热后最小化的三个约 14.5 秒区间。实际耗时和占用会随设备、网络和 WebView2 状态变化。[验收记录与测量细节](docs/verification.md)

## 快速开始

1. 下载并运行 Windows x64 的 `*-setup.exe`。[下载最新版本](https://github.com/yangbuyiya/Crypto-Coin-Tool/releases/latest)
2. 点击顶部自选入口或按 `/` 添加币种。拖动排序手柄可更换任务栏显示的币种，按方向键也能排序。
3. 点击行情行或铃铛设置提醒。点右上角「×」收起小窗，后台继续看盘和提醒。要结束后台监测，在设置或托盘菜单选择退出。

已安装 `0.1.0` 的用户先手动覆盖安装一次，后续可在「窗口设置 → 版本更新」下载更高版本。

## 致谢

感谢 LINUX DO 社区为开发者提供分享项目、交流经验的空间。[LINUX DO 社区](https://linux.do/)

## 本地开发

在 Windows 安装 Rust、Node.js 和 Tauri 构建依赖。[Tauri 构建环境](https://v2.tauri.app/start/prerequisites/)

```powershell
npm ci
npm run dev
npm run build
```

`npm run build` 默认将安装包写入 `src-tauri/target/release/bundle/nsis/`。

双击项目根目录的 [build-exe.cmd](build-exe.cmd)，或运行 `npm run build:exe`，即可按锁文件安装依赖并生成 Windows x64 Release。构建日志会显示两个 EXE 的完整路径。以下路径相对于默认输出目录 `src-tauri/target/x86_64-pc-windows-msvc/release/`。

- `crypto-coin-tool.exe` 可直接运行。
- `bundle/nsis/Crypto Coin Tool_<版本>_x64-setup.exe` 用于安装和分发。要从 Windows 通知点击返回触发记录，请使用安装版。

```powershell
cargo test --manifest-path src-tauri/Cargo.toml --features custom-protocol
cargo test --manifest-path src-tauri/Cargo.toml --features custom-protocol live_catalog_snapshot_and_subscription -- --ignored
```

第一条运行离线回归，第二条使用 Binance 公共行情检查现货目录、实时订阅及断流后的快照回退。

## 单币趋势

点击自选币种行或顶栏铃铛，在同一窗口切换到「趋势分析」。页面显示 Binance 已收盘的 1 小时判断、同源 4 小时背景及 UTC 收盘时间。方向待明时显示支撑和阻力，点「返回行情」回到原尺寸。

方案里的止损和两档止盈旁有「设提醒」。例如做多方案的止损显示 3,000，点「设提醒」后编辑器已带入做多止损、触发方向 ≤ 和目标价 3,000，可以改价或取消。保存后这一档按你确认的价格独立监测：即使下一小时趋势重算给出 2,980，原档位仍按 3,000 触发，重新打开趋势页也不会多出一条规则。做多止损和做空止盈在价格 ≤ 目标时触发，做多止盈和做空止损在价格 ≥ 目标时触发。
