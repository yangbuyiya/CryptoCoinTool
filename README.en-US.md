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

- **Desktop prices.** See live Binance USDT spot prices and 24-hour changes. Keep the window on top, move or resize it, and adjust its background opacity. The default and compact presets are 312 × 180 and 280 × 140 logical pixels.
- **Watchlist and taskbar (Windows).** Search for pairs and drag to reorder them. On Windows the first pair appears on the taskbar; hover to see its quote when taskbar labels are hidden. All watched pairs continue to update while the widget is minimized. Click the taskbar or tray icon to restore it; on macOS use the menu bar tray icon.
- **Price alerts at multiple levels.** Add several buy and take-profit thresholds per pair. Each rule triggers once per activation. When a quote goes stale, TICK keeps the last price visible and pauses evaluation for that pair. Windows notifications open the trigger history; on macOS clicking a notification only activates the app.
- **In-app updates.** Check the version and release notes in Settings. Confirm installation after the download passes signature verification. Windows hands off to the NSIS installer; on macOS TICK replaces the app bundle in place and restarts. The first macOS install still requires a manual DMG download (not Apple-notarized); later versions update in-app.

## Screenshots

<table>
  <tr>
    <th width="50%">Compact widget</th>
    <th width="50%">Taskbar quote preview</th>
  </tr>
  <tr>
    <td align="center"><img src="docs/screenshots/compact-preview.png" width="420" alt="Compact widget displaying BTC, SHIB, and ETH with current prices and 24-hour changes"></td>
    <td align="center"><img src="docs/screenshots/taskbar-preview.png" width="420" alt="Taskbar hover preview with the BTC price, 24-hour change, and timestamp"></td>
  </tr>
  <tr>
    <th>Manage watchlist</th>
    <th>Price alerts at multiple levels</th>
  </tr>
  <tr>
    <td align="center"><img src="docs/screenshots/watchlist-preview.png" width="420" alt="Pair search and watchlist ordering panel"></td>
    <td align="center"><img src="docs/screenshots/price-alerts-preview.png" width="420" alt="ETH buy and take-profit thresholds with their monitoring status"></td>
  </tr>
</table>

The previews above use sample prices. [Default widget on Windows](docs/screenshots/tick-default.png) · [Compact widget on Windows](docs/screenshots/tick-compact.png)

[Read the illustrated project introduction (Chinese)](docs/project-introduction.md)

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

## Spot trend

Click a watchlist row or the bell, then select the trend tab. It displays closed Binance hourly bars, the four-hour context from the same feed, and UTC close times. A neutral reading shows support and resistance. Returning to quotes restores the original window size.

Each plan shows Set alert next to the stop and both take-profit levels. For example, a long plan with a 3,000 stop opens the editor prefilled with a long stop, a ≤ trigger and 3,000; change the price or cancel. Once saved, the tier monitors the price you confirmed: a later recalculation suggesting 2,980 leaves the saved tier at 3,000, and reopening the trend page never creates an extra rule. Long stops and short take-profits trigger at price ≤ target; long take-profits and short stops trigger at price ≥ target.
