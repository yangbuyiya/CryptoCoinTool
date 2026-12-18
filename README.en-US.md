<p align="center">
  <img src="src-tauri/icons/icon.png" width="96" height="96" alt="TICK logo">
</p>

<h1 align="center">TICK · 刻度</h1>

<p align="center"><strong>A compact crypto price widget for Windows and macOS</strong><br>Glance at your watchlist and get notified when a price reaches your target.</p>

<p align="center">
  <a href="README.md">简体中文</a> · <strong>English</strong>
</p>

<p align="center">
  <a href="https://github.com/yangbuyiya/Crypto-Coin-Tool/releases/latest"><strong>Download (Windows / macOS)</strong></a> ·
  <a href="#features">Features</a> · <a href="#screenshots">Screenshots</a> ·
  <a href="#performance">Performance</a> · <a href="#quick-start">Quick start</a>
</p>

<p align="center">
  <a href="https://htmlpreview.github.io/?https://github.com/yangbuyiya/CryptoCoinTool/blob/main/docs/promo/watch.html">
    <img src="docs/promo/TICK-cover.png" width="800" alt="TICK video cover showing a candlestick chart with trend lines and price zones"><br>
    <strong>▶ Watch the full V2 video</strong>
  </a> · 2 min · Chinese · <a href="docs/promo/TICK-120s-1080p60.mp4">MP4 file (1080p, 60 fps)</a>
</p>

## Features

