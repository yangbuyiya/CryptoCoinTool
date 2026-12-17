# Design: add-watchlist-long-press-reorder

## Context

首页列表 `#watchlist`（`ui/watchlist.js`）每行是 `li > button.quote-row`，单击打开到价提醒弹窗；外层 `#quote-scroll` 负责滚动。行情更新走 `displayQuotes()`：按 `list.children` 遍历、以 `dataset.symbol` 从 `quotes` Map 取数、**就地更新文本，不重建 DOM**。管理视图 `#managed-pairs` 已有一套拖动（`drag` 状态 + `pointermove` + `.drop-target`）和键盘排序，提交统一走 `reorder()` → `edit({ type: 'reorder', symbols })` → `edit_watchlist`（`WatchlistEdit::Reorder` 校验标的集合一致后写配置，重启恢复）。长按拖动只发生在首页，管理视图交互不变。

## Goals / Non-Goals

**Goals**：长按 ≈0.4s 拾起一行；拖动实时让位重排；松手提交持久化；中断/失败回弹；边缘自动滚动；单击行为零回归。

**Non-Goals**：不做浮动 ghost 跟随、不做长按时长设置项、不给首页加键盘排序（管理视图手柄仍是无障碍路径）、不动悬停卡片与非默认展示模式、不改 Rust。

## Decisions

1. **长按状态机挂在 `#watchlist` 上而非每行注册**：`pointerdown` 委托到列表容器，检查 `event.target.closest('li')`、`button === 0`、`!saving`、无进行中拖动后启动 400ms 定时器；`pointermove` 位移超过 6px 或 `pointerup`/`pointercancel` 先到则取消定时器（保持普通点击）。备选的 CSS `:active` + touch-delay 方案无法区分点击意图，弃用。常量集中放在文件顶部：`LONG_PRESS_MS = 400`、`DRAG_THRESHOLD_PX = 6`、`EDGE_SCROLL_PX = 24`。

2. **拖动视觉采用「就地重排」而非幽灵行跟随**：拖动态给行加 `.dragging`（背景 `var(--dragging)` + 左侧蓝色 inset 条，延续 `#managed-pairs` 的视觉语言），指针纵向越过相邻行的中线时直接移动 `li` 节点（`appendChild`/`insertBefore`），列表即时重排。理由：40px 行高的小列表，就地重排已是主流体验（iOS 天气/Watch 表现同款）；`displayQuotes` 按 children 就地刷文本，天然兼容；避免 transform 偏移与滚动的坐标换算。行定位一律用 `dataset.symbol`，不持有节点引用跨事件。

3. **click 抑制用一次性捕获监听**：进入拖动态时在 `row` 上加 `click` 捕获监听 `stopPropagation` 后自移除，吞掉 `pointerup` 后浏览器补发的 click；定时器未激活路径完全不走此逻辑，键盘 Enter 触发的 click（无 pointerdown）不受影响。

4. **提交复用现有链路，`reorder()` 拆成共用函数**：把「计算 symbols 数组 → `edit({type:'reorder'})`」提取为 `submitReorder(symbol, index, onDone)`，管理视图传焦点回调、首页传回弹回调。首页松手时若 DOM 顺序 ≠ `watchlist` 顺序才提交；成功后端返回全量 pairs → 现有 `render()` 重建（拖动已结束，安全）；失败（「自选列表已变化」）→ `render(watchlist)` 回弹到确认顺序，错误显示在 `#watchlist-error`。

5. **中断路径统一为「回弹不保存」**：`pointercancel`、`window blur`、或拖动中发现 `drag.row.isConnected === false`（列表被意外重建）→ 用 `watchlist` 当前顺序重渲染，恢复原序，不提交。与 spec 的「中断恢复原顺序」一致；不做「取消也提交当前预览位置」，因为系统取消语义下用户意图不可信。

6. **边缘自动滚动用 rAF 循环**：拖动中每帧检查指针相对 `#quote-scroll` 的距离，进入上下 24px 边缘带后按 `(距离比例)` 设定每帧滚动量，`pointerup`/取消即停。备选 `scrollIntoView` 方案在行已重排时抖动明显，弃用。

7. **触摸为尽力而为**：不修改 `.quote-row` 的 `touch-action`（保住列表的触摸滚动是硬约束，`none` 会废掉移动/触屏设备的列表滚动；而长按激活发生在手势开始之后，无法再改 touch-action 生效）。鼠标/触控笔为主要目标；触摸下若浏览器接管手势会触发 `pointercancel`，走中断回弹，无害。

## Risks / Trade-offs

- [拖动中收到 `render()` 重建列表] → 决策 2/5：行定位用 symbol、每步检查 `isConnected`，失效即回弹取消。
- [长按误触发：用户想点击但停顿略久] → 6px 位移阈值 + 400ms 时长取常用值；即使误入拖动态，原位松手顺序未变不提交，仅一次视觉闪烁。
- [自动滚动与触摸板惯性叠加] → 拖动态是独占指针状态（已 `setPointerCapture`），惯性滚动此时已结束；仍将滚动量做距离衰减防跳变。
- [compact 模式（≤289×151）下行高 32–38px，长按目标变小] → 行高不变、命中区域不变，长按语义与行大小无关；不在本变更特殊处理。

## Migration Plan

纯前端增量：`ui/watchlist.js` + `ui/app.css`，无配置/数据迁移。回滚 = 还原两个文件。验收沿用无头 Chrome + mock `window.__TAURI__` 的集成验证方式（见 `add-presentation-modes` 7.3 先例）。

## Open Questions

（无。）
