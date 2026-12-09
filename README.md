# Crypto Coin Tool

Windows 和 macOS 的轻量级加密货币桌面小窗。自选列表使用 Binance 的 USDT 现货行情，支持多档买入价和预计止盈价提醒。Rust 负责行情和提醒，Tauri 负责显示和系统通知。

## 使用

- 搜索交易对并添加到自选。用上下箭头排序，列表第一项用于任务栏或菜单栏摘要。
- 拖动窗口顶栏调整位置，用工具栏切换置顶或调节不透明度。
- 点击交易对旁的「提醒」设置档位。条件满足后该档提醒触发一次，可在「提醒记录」回看。
- 最小化后应用继续监测。点击「退出应用」停止监测。
- 移出自选会暂停该交易对的全部提醒，配置和记录会保留。重新加入后可手动启用规则。

## 本地构建

先安装 Rust、Node.js 和当前系统的 Tauri 构建依赖。[Tauri 构建环境](https://v2.tauri.app/start/prerequisites/)

```sh
npm ci
npm run dev
npm run build
```

安装包输出到 `src-tauri/target/release/bundle/`。Windows 生成 NSIS 安装程序，macOS 生成 DMG。系统通知应使用安装后的应用验证。

## 测试

```sh
cargo test --manifest-path src-tauri/Cargo.toml --features custom-protocol
cargo test --manifest-path src-tauri/Cargo.toml --features custom-protocol live_catalog_snapshot_and_subscription -- --ignored
```

第一条命令运行离线回归。第二条命令访问公共行情，验证现货目录、实时订阅和断流后的快照回退。

[查看桌面验收记录](docs/verification.md)
