<p align="center">
  <img src="src-tauri/icons/icon.png" width="96" height="96" alt="刻度 TICK Logo">
</p>

<h1 align="center">刻度 TICK</h1>

<p align="center"><strong>Windows / macOS 桌面加密货币行情小窗</strong><br>随时扫一眼自选，价格到位时收到提醒。</p>

<p align="center">
  <strong>简体中文</strong> · <a href="README.en-US.md">English</a>
</p>

<p align="center">
  <a href="https://github.com/yangbuyiya/Crypto-Coin-Tool/releases/latest"><strong>下载安装包（Windows / macOS）</strong></a> ·
  <a href="#功能特性">功能</a> · <a href="#界面预览">预览</a> ·
  <a href="#性能实测">性能</a> · <a href="#快速开始">快速开始</a>
</p>

<p align="center">
  <a href="https://htmlpreview.github.io/?https://github.com/yangbuyiya/CryptoCoinTool/blob/main/docs/promo/watch.html">
    <img src="docs/promo/TICK-cover.png" width="800" alt="刻度 TICK 宣传片封面，一眼行情，洞察趋势"><br>
    <strong>▶ 观看 V2 完整宣传片</strong>
  </a> · 2 分钟 · <a href="docs/promo/TICK-120s-1080p60.mp4">MP4 文件（1080p 60 帧）</a>
</p>

## 功能特性

