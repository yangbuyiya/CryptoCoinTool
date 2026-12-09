# Crypto Coin Tool

Windows 轻量级加密货币桌面小窗。自选列表使用 Binance 的 USDT 现货行情，支持多档买入价和预计止盈价提醒。Rust 负责行情和提醒，Tauri 负责显示和系统通知。

## 使用

- 点击顶栏「＋」搜索并添加交易对。小窗默认显示三行行情，自选更多时可滚动列表或拖动窗口边缘调整大小。
- 点击行情行可上移、下移或移出该交易对。列表第一项用于任务栏报价。
- 点击币种，再选「价格提醒」，可设置多个买入价和止盈价。每档触发一次，可在顶栏「···」的「提醒记录」回看。
- 拖动顶栏可移动小窗。在「···」里可以切换置顶、调节不透明度或退出应用。点击「−」最小化后行情和提醒继续运行。
- 移出自选会暂停该交易对的全部提醒，配置和记录会保留。重新加入后可手动启用规则。

## 本地构建

在 Windows 安装 Rust、Node.js 和 Tauri 构建依赖。[Tauri 构建环境](https://v2.tauri.app/start/prerequisites/)

```sh
npm ci
npm run dev
npm run build
```

NSIS 安装程序输出到 `src-tauri/target/release/bundle/nsis/`。系统通知应使用安装后的应用验证。

## 测试

```sh
cargo test --manifest-path src-tauri/Cargo.toml --features custom-protocol
cargo test --manifest-path src-tauri/Cargo.toml --features custom-protocol live_catalog_snapshot_and_subscription -- --ignored
```

第一条命令运行离线回归。第二条命令访问公共行情，验证现货目录、实时订阅和断流后的快照回退。

[查看桌面验收记录](docs/verification.md)