- **Optional OKX account.** Check positions, unrealized P&L, open orders and algo orders for one live account. [Read-only access and credential removal](#view-an-okx-account)

- **Desktop prices.** See live USDT spot prices and 24-hour changes from Binance and OKX side by side. Keep the window on top, move or resize it, and adjust its background opacity. The default and compact presets are 312 × 180 and 280 × 140 logical pixels.
- **Presentation modes and boss key.** Pick one of four shapes in Settings → Display: the default board, Subtle (three compact rows), Strip (an 18px bar showing every pair's price side by side, each with a swing underline for 24h change) or Trace (a 13px row of tiny monochrome sparklines). Hover any collapsed shape to expand a full card with a 48-point sparkline, and click a pair to open its detail view. Strip and Trace send no system notifications and the taskbar shows only the app name. A global boss key (Ctrl/⌘+Alt+H by default, remappable) hides or restores the widget in one keystroke while quotes and alerts keep running. The tray menu switches modes and hides the window too.
- **Watchlist and taskbar (Windows).** Search for pairs, then press and hold a row on the home list to drag it up or down (the manage view still offers the drag handle and arrow keys). On Windows the first pair appears on the taskbar; hover to see its quote when taskbar labels are hidden. All watched pairs continue to update while the widget is minimized. Click the taskbar or tray icon to restore it; on macOS use the menu bar tray icon.
- **Candlesticks and trends.** Switch between nine timeframes from one minute to one month. Toggle volume, MACD and price zones. Compare the hourly trend with the four-hour direction and set alerts for a stop and two targets.
- **Price alerts at multiple levels.** Set multiple buy, take-profit and stop-loss alerts per pair. Saved prices stay fixed when the trend changes. Each rule triggers once per activation. When a quote goes stale, TICK keeps the last price visible and pauses evaluation for that pair. Windows notifications open the trigger history; on macOS clicking a notification only activates the app.
- **In-app updates.** Check the version and release notes in Settings. Confirm installation after the download passes signature verification. Windows hands off to the NSIS installer; on macOS TICK replaces the app bundle in place and restarts. The first macOS install still requires a manual DMG download (not Apple-notarized); later versions update in-app.

## Screenshots

Select a pair in the watchlist and open the candlestick chart (K 线看板). This 15-minute ETH/USDT chart shows the entry range, stop and two targets. Click a stop or target on the right to create an alert.

![ETH/USDT candlesticks at 15-minute intervals with a marked entry range, stop, two targets, volume and MACD](docs/screenshots/v1/candlesticks.png)

[Chart layers](docs/screenshots/v1/layers.png) · [Stop-loss alert editor](docs/screenshots/v1/alert-editor.png)

<table>
  <tr>
    <th width="50%">Trend analysis · 1h and 4h</th>
    <th width="50%">Buy, take-profit and stop-loss alerts</th>
  </tr>
  <tr>
    <td align="center"><img src="docs/screenshots/v1/trend.png" width="420" alt="ETH hourly trend with four-hour context and alert buttons for a stop and two targets"></td>
    <td align="center"><img src="docs/screenshots/v1/alerts.png" width="420" alt="A paused ETH buy alert and two active alerts with the original timeframe and candle close time"></td>
  </tr>
  <tr>
    <th>Default widget · Dark</th>
    <th>Compact widget · Light</th>
  </tr>
  <tr>
    <td align="center"><img src="docs/screenshots/v1/widget-dark.png" width="374" alt="Dark widget showing prices, 24-hour changes and the last update time for BTC, ETH and SOL"></td>
    <td align="center"><img src="docs/screenshots/v1/compact-light.png" width="336" alt="Light compact widget with three quotes and the last update time in the title bar"></td>
  </tr>
  <tr>
    <th>Watchlist search and ordering</th>
    <th>Settings menu</th>
  </tr>
  <tr>
    <td align="center"><img src="docs/screenshots/v1/watchlist.png" width="420" alt="BNB/USDT search result and BTC marked as the first pair on the Windows taskbar"></td>
    <td align="center"><img src="docs/screenshots/v1/settings.png" width="320" alt="Settings menu with General, Display, Updates and alert history"></td>
  </tr>
</table>

Captured in TICK v1.0.0 on Windows using public market snapshots and sample data. Prices are for illustration only.

[Taskbar hover mockup](docs/screenshots/taskbar-preview.png) · [Illustrated project introduction (Chinese)](docs/project-introduction.md)

## Performance

TICK uses Rust and Tauri 2. Windows WebView2 renders the interface.

| Metric | Windows 11 x64 sample |
| --- | --- |
| `v0.1.1` NSIS installer | 2.90 MiB |
| First WebView document ready | 646–684 ms |
| First live quotes for BTC, ETH, and SOL | 782–1,076 ms |
| Average CPU while minimized after warm-up | 0.54%–1.08% of one logical core |
| Private working set of TICK and its WebView2 processes in the same runs | 118.9–124.5 MiB |

Startup and quote times are ranges from three runs each. CPU and memory were sampled on the same machine in three intervals of about 14.5 seconds with the app warmed up and minimized. Results depend on the device, network, and WebView2 state. [Test notes and measurements (Chinese)](docs/verification.md)

## Quick start

1. Download the installer for your platform from [the latest release](https://github.com/yangbuyiya/Crypto-Coin-Tool/releases/latest): the Windows x64 `*-setup.exe`, or a macOS `.dmg` (one for Apple Silicon and one for Intel Macs).
2. First install on macOS: the DMG is not notarized. Control-click the app icon and choose **Open**, or run `xattr -cr "/Applications/Crypto Coin Tool.app"` in a terminal first. Later versions can update in-app.
3. Open the watchlist from the toolbar or press `/` to add a pair. Use the drag handle or arrow keys to reorder pairs and select the one shown on the taskbar (Windows).
4. Click a quote or the bell to set an alert. **×** minimizes the widget and keeps quotes and alerts running. To stop monitoring, quit from Settings or the tray menu.

If you are using `0.1.0`, install a newer release over it once. You can then download later versions from **Window settings → Version updates**.

## Acknowledgments

Thanks to LINUX DO for giving developers a place to share their projects and learn from each other. [LINUX DO community](https://linux.do/)

## Development

Install Rust, Node.js, and the Tauri prerequisites on Windows. [Tauri prerequisites](https://v2.tauri.app/start/prerequisites/)

```powershell
npm ci
npm run dev
npm run build
```

`npm run build` writes the installer to `src-tauri/target/release/bundle/nsis/` by default.

macOS (after `xcode-select --install`):

```bash
npm ci
npm run build -- --target aarch64-apple-darwin --bundles dmg   # Apple Silicon
npm run build -- --target x86_64-apple-darwin --bundles dmg    # Intel Mac
```

DMGs land in `src-tauri/target/<target>/release/bundle/dmg/`. Pushing a `v*` tag or dispatching the [macOS workflow](.github/workflows/macos-release.yml) attaches both DMGs to the same release.

Double-click [build-exe.cmd](build-exe.cmd) in the project root or run `npm run build:exe` to install the locked dependencies and build for Windows x64. The build log shows the full paths to both executables. These paths are relative to the default output directory `src-tauri/target/x86_64-pc-windows-msvc/release/`.

- `crypto-coin-tool.exe` runs directly.
- `bundle/nsis/Crypto Coin Tool_<version>_x64-setup.exe` is the installer for distribution. Use the installed app to open a trigger record from a Windows notification.

```powershell
cargo test --manifest-path src-tauri/Cargo.toml --features custom-protocol
cargo test --manifest-path src-tauri/Cargo.toml --features custom-protocol live_catalog_snapshot_and_subscription -- --ignored
```

The second command uses Binance's public market data to check pair discovery, live subscriptions, and snapshot fallback.

The OKX public catalog, ticker snapshots, live streams and candlestick history can be checked with `cargo test --manifest-path src-tauri/Cargo.toml --features custom-protocol live_okx -- --ignored`.

## Market data source

Choose Binance or OKX under Settings → General → Default market source (窗口设置 → 通用 → 默认行情来源). Binance remains the default for existing installations. Press `/` to search and add a spot pair. The exchange selector beside the search box overrides the default for that search session.

You can keep BTC/USDT from both exchanges on the same watchlist. Each entry keeps its original source for quotes, charts, trends and spot alerts even after the default changes. A disconnected feed falls back to snapshots from that exchange. Stale quotes cannot trigger alerts. Spot and perpetual alerts use public data and require no API key.

### Perpetual price alerts

Open 到价提醒 on a Binance or OKX USDT pair. Add or edit a take-profit (止盈价) or stop-loss (止损价) rule, select OKX 永续, then choose the side and target. A BTC rule tracks `BTC-USDT-SWAP`. The default is mark price (标记价). Select 合约最新价 for the last trade on that contract. Buy alerts remain spot only.

| Position | Take profit | Stop loss |
| --- | --- | --- |
| Long (做多) | Price ≥ target | Price ≤ target |
| Short (做空) | Price ≤ target | Price ≥ target |

Existing rules keep their spot feed. Trend plans retain their original side. Review the target when switching markets. Perpetual rules stay off spot charts. The rule list, notifications and history show the price source. If it becomes unavailable, evaluation pauses until that feed recovers. Saving or enabling a rule that already meets its condition requires confirmation.

Local alerts work only while TICK is running. They never place orders or close positions. Saving the first perpetual alert upgrades the settings format and backs up an existing version 3 file as `settings.v3.bak`.

## View an OKX account

1. Create a dedicated API key on OKX with **Read** as its only permission. TICK rejects keys with trading, withdrawal or unknown permissions. Keep the credentials private and out of configuration files.
2. Select OKX 账户 in the title bar or go to 窗口设置 → 通用 → OKX 账户. Select the [site where you registered](https://www.okx.com/docs-v5/en/#overview). Global, US/Australia and European accounts use `openapi.okx.com`, `us.okx.com` and `eea.okx.com` respectively. TICK never retries credentials on another site. Product availability depends on the account and region.
3. Enter the API Key, Secret Key and API passphrase locally and select 验证并连接. Signed GET requests are limited to account configuration, positions, pending orders and pending algo orders. Clock correction uses public server time. TICK cannot place, amend or cancel orders, close positions, transfer funds or withdraw.

**Positions (持仓)** shows perpetual and expiry futures in contracts, with unrealized P&L per position and no total across currencies. **Open orders (当前委托)** includes partially filled orders and their attached plans. **Algo orders (策略委托)** covers conditional and OCO take-profit/stop-loss orders, triggers and trailing stops. Grid, iceberg and other bots are outside this view.

Order details distinguish opening and closing a long or short position when the exchange provides enough information. Take-profit and stop-loss conditions keep the order's original price basis (mark, last or index). Ambiguous net orders retain their original conditions without an inferred comparison.

The visible view uses an authenticated OKX WebSocket for changes to positions and orders, with periodic REST checks and a manual refresh button. Between position updates, TICK estimates unrealized P&L using contract mark prices and labels it ≈ or 按标记价估算. If contract specifications are unavailable, it keeps the exchange value. Timing and pricing may differ from the mobile app.

While reconnecting, TICK switches to snapshots about every five seconds. An incomplete result or 15 seconds without a valid update or heartbeat marks the details 非最新 and hides amounts on the board. An order disappearing does not confirm a fill. Check OKX for execution status. Minimizing or hiding the widget closes the detail view and suspends private queries.

**Optional summary.** Enable 窗口设置 → 显示 → 小窗显示持仓与浮盈亏 to see one position on the default board. Use the arrows to switch positions and select a summary to open its details. The switch defaults to off and is independent of the account button, spot source and saved credentials.

**Screenshot protection.** The separate 防截图保护 switch under 窗口设置 → 显示 defaults to off and persists across restarts. Enable it to ask the operating system to exclude the entire widget from captures while the OKX account panel or position summary is visible. Turning it off allows screenshots. Taskbar previews still hide account information. Support varies by operating system and capture tool.

The same switch shows OKX P&L between the ticker and spot price for assets with positions. Longs appear above shorts. TICK prefers the OKX row and labels the amount OKX if only Binance is listed. Totals group positions by direction and settlement currency. For mixed currencies the row shows the currency count. Hover for individual amounts. Collapsed modes and hover cards hide account data. Close details and disable the summary before screen sharing.

**Credential storage.** By default, credentials last only until exit. After a restart, even an enabled summary requires reconnection. Select 在本机记住 to save verified credentials in Windows Credential Manager or macOS Keychain. TICK checks permissions again on first use after restarting. A failed save leaves the connection valid for this run only.

Before changing accounts, uninstalling or downgrading, select 管理连接 → 断开并忘记. This removes local access. Revoke the key separately on OKX. If deletion fails, unlock the vault and select 重试删除本机凭据. For manual removal, find the matching `com.cryptocointool.desktop.okx.<id>` in Credential Manager → Windows Credentials → Generic Credentials or in Keychain Access on macOS. The local app data file `okx-account/okx-vault.json` contains only the random ID and restore flag. Remove only the matching entry and retry deletion in the app.

## Chart indicators

Open the candlestick dashboard from either exchange. Use the [market selector](docs/chart-market.md) to switch between spot and OKX USDT perpetual mark or last prices. Mark prices have no volume. Return to spot to restore the original trend layers.

Hover over a candle to compare the cursor price, support and resistance levels, OHLC and volume in [one card](docs/chart-hover.md). Press H for details or turn the card off in Layers.

On OKX perpetual charts, open Indicators → Contracts (指标 → 合约) to enable [liquidation events, a long/short breakdown, open interest, account ratio, funding rates or a liquidation heatmap](docs/chart-derivatives.md). Each tool starts off and uses public data without an API key. The event feed is a sample. The [local heatmap](docs/chart-heatmap.md) estimates relative intensity from open interest and mark prices. Compare bands within the same time column only.

Open Indicators (指标) to independently toggle and reset horizontal pivot levels, rolling channels, support and resistance zones, and projected trend lines. You can combine them with previous-day pivots, Supertrend, MA, EMA, Bollinger bands, RSI, KDJ, ATR, MACD, intraday VWAP and estimated visible-range volume profiles. The original volume and MACD shortcuts remain linked. Settings are saved locally.

Use the book icon (看图指南) on the right of the chart toolbar to search by name or purpose. The question mark next to each indicator opens its illustrated guide with examples and notes on the current settings.

Use the retracement tool to place two anchors. Indicator alerts snapshot the selected price source, interval and parameters. Each activation fires at most once on a confirmed close, including when the dashboard is closed and the app is running. The read-only OKX account overlay is opt-in. See the [chart guide](docs/chart-indicators.md), [drawing controls](docs/chart-fibonacci.md) and [account privacy settings](docs/chart-account.md).

## Spot trend

Click a watchlist row or the bell, then select the trend tab. It displays closed hourly bars from the selected exchange, the four-hour context from the same feed, and UTC close times. A neutral reading shows support and resistance. Returning to quotes restores the original window size.

Each plan shows Set alert next to the stop and both take-profit levels. For example, a long plan with a 3,000 stop opens the editor prefilled with a long stop, a ≤ trigger and 3,000; change the price or cancel. Once saved, the tier monitors the price you confirmed: a later recalculation suggesting 2,980 leaves the saved tier at 3,000, and reopening the trend page never creates an extra rule. Long stops and short take-profits trigger at price ≤ target; long take-profits and short stops trigger at price ≥ target.
