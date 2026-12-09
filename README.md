# 刻度 TICK

Windows 轻量级加密货币桌面小窗。自选列表使用 Binance 的 USDT 现货行情，支持多档买入价和预计止盈价提醒。Rust 负责行情和提醒，Tauri 负责显示和系统通知。

## 使用

- 点击顶栏自选数量或按 `/` 搜索 Binance USDT 现货交易对。拖动管理列表左侧手柄排序，首位用于任务栏报价。聚焦手柄后也可用方向键调整。
- 默认小窗为 312 × 180，紧凑小窗为 280 × 140。两种尺寸均可查看三行报价，滚动可查看其余自选。
- 点击行情行或顶栏铃铛可进入到价提醒。窗口设置可查看触发记录。每档每次启用后触发一次。
- 拖动顶栏移动，拖动边缘缩放。图钉切换置顶，设置可调节背景不透明度。窗口位置、尺寸和偏好自动保存。点击行情顶栏「×」收起，后台继续更新报价并判定提醒。设置中可退出应用。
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
