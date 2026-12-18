# 看板合约工具的公开数据契约

只在主窗口的 OKX USDT 线性永续图启用。来源可以是币安自选 `BTCUSDT` 或 OKX 自选 `BTC-USDT`，两者均须匹配完整合约 `BTC-USDT-SWAP`。服务复用自选校验和有效合约目录，核对交易状态、面值币种、标的和结算单位。现货、其他合约、倍率不一致或伪造图表来源都不能发起数据请求。

[OKX V5 公开数据和交易大数据文档](https://www.okx.com/docs-v5/zh/) 是字段和限速的核对依据。服务只能访问预置的公共地址，无需 API Key、登录或账户权限。不接受客户端提供的 URL。合约工具不操作账户、委托、提醒或原有的 K 线缓存。

## 数据和时间

REST 使用 `https://openapi.okx.com/api/v5`。查询均指定完整 `instId`。下表中返回时间均为 UTC 毫秒，数字字段缺失、非有限或单位无效时保留空值。结果按时间升序，时间缺失或无效的行丢弃。

| IPC 种类 | OKX 路径 | 字段和时间口径 |
| --- | --- | --- |
| `oi` | `/public/open-interest` | `instType=SWAP`。快照 `ts` 对应 `oi` 张、`oiCcy` 币、`oiUsd` 美元，逐项读取。 |
| `oiHistory` | `/rubik/stat/contracts/open-interest-history` | 数组依次为时段起点、张、币、美元。输出时段完成时刻和三项原值。 |
| `ratio` | `/rubik/stat/contracts/long-short-account-ratio-contract` | 时段起点、净多人数与净空人数之比。输出时段完成时刻和 `ratio`。1.5 表示净多人数约为净空人数的 1.5 倍，不能据此分摊 OI。 |
| `funding` | `/public/funding-rate` | `ts` 为快照时间。预测 `fundingRate` 保留小数，0.0001 显示为 +0.01%。读取 `fundingTime`、`nextFundingTime`、`settState`、`settFundingRate`。结算中显示 `processing`，周期可能变化。 |
| `fundingHistory` | `/public/funding-rate-history` | `ts` 取 `fundingTime`，实际费率只取 `realizedRate`。没有实际值时不会改用预测。 |
| `marks` | `/market/history-mark-price-candles` | 只接受 `bar=5m` 且 `confirm=1` 的六列标记 K 线。返回收盘边界及开、高、低、收，无成交量。 |

### 为什么要换算到时段结束

2026-12-18 实测，UTC 09:25 开始的 5 分钟 OI 在该段内为约 3,188,290.83 张，收段后同一时间戳的值为 3,193,451.78 张。此时 09:15 开始的 15 分钟记录和 09:00 开始的 30 分钟记录也都为 3,193,451.78 张。三档人数比同样在该时段结束时对齐至约 2.03695。进行中样本会变动，因此把这三条数据都放在 **09:30 UTC 才可用** 的位置。

Rubik 和标记 K 线按采样周期向下取整截止点，分别用 `end` 和 `after` 请求更早的时段。历史资金费的结算时刻已是完成时间，用截止点加 1 毫秒作为首次 `after`。每页最多 100 条，按最早原始时间戳继续向前取样，去重且防止游标不前进。回看 48 小时时，[热力图模型](chart-heatmap.md) 还需要此前 48 小时预热和一个基线，最多 1,153 条。缺口保留，无法取得的历史不平铺当前快照。

## 独立订阅与释放

- `derivatives_request` 接收 `session`、`owner`、`symbol`、`revision` 和上述 `kind`。可传 `period`（5m、15m、30m、1H、4H）、`beforeMs`（含截止点）和 `count`（1 至 1,200）。当前快照省略截止点。失败时提供 `message`，受限时附 `retryAfterMs`。
- `derivatives_cancel` 取消指定 `session` 中不晚于 `revision` 的 REST 请求。和 WS 独立。同一数据种类和粒度按最大需求合并，最多两个 REST 在途。同一接口逐页串行，人数比最小间隔 450 毫秒，其他接口 250 毫秒，每页超时 10 秒。按服务器 `Retry-After` 退避，失败只影响直接依赖这一路数据的工具。
- `derivatives_stream` 用同一身份和独立修订号、`active` 启停一条 `wss://ws.okx.com/ws/v5/public` 订阅。列表和分布共享 `liquidation-orders` 的 `SWAP` 推送，按完整合约筛选后遍历全部 `details`。收到订阅确认才进入已连接状态，空闲使用心跳。快速切换时相邻连接至少间隔 400 毫秒，断线后按 2、4、8 秒逐步增加重试间隔至 60 秒并加入抖动。
- `derivatives-liquidations` 事件携带身份、状态、接收时间、帧指纹 `frameId` 及 `rows`。每条取发生时间 `ts`、报告价 `bkPx` 和张数 `sz`。`posSide=long` 配合卖出记多仓，`short` 配合买入记空仓，净仓、方向矛盾或不能确认的单列未知。
- 公开推送可能延迟和乱序，只能代表实际收到的样本。没有逐笔唯一编号时，前端按合约和归一化内容的指纹在 10 秒内排除重放，帧内同毫秒和相同明细全部保留。不同帧内容完全相同时仍可能误判。事件只留内存，最多 24 小时或 20,000 条，断线和截断会影响覆盖范围。
- 每个请求跟随当前蜡烛会话的取消信号，无权替换蜡烛订阅。切换来源、周期、合约或隐藏看板时旧请求和订阅失效。回看停止实时采集并使用独立截止点，回到实时后重新连接。最后一个消费者关闭时释放对应任务。六项全关不会主动发起这些请求。

## 公开冒烟

在项目根目录运行 `node scripts/check-okx-derivatives.mjs`，需要 Rust、Node 和可访问 OKX 公共接口的网络。脚本只运行两个默认跳过的联网测试，复用正式请求、限速和解码逻辑。等待 12 秒没有爆仓推送时只记录订阅确认，不推断全市场零爆仓。离线回放可运行 `cargo test --locked --manifest-path src-tauri/Cargo.toml --bin crypto-coin-tool derivatives::`。

2026-12-18 在 Windows 上用公开接口实测 BTC-USDT-SWAP 当前 OI、当前预测和 10 期历史实值，人数比跨页共 101 条。5 分钟 OI 和已确认标记 K 线各 1,153 条，时间连续且共同截止于 UTC 09:35，复测推进到 09:40。另核对 OI 和人数比的五档采样周期。

公共 WS 首次确认后收到 CP-USDT-SWAP 的多仓样本，发生时间早于接收时间。后两次各等待 12 秒仅确认订阅，未观察到指定 BTC 合约的实时爆仓。合约隔离、多明细、未知方向、非法字段、重放和限流退避由离线样本覆盖，未主动触发平台限流。未使用真实账户或交易。
