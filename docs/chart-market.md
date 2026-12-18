# K 线行情来源

从自选打开任意币种的 **K 线看板**。“指标”左侧的下拉框显示所属交易所与品种代码。进入看板默认使用该自选的现货。切换来源只改变这张图，离开后原趋势、默认行情、账户和到价规则仍按各自设置工作。

| 选择 | BTC 示例 | 成交量 | 价格与图层 |
| --- | --- | --- | --- |
| Binance 现货 | BTCUSDT | BTC | 原趋势、方案、提醒线及指标 |
| OKX 现货 | BTC-USDT | BTC | 原趋势、方案、提醒线及指标 |
| OKX … · 标记价 | BTC-USDT-SWAP | 无 | 标记价推送，成交量、VWAP 和 VPVR 不可用 |
| OKX … · 最新价 | BTC-USDT-SWAP | 合约张数 | 合约成交价推送，可使用成交量、VWAP 与 VPVR |

- 可分别从 Binance BTCUSDT 和 OKX BTC-USDT 自选切到同一 OKX USDT 永续。底栏核对完整合约、价格依据和 UTC 收盘时间。合约报价使用对应盘中 K 线的更新价，没有同源涨跌数据时显示“—”。现货专属的笔、线段、中枢、历史分型、方案和固定提醒线在永续图中停用，切回现货恢复原偏好。
- 可切换 1、5、15、30 分钟，1、4 小时，以及日线、周线、月线。日线按 UTC 0 时，周线按 UTC 周一，月线按 UTC 月初。形成中或等待确认的蜡烛不会成为收盘信号。
- 缺少同名且同计价单位的有效线性永续，或网络不可用时，看板说明原因。可以点击 **重试** 或切回现货。不会把倍数合约套用到不同单位的现货币种。
- 回看最多保留 2400 根，在线快照最多 800 根。专注模式中可临时改来源或周期，还原时回到之前的市场与位置。最小化、隐藏或关闭时，看板释放订阅，恢复后再按原来源补齐缺失收盘。
- 昨日枢轴使用同源 UTC 日线。日内 VWAP 按需要从 UTC 日初补取同周期数据。补取失败只影响依赖该数据的指标，其他图层可正常使用。

公开接口可查阅 [OKX 交易行情文档](https://www.okx.com/docs-v5/zh/#order-book-trading-market-data) 和 [OKX 标记价 K 线文档](https://www.okx.com/docs-v5/zh/#public-data-rest-api-get-mark-price-candlesticks)。

## Chart market sources

Open **K 线看板** from the watchlist. The market selector starts on the selected Binance or OKX spot pair. Changing this selector leaves the watchlist, primary exchange, trend page, existing alerts and account preferences unchanged.

1. From Binance BTCUSDT or OKX BTC-USDT, choose **OKX BTC-USDT-SWAP · 标记价** to view the same perpetual. Check the full instrument, price basis and UTC close in the footer. Mark candles have no volume, so volume, VWAP and VPVR are unavailable.
2. Choose **OKX BTC-USDT-SWAP · 最新价** for trade-price candles with volume in contracts. The current price follows the selected candle stream. An em dash means no matching percentage change is available. Spot-only strokes, segments, centers, fractals, plans and price-alert lines are disabled on both perpetual views.
3. Switch back to the original spot pair to restore its layer preferences. An unavailable contract or outage shows an explanation and retry option. The app requires an exact live USDT linear perpetual with matching units.

The nine intervals are 1, 5, 15 and 30 minutes, 1 and 4 hours, day, week and month. Daily, weekly and monthly boundaries follow UTC, with weeks starting on Monday. Only confirmed closes feed indicators. The live view keeps up to 800 bars and historical browsing up to 2400. Focus mode restores the previous market and position on exit. Hidden or minimized charts stop their stream and catch up after resuming. Daily pivots and intraday VWAP fetch missing candles from the selected market independently.