- **OKX 合约账户（可选）**。在小窗查看单个实盘账户的持仓、浮盈亏、普通委托和策略委托。只接受纯读取权限。[连接和清除凭据](#查看-okx-合约账户)

- **桌面看盘**。同时查看 Binance 和 OKX 的 USDT 现货最新价和 24 小时涨跌幅。支持置顶、拖动、缩放和独立调节背景不透明度。默认和紧凑预设分别为 312 × 180 和 280 × 140 逻辑像素。
- **展示模式与老板键**。在窗口设置的「显示」页切换四种形态：默认看板、低调（三行紧凑看板）、隐身条（18px 细条并排显示各币价格与涨跌短线）、痕迹（13px 单色微缩走势线）。非默认形态悬停展开完整卡片（含 48 点走势线），点击直达单币详情。隐身条与痕迹不发系统通知、任务栏只显示应用名。全局老板键（默认 Ctrl/⌘+Alt+H，可改键）一键隐藏 / 恢复小窗，隐藏时行情与提醒继续运行。托盘菜单同样可切换模式、隐藏小窗。
- **自选与任务栏（Windows）**。搜索并添加交易对，在首页长按某个币种行即可上下拖动调整顺序（也可在管理自选里拖动排序手柄或按方向键）。Windows 上第一项会显示在任务栏，隐藏标签时可悬停查看报价。最小化后全部自选继续更新，点击任务栏或托盘可恢复同一个小窗；macOS 上通过菜单栏托盘图标恢复。
- **K 线与趋势分析**。在 1 分钟到月线的 9 个周期之间切换，按需显示成交量、MACD 和中枢。趋势页对照 1 小时与 4 小时方向，止损和两档止盈都能直接设为提醒。
- **多档到价提醒**。同一交易对可设置多档买入、止盈和止损提醒。保存后的目标价不会随趋势重算而改变。每档在每次启用后仅触发一次。行情过期时保留最后报价，暂停对应交易对的提醒判定。Windows 通知点击可打开触发记录；macOS 通知点击仅激活应用。
- **应用内更新**。在窗口设置查看版本和发布说明，下载并验证签名后确认安装。Windows 由 NSIS 安装器接管升级；macOS 就地替换应用并自动重启。macOS 首次安装仍需手动下载 DMG（未经 Apple 公证），之后可在应用内直接升级。

## 界面预览

点击自选列表中的币种，打开「K 线看板」。下图显示 ETH/USDT 的 15 分钟走势。点击右侧的止损或止盈价位，可直接设置提醒。

![ETH/USDT 15 分钟 K 线看板，主图标出入场区间、止损和两档止盈，下方显示成交量与 MACD](docs/screenshots/v1/candlesticks.png)

[查看图层菜单](docs/screenshots/v1/layers.png) · [查看止损提醒编辑器](docs/screenshots/v1/alert-editor.png)

<table>
  <tr>
    <th width="50%">趋势分析 · 1 小时与 4 小时对照</th>
    <th width="50%">到价提醒 · 买入、止盈与止损</th>
  </tr>
  <tr>
    <td align="center"><img src="docs/screenshots/v1/trend.png" width="420" alt="ETH 的小时趋势与 4 小时方向，以及可设置提醒的止损和两档止盈"></td>
    <td align="center"><img src="docs/screenshots/v1/alerts.png" width="420" alt="ETH 的买入提醒已暂停，止盈和止损正在监测，保留方案周期与收盘时间"></td>
  </tr>
  <tr>
    <th>默认小窗 · 深色</th>
    <th>紧凑小窗 · 浅色</th>
  </tr>
  <tr>
    <td align="center"><img src="docs/screenshots/v1/widget-dark.png" width="374" alt="深色默认小窗显示 BTC、ETH、SOL 的现价、24 小时涨跌幅和更新时间"></td>
    <td align="center"><img src="docs/screenshots/v1/compact-light.png" width="336" alt="浅色紧凑小窗将更新时间移至标题栏，保留三行报价"></td>
  </tr>
  <tr>
    <th>管理自选 · 搜索与排序</th>
    <th>窗口设置 · 分类菜单</th>
  </tr>
  <tr>
    <td align="center"><img src="docs/screenshots/v1/watchlist.png" width="420" alt="搜索 BNB/USDT，首位的 BTC 标为任务栏展示币种"></td>
    <td align="center"><img src="docs/screenshots/v1/settings.png" width="320" alt="窗口设置首页提供通用、显示、版本更新和触发记录入口"></td>
  </tr>
</table>

以上为 Windows 版 v1.0.0 实机截图，使用公开行情快照和演示数据。图中价位仅用于说明操作。

[任务栏悬停报价示意](docs/screenshots/taskbar-preview.png) · [带图的项目介绍](docs/project-introduction.md)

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

1. 从[最新版本](https://github.com/yangbuyiya/Crypto-Coin-Tool/releases/latest)下载对应平台的安装包：Windows x64 的 `*-setup.exe`，或 macOS 的 `.dmg`（Apple Silicon 与 Intel Mac 各一份）。
2. macOS 首次安装：DMG 未经 Apple 公证，按住 Control 点按应用图标选「打开」，或在终端执行 `xattr -cr "/Applications/Crypto Coin Tool.app"` 后再打开。之后的版本可在应用内直接更新。
3. 点击顶部自选入口或按 `/` 添加币种。拖动排序手柄可更换任务栏（Windows）显示的币种，按方向键也能排序。
4. 点击行情行或铃铛设置提醒。点右上角「×」收起小窗，后台继续看盘和提醒。要结束后台监测，在设置或托盘菜单选择退出。

已安装 `0.1.0` 的用户先手动覆盖安装一次，后续可在「窗口设置 → 版本更新」下载更高版本。

### 选择行情来源

在「窗口设置 → 通用 → 默认行情来源」中选择 Binance 或 OKX。初次使用和旧配置默认选中 Binance。按 `/` 打开「管理自选」，也可以在搜索框旁临时切换交易所。下次打开时会恢复默认来源。

例如，已有币安 BTC/USDT 时，选择 OKX，搜索 `BTC` 并添加，即可在同一小窗对照两家报价。切换默认来源不会迁移已有自选或提醒。每条自选的 K 线、趋势和现货提醒使用它自己的交易所数据。某一来源断流时会尝试获取该交易所的快照，过期报价暂停触发提醒。

现货和永续行情使用公开接口，无需 API Key。切换现货来源不影响单独连接的 OKX 账户。

### 设置永续止盈止损提醒

在币安或 OKX 的 USDT 自选中打开「到价提醒」，新增或编辑「止盈价」或「止损价」，将交易市场切到「OKX 永续」，再选持仓方向和目标价。以 BTC 为例，监测的是 `BTC-USDT-SWAP`，默认看标记价，也能切换为合约最新价。买入价只看现货。

| 持仓方向 | 止盈条件 | 止损条件 |
| --- | --- | --- |
| 做多 | 所选价格 ≥ 目标价 | 所选价格 ≤ 目标价 |
| 做空 | 所选价格 ≤ 目标价 | 所选价格 ≥ 目标价 |

已有提醒继续看原来的现货价。趋势方案保留原方向，切到永续前请核对目标价。永续提醒不画在现货 K 线上。规则列表、通知和触发记录会标明价格来源。所选行情不可用时暂停判断，其他来源的价格不会代替它。保存或启用时若已达到目标，需再次确认。

提醒只在 TICK 运行期间生效，不会跟随账户自动开仓或平仓，也不会在交易所创建止盈止损单。首次保存永续提醒会升级配置格式，已有的第 3 版配置会在同目录保留 `settings.v3.bak` 备份。

### 查看 OKX 合约账户

1. 在 OKX 为当前实盘账户单独创建一个**仅勾选「读取」**的 API Key。同时具有交易、提现或无法确认的权限都会被拒绝。不要把密钥发给他人或填入配置文件。
2. 点标题栏「OKX 账户」，或打开「窗口设置 → 通用 → OKX 账户」。按 [OKX 注册站点](https://www.okx.com/docs-v5/zh/#overview)选择全球站、美澳站或欧洲站。对应 API 域名为 `openapi.okx.com`、`us.okx.com`、`eea.okx.com`，不会自动换站重试。产品范围以账户所在站点为准。
3. 在本机输入 API Key、Secret Key 和创建密钥时的 Passphrase，点击「验证并连接」。签名仅用于登录 OKX 推送频道和读取账户配置、持仓、未完成普通委托及策略委托，必要时用公开接口校时。不支持下单、改单、撤单、平仓、转账和提现。

**持仓**逐笔显示永续和交割合约，张数和浮盈亏随每笔仓位显示，币种不同的金额不合计。**当前委托**包含部分成交的挂单及其附带计划。**策略委托**覆盖单向和双向止盈止损、计划委托、移动止盈止损，未包含网格、冰山或其他机器人订单。

委托详情按交易所返回的买卖方向和仓位信息显示开多、平多、开空或平空。止盈止损保留委托实际使用的标记价、最新价或指数价。净仓方向不明确时保留原始条件，避免误标比较符。

可见页通过 WebSocket 接收持仓和委托变化，定期用完整快照核对，也可以手动刷新。在两次持仓推送之间，使用 OKX 合约标记价估算浮盈亏，以「≈」或「按标记价估算」标出。缺少合约参数时保留交易所给出的盈亏。价格更新频率和收益口径可能与手机不同。

推送中断时自动重连，暂用约 5 秒一次的快照。查询不完整或 15 秒没有有效更新或心跳时，旧结果标为「非最新」，首页隐藏金额。订单消失不能证明成交，请在 OKX 核实。最小化或老板键隐藏后收起明细并停止账户刷新。

**常驻显示**在「窗口设置 → 显示 → 小窗显示持仓与浮盈亏」开启。默认关闭，关掉仍可点账户图标查看明细。开启后用左右箭头切换仓位，点摘要查看对应明细。

**防截图保护**在「窗口设置 → 显示」中单独设置，默认关闭，重启后保留。开启后，显示 OKX 账户面板或首页持仓时，应用会请求系统将整个小窗排除在截图和录屏之外。关闭后可以正常截图，任务栏缩略图仍隐藏账户信息。保护效果取决于系统和截图工具。

首页自选在币名和现货价格之间显示该币种的 OKX 合约浮盈亏，多头在上，空头在下，空仓时留空。优先放在 OKX 行，只有币安自选时标出 OKX。同方向、同结算币种的金额合计，不同币种只显示币种数。悬停查看逐笔明细和币种。隐蔽模式和悬停卡片不展示账户信息。共享屏幕前请关闭常驻显示并收起面板。

**记住与清除**默认仅本次运行有效，重启后即使摘要已开启也需重新连接。勾选「在本机记住」后，验证通过才写入 Windows 凭据管理器或 macOS 钥匙串。重启后首次查看时会重新验权。保存失败时仅本次有效。更换账户、卸载或回退旧版本前，在「管理连接」点「断开并忘记」。这只清除本机记录，吊销密钥需在 OKX 操作。

若删除失败，解锁系统凭据库后点「重试删除本机凭据」。也可以打开 Windows 的「凭据管理器 → Windows 凭据 → 普通凭据」或 macOS 的「钥匙串访问」，按本机应用数据目录 `okx-account/okx-vault.json` 中的随机 `id` 匹配 `com.cryptocointool.desktop.okx.<id>`，只删除对应的条目，再回应用重试。该文件只记录标识和恢复状态。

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

macOS（需 Xcode Command Line Tools：`xcode-select --install`）：

```bash
npm ci
npm run build -- --target aarch64-apple-darwin --bundles dmg   # Apple Silicon
npm run build -- --target x86_64-apple-darwin --bundles dmg    # Intel Mac
```

DMG 输出在 `src-tauri/target/<target>/release/bundle/dmg/`。打 `v*` 标签或手动分派会触发 [macOS 构建工作流](.github/workflows/macos-release.yml)，把两个架构的 DMG 挂到同一发行页。

双击项目根目录的 [build-exe.cmd](build-exe.cmd)，或运行 `npm run build:exe`，即可按锁文件安装依赖并生成 Windows x64 Release。构建日志会显示两个 EXE 的完整路径。以下路径相对于默认输出目录 `src-tauri/target/x86_64-pc-windows-msvc/release/`。

- `crypto-coin-tool.exe` 可直接运行。
- `bundle/nsis/Crypto Coin Tool_<版本>_x64-setup.exe` 用于安装和分发。要从 Windows 通知点击返回触发记录，请使用安装版。

```powershell
cargo test --manifest-path src-tauri/Cargo.toml --features custom-protocol
cargo test --manifest-path src-tauri/Cargo.toml --features custom-protocol live_catalog_snapshot_and_subscription -- --ignored
cargo test --manifest-path src-tauri/Cargo.toml --features custom-protocol live_okx -- --ignored
```

第一条运行离线回归，后两条分别检查 Binance 和 OKX 公开接口。运行 `npm run test:trend` 可验证前端行情状态、趋势和 K 线。Windows 上还可以用 `node scripts/desktop/dual-exchange.mjs <调试版exe路径>` 验证双交易所自选、提醒隔离和重启恢复。请使用启用 `custom-protocol` 的调试构建，测试使用临时配置和模拟报价。

运行 `node scripts/desktop/perpetual-alerts.mjs <调试版exe路径>` 可验证永续提醒的多空切换、价格来源隔离和二次确认。`node scripts/desktop/account.mjs <调试版exe路径>` 使用模拟账户检查四种开平仓动作及其止盈止损展示。

## K 线看板（Windows）

移动鼠标，在[悬浮卡](docs/chart-hover.md)中对照指针价、附近的支撑或压力价、当根行情和量价分布。按 H 展开明细，可在「图层」关闭卡片。

切到 OKX 永续最新价或标记价，进入「指标 → 合约」，可分别打开[实时爆仓、多空爆仓分布、持仓量、多空人数比、资金费率和清算热力图](docs/chart-derivatives.md)。六项默认关闭，无需 API Key。爆仓只统计收到的公开样本。[热力图](docs/chart-heatmap.md)按公开持仓量和标记价在本机估算，强度仅在同一时间列内可比。

在「指标」里可以分别开启**自动水平线、动态撑压线、撑压区域、趋势撑压线**，调整参数或单项重置。另有昨日枢轴位、超级趋势、MA、EMA、布林带、RSI、KDJ、ATR、VWAP 和 VPVR。原 MACD 与成交量的开关联动。详见[指标参数](docs/chart-math.md)和[操作与收盘提醒](docs/chart-indicators.md)。

初次使用可以从工具栏右侧的「看图指南」进入，按名称或用途搜索。每个指标旁的问号都能直接打开对应的图解、示例和调参说明。

从 Binance 或 OKX 自选均可切换到对应的 OKX USDT 永续标记价或最新价。标记价没有成交量。参阅[行情来源](docs/chart-market.md)、[斐波那契回撤](docs/chart-fibonacci.md)和[只读账户图层](docs/chart-account.md)。

点自选行情行，选择「K 线看板」。同一个窗口展开为 800 × 560，点「返回行情」恢复小窗。看板内切换自选不会改变任务栏首项。滚轮按指针位置缩放，拖动查看历史，双击图表空白处或点「回到最新」恢复跟随。成交量和 MACD 可以分别折叠。移到某根蜡烛上可对照开高低收、成交量和指标值。

默认打开 1 小时，可切换 1、5、15、30 分钟，1、4 小时，日线、周线和月线。时间按 UTC 显示。周线从周一开始，背景取截至周线收盘时已经结束的自然月。月线没有更大周期。盘中蜡烛标记为「形成中」，方案和 MACD 只使用已确认收盘的数据。

做多和做空一次显示一个方向。虚线是参考价，点止损或任一止盈可改价并保存为固定提醒。入场带只展示条件。带铃铛的实线对应监测中的固定提醒，点击可编辑，同价时按编号选择。方案重算不会修改已保存的目标。回看历史时隐藏当前方案与提醒线，数据过期时暂停从图表新建方案提醒。

点击「专注」在原窗口最大化。Esc 先关闭图层菜单或编辑器，再还原进入专注前的看板，最后返回小窗。拖到最早一根会加载更早数据，失败可原地重试。历史缓冲最多 2,400 根，点「回到最新」可直接跳回最新的 800 根样本。打开「图层 → 历史信号 · 分型」后，悬停三角标记所在的蜡烛，可分别查看极值时刻和确认收盘时刻。历史信号默认关闭，只用于回看，不触发提醒。

「图层」默认显示笔和中枢，线段默认关闭。蓝色虚框标注笔中枢，橙色实框标注线段中枢。切换结构、方案和副图只重绘图表，偏好在所有币种间共享并保存到本机。

配置升级到版本 3。首次写入前会在 `settings.json` 同目录备份原文件为 `settings.v1.bak` 或 `settings.v2.bak`，重名则追加编号。备份失败会停止写入。回退时先完全退出，另存版本 3 的文件，再将匹配旧版的备份复制为 `settings.json` 后启动旧版。回退只包含备份时已有的规则与记录。

最小化或打开编辑器后，看板停止专用订阅和绘制。后台报价与已保存提醒继续运行，仅有效实时报价可触发提醒。退出程序后停止监测。

## 单币趋势

点击自选币种行或顶栏铃铛，在同一窗口切换到「趋势分析」。页面显示所选交易所已收盘的 1 小时判断、同源 4 小时背景及 UTC 收盘时间。方向待明时显示支撑和阻力，点「返回行情」回到原尺寸。

方案里的止损和两档止盈旁有「设提醒」。例如做多方案的止损显示 3,000，点「设提醒」后编辑器已带入做多止损、触发方向 ≤ 和目标价 3,000，可以改价或取消。保存后这一档按你确认的价格独立监测：即使下一小时趋势重算给出 2,980，原档位仍按 3,000 触发，重新打开趋势页也不会多出一条规则。做多止损和做空止盈在价格 ≤ 目标时触发，做多止盈和做空止损在价格 ≥ 目标时触发。
