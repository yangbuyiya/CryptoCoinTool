# Proposal

## Why

Windows 小窗已经能读取 Binance 实时行情并发送到价通知。用户希望按「刻度 TICK」交付稿重做界面，在桌面角落读清长价格，在收起窗口后继续看首项报价，并能明确决定是否立即触发一档提醒。

## What Changes

- 按切图 03–06 实现默认和紧凑行情视图、真实迷你走势、等待与过期报价、重试和首次添加入口。使用涨红跌绿、有符号的百分比和右对齐等宽数字。
- 按切图 07–08 提供可拖动排序的管理面板、两个窗口尺寸和只作用于背景的不透明度。管理面板在同一窗口临时展开，回到行情时恢复看盘尺寸。
- 按切图 09–11 分组展示多档买入价和止盈价。在保存或重新启用会立即触发的规则时要求明确确认，提供触发记录与移出影响说明。
- 按切图 12–15 更新 Windows 首项报价预览和通知入口。任务栏支持标签与悬停两种读价方式，最小化时全部自选继续监测。原生控件按 Windows 的展示能力验收。

## Capabilities

### New Capabilities

- `quote-widget-presentation` 规定行情、自选管理、窗口外观及 Windows 首项报价预览的可见状态与操作。
- `price-alert-workflow` 规定从行情进入多档提醒、确认立即触发、查阅通知记录以及移出后恢复监测的交互。

### Modified Capabilities

## Impact

沿用现有 Rust + Tauri 单窗口、Binance WebSocket / REST、十进制价格判断、本地配置和单实例恢复。改动涉及 `ui/`、Rust 行情展示与提醒命令、Windows 桌面集成及验收脚本。固定价格与时间用于调试验收，正式版展示实际行情。既有能力和兼容性基线见[首版实施清单](../add-crypto-desktop-watchlist/tasks.md)，视觉依据见[Ardot 交付版](https://ardot.tencent.com/file/756162498202230?node_id=3%3A519)。
