# Tasks

## 1. 首页长按拖动（`ui/watchlist.js`）

- [x] 1.1 提取共用提交函数：把现有 `reorder()` 拆为 `submitReorder(symbol, index, { onCommitted, onFailed })`，管理视图手柄路径行为不变（成功后焦点回到对应手柄）。验证：无头集成中管理视图方向键排序与拖柄拖动调用链与改动前一致
- [x] 1.2 长按状态机：`#watchlist` 上委托 `pointerdown`（`button === 0`、命中 `li`、`!saving`、无进行中拖动），400ms 定时器 + 6px 位移阈值；`pointerup`/`pointercancel`/超阈值取消定时器保持普通点击。验证：无头集成中「按下即松开」仍触发 `edit-alerts` 事件、按住 400ms 进入拖动态
- [x] 1.3 拖动重排：进入拖动态后 `setPointerCapture`、行加 `.dragging`、一次性捕获监听吞掉后续 click；`pointermove` 按 `dataset.symbol` 定位行，越过相邻行中线即移动 `li` 实时重排；松手时若顺序已变调用 `submitReorder`，失败则按 `watchlist` 回弹并把错误写入 `#watchlist-error`。验证：无头集成中断言重排后的 DOM 顺序与提交的 `edit_watchlist` `symbols` 参数一致；模拟保存失败后 DOM 恢复原序
- [x] 1.4 中断与防御：`pointercancel`、`window blur`、拖动中发现 `drag.row.isConnected === false` → 按 `watchlist` 当前顺序重渲染、不提交；`quotes` 事件在拖动中照常就地刷新文本。验证：无头集成中拖动期间派发 `quotes` 事件价格仍更新、`pointercancel` 后顺序恢复
- [x] 1.5 边缘自动滚动：拖动中 rAF 循环，指针进入 `#quote-scroll` 上下 24px 边缘带按距离比例滚动，松手即停。验证：无头集成中构造超过一屏的列表，拖动行贴边后 `scrollTop` 持续变化且能把行拖到末尾

## 2. 拖动视觉（`ui/app.css`）

- [x] 2.1 `#watchlist .dragging` 拾起样式（背景 `var(--dragging)`、左侧蓝色 inset 条、`cursor: grabbing`），复用现有拖动视觉语言，不新增颜色变量。验证：无头集成截图对比拖动态与非拖动态行样式，`npm run` 相关构建无警告

## 3. 测试与验收

- [x] 3.1 无头 Chrome + mock `window.__TAURI__` 集成验证脚本（沿用 `add-presentation-modes` 7.3 做法），场景至少覆盖：长按激活 / 未达时长保持单击 / 拖动让位重排 / 松手提交 `Reorder` 调用链 / 保存失败回弹 / `pointercancel` 恢复 / 拖动中行情刷新 / 边缘自动滚动。验证：脚本全部通过，截图留档后删除临时文件
- [x] 3.2 手动验收：`npm run tauri dev` 启动真实窗口，长按 NVDAB 拖到顶部、重启应用确认顺序保持；确认单击行仍弹出到价提醒。验证：行为与 spec 场景一致
  - 实际执行：`tauri dev` 的标识与生产实例相同（single-instance 冲突且共用配置），改用 QA 隔离包（`com.ticktrend.qa`）+ `desktop-acceptance.mjs simulated` 完成等效验收；长按手势由用户人工完成（自动化无按下停留原语），持久化与重启恢复由配置文件 + 行序断言验证；单击行为由无头 S1 覆盖（代码路径未改动）。记录见 `docs/verification.md`

## 4. 文档

- [x] 4.1 README.md 与 README.en-US.md 功能特性补一句「首页长按行可拖动排序」。验证：双语描述一致
