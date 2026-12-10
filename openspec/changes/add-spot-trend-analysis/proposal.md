# Proposal

## Why

刻度能盯住用户填写的价格。要按趋势设置止损和两档止盈，用户目前需要在工作台里查看方案，再逐个抄价。单币详情已有报价、提醒编辑器和后台通知，适合把查看方案与保存价位连成一次操作。

## What Changes

- 在单币详情的「到价提醒」旁加入「趋势分析」。首次打开趋势页时读取所选 Binance USDT 现货的已收盘 1 小时 K 线，并展示同源的 4 小时方向、判断依据与收盘时间。
- 方向明确时展示主方案的入场区间、触发条件、止损、第一止盈和第二止盈，备选方案可展开。方向待明时展示支撑和阻力，区分估算目标、数据不足与过期结果。
- 每个止损或止盈价旁提供「设提醒」，将币种、价位用途、比较方向和目标价带入编辑器。用户可修改后保存，已保存的提醒按确认的数值运行。旧版手填买入及止盈规则继续按原方向判定。
- 趋势页按收盘更新，收起后停止趋势请求和计算。已启用的固定价提醒由 Rust 按最新有效报价监测，最小化时可触发 Windows 通知。

## Capabilities

### New Capabilities

- `spot-trend-analysis` 涵盖按需读取已收盘现货 K 线、单币多周期判断、方案价位与数据时效。
- `trend-level-alerts` 涵盖方案价位的预填与锁定、多空止损止盈的触发方向，以及在通知、历史和移出自选时辨认这些档位。

### Modified Capabilities

## Impact

变更涉及 Rust 行情客户端、规则与历史的持久化、Tauri 命令、单窗口详情、Windows 通知及验收脚本。构建时将参考项目的计算模块打成本地脚本，在现有 WebView2 按需加载。常驻小窗沿用三行行情和首项任务栏报价。[参考项目计算入口](https://github.com/nhovongoc0-max/trend-workbench/blob/d93677c48f1bf65dd5a8783bd8bb1f69c98102c8/work/chan-market/lib/watch-monitor.ts#L55-L70)

现有提醒的兼容基线来自两份已实施的变更。旧规则使用买入价 ≤、止盈价 ≥，新增的多空价位显式携带方向。[原有价格规则](../add-crypto-desktop-watchlist/specs/price-alerts/spec.md) · [提醒确认与移出流程](../redesign-tick-windows-widget/specs/price-alert-workflow/spec.md)
