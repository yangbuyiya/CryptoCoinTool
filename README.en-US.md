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

## Features

- **Desktop prices.** See live USDT spot prices and 24-hour changes from Binance and OKX side by side. Keep the window on top, move or resize it, and adjust its background opacity. The default and compact presets are 312 × 180 and 280 × 140 logical pixels.
- **Presentation modes and boss key.** Pick one of four shapes in Settings → Display: the default board, Subtle (three compact rows), Strip (an 18px bar showing every pair's price side by side, each with a swing underline for 24h change) or Trace (a 13px row of tiny monochrome sparklines). Hover any collapsed shape to expand a full card with a 48-point sparkline, and click a pair to open its detail view. Strip and Trace send no system notifications and the taskbar shows only the app name. A global boss key (Ctrl/⌘+Alt+H by default, remappable) hides or restores the widget in one keystroke while quotes and alerts keep running. The tray menu switches modes and hides the window too.
- **Watchlist and taskbar (Windows).** Search for pairs and drag to reorder them. On Windows the first pair appears on the taskbar; hover to see its quote when taskbar labels are hidden. All watched pairs continue to update while the widget is minimized. Click the taskbar or tray icon to restore it; on macOS use the menu bar tray icon.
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

You can keep BTC/USDT from both exchanges on the same watchlist. Each entry keeps its original source for quotes, charts, trends and alerts even after the default changes. A disconnected feed falls back to snapshots from that exchange. Stale quotes cannot trigger alerts. This feature uses only public data, requires no API key and has no access to account positions, orders or trading.

## Spot trend

Click a watchlist row or the bell, then select the trend tab. It displays closed hourly bars from the selected exchange, the four-hour context from the same feed, and UTC close times. A neutral reading shows support and resistance. Returning to quotes restores the original window size.

Each plan shows Set alert next to the stop and both take-profit levels. For example, a long plan with a 3,000 stop opens the editor prefilled with a long stop, a ≤ trigger and 3,000; change the price or cancel. Once saved, the tier monitors the price you confirmed: a later recalculation suggesting 2,980 leaves the saved tier at 3,000, and reopening the trend page never creates an extra rule. Long stops and short take-profits trigger at price ≤ target; long take-profits and short stops trigger at price ≥ target.
