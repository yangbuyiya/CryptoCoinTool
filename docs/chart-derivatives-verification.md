# OKX 合约工具和悬浮卡验收

2026-12-18，Windows、WebView2、Rust debug + custom-protocol。桌面程序使用单独的标识 `com.cryptocointool.chartderivativesqa`、临时设置和本地 demo 行情。测试账户为模拟数据，未使用真实密钥，未执行交易。真实公开网络检查与桌面回放分开进行。

## 结果

- `npm run test:trend` 通过 133 项。包括指针坐标、支撑和压力命中、成交量单位、分布边界、同毫秒事件、时间归属、历史回看、显示过滤、热图双侧峰值、损坏文件隔离、保存重试及错误退避。
- `cargo test --locked --manifest-path src-tauri/Cargo.toml` 默认套件中库通过 74 项，应用通过 92 项，15 项按定义跳过。模型有 10 项测试，包含 48 小时回看、缺口、触及、并列、完整与增量回放等。
- `node scripts/check-okx-derivatives.mjs` 单独运行上述跳过项中的两项公开数据测试。实测 BTC 永续各 1,153 条已完成的 OI 和标记价，跨页人数比 101 条、费率实值 10 期和两类快照。公开爆仓订阅成功，曾收到 CP 合约推送，未观测到 BTC 爆仓。BTC 的方向、报告价、聚合和去重使用离线样本校验。[数据契约与时间口径](chart-derivatives-api.md)
- `openspec validate add-okx-public-derivatives-heatmap --strict` 通过。旧设置、旧指标参数、原自选和账户数据没有新增迁移步骤。

## Windows 桌面验证

从仓库根目录运行 `node scripts/desktop/<脚本名>.mjs <隔离程序>`。窗口脚本要求可执行文件名为 `tick-chart-qa.exe`。通知脚本的 `TICK_CHART_ID` 需与隔离应用标识相同。设置 `TICK_CHART_SHOTS` 可保存截图。合约脚本还可接收第三个参数，指向本次开发前使用相同隔离标识生成的可执行程序。

| 脚本 | 实测项目 |
| --- | --- |
| chart-hover | 普通窗口与浅色专注窗口、四角避让、垂直读价、撑压、H 展开、VPVR、标记价无量、拖动、滚轮、双击、回撤、价签和重启开关。密集移动按帧合并，未触发历史查询、分析或估算计算。 |
| chart-derivatives | 800 × 560 下原四组顺序和键盘焦点、热图独立开启、六项全开、曲线与详情切换、切合约、九周期、双价格来源、历史截止、VPVR 共存、最小化和重启。根据画布实际着色像素移动指针，连续两次 H 打开快照，Esc 后焦点回到图表。 |
| chart-indicators、chart-fibonacci、chart-layers | 四种撑压、主副图、单项重置、提醒参数冻结、回撤和偏好重启。 |
| chart-check、chart-window、chart-history、chart-load | 原看板、跨屏缩放、专注与窗口还原、实时 800 根、六次加载历史仍限 2,400 根、反复切换。 |
| dual-exchange、account、chart-alerts、perpetual-alerts | 同名币种隔离、模拟持仓与委托、断线恢复、Windows 截图保护开关、首页多空、固定价与永续双向提醒。 |
| chart-lifecycle、chart-origins | 隐藏时图表请求、分析、重绘和定时工作均为零。恢复后补齐一次。Windows 通知送达，点击带来源的记录能定位到历史。 |

**故障与回退**。假时钟注入网络中断、限流和服务端等待时间，逐项校验只有依赖项重试，手动重试同样遵守等待时间。模拟乱序和旧参数返回时旧结果不能覆盖当前视图。桌面脚本用模拟断流检查原看板恢复，切换 ETH 和 BTC 检查详情归属。六项开启后正常退出，用原程序读取同一临时配置，原 VPVR 设置可用，旧版无合约工具栏，新文件内容逐字节保持不变。

## 负载对照

各模式预热 4 次后，对 20 次同步看板重置和布局取中位数。堆为 WebView2 主 JavaScript 上下文强制 GC 后用量，不含 Rust、GPU 和其他 WebView2 进程。前两行为现货对照，后三行为同一永续会话，启用精确调用计数。单次结果受调度、机器负载和采样开销影响，不代表性能承诺。

| 场景 | 同步重绘中位数 | JS 堆 | 监听器 | 新增公开查询 / 推送订阅 / 模型计算 |
| --- | ---: | ---: | ---: | --- |
| 改动前现货，指标关闭 | 2.0 ms | 2.11 MiB | 191 | 0 / 0 / 0 |
| 改动后现货，指标关闭 | 1.0 ms | 2.22 MiB | 198 | 0 / 0 / 0 |
| 永续，六项关闭 | 1.1 ms | 2.56 MiB | 195 | 0 / 0 / 0 |
| 永续，只开热图 | 3.7 ms | 3.67 MiB | 195 | 2 / 0 / 1 |
| 永续，在热图上打开全部 | 3.3 ms | 3.73 MiB | 195 | 再增加 4 / 1 / 0 |

查询统计为从页面发起的公开数据任务，包含本地 demo 适配，实际 HTTP 分页次数会随窗口而变化。六项全开共用一份同周期 OI 历史和一条公开爆仓订阅。原蜡烛会话号保持不变。

| 开关次数 | 永续全关后 JS 堆 | 监听器 / DOM 节点 |
| --- | ---: | ---: |
| 0 | 3.39 MiB | 195 / 1616 |
| 10 | 3.43 MiB | 195 / 1616 |
| 20 | 3.46 MiB | 195 / 1616 |
| 30 | 3.46 MiB | 195 / 1616 |

另一路现货脚本开启全部原指标，保留 15 个主图图层。连续换币、最小化、恢复 30 次，最后 198 个监听器、1,741 个节点，和该模式预热完成时一致，脚本堆 3.23 MiB。

## 截图

[普通看板撑压读价](screenshots/contracts/hover-support.png) · [浅色专注看板](screenshots/contracts/hover-focus-light.png) · [独立参数](screenshots/contracts/contracts-settings.png) · [统一悬浮卡](screenshots/contracts/contracts-hover-events.png) · [热图与 VPVR](screenshots/contracts/contracts-vpvr.png) · [热图峰值详情](screenshots/contracts/contracts-heatmap.png)

## 未执行的外部场景

默认跳过的 15 项中，合约工具的 `smoke_rest`、`smoke_stream` 已单独执行。其余 13 项本次未运行。

| 模块 | 跳过的测试 |
| --- | --- |
| 现货与合约历史 | `candles::live_okx_history`、`chart_data::live_swap_ohlc_and_previous_page` |
| 行情目录与订阅 | `market::perpetual::live_okx_swap_changes_subscriptions_without_spot_pairs`、`market::live_catalog_snapshot_and_subscription`、`okx::perpetual::live_okx_swap_snapshots_and_stream`、`okx::live_okx_catalog_snapshot_and_subscription` |
| 账户与系统密钥库 | `account::vault::native_round_trip_and_remove`、`account::wire::idle_connections_require_a_text_pong`、`account::wire::public_mark_prices` |
| 实时蜡烛 | `chart_stream::live_eth_candle`、`chart_stream::live_okx_candle`、`chart_stream::live_okx_mark_and_last_candles` |
| 原生任务栏 | `taskbar_preview::dwm_accepts_thumbnails_for_an_owned_window` |

没有主动制造交易所限流或断开机器网络。没有测试长时间实盘采集、真实账户、macOS、签名安装包或线上升级。
