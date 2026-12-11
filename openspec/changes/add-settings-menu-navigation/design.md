# Design

## Context

- 设置面板尺寸由 `Panel::Settings` 固定为 320×260（`widget_window.rs`）；main 演进后「通用」内容变为 5 项 + 滑条，决定随本变更增高到 320×290（见 D6）。
- `views.js` 维护对话框栈并按 `data-panel` 调 `set_panel`；rule-dialog 已示范**同一对话框内视图切换**（`hidden` section 切换）；detail-head 已有 `‹ 返回` 模式。
- **main 已重做更新 UI**（add-windows-app-updater）：`apply_update` 一条龙（下载+验签+安装），主界面有 `#update-banner` 横幅镜像状态；设置内更新区块元素为 `#check-update`/`#update-status`/`#update-details`+`#update-notes`/`.update-transfer`/`#apply-update`/`#update-releases`/`#update-restart-note`/`#update-error`；旧的确认盒与独立下载按钮已不存在。
- `window.js`/`updates.js` 按元素 id 查询控件；有新版时给齿轮 `#open-settings` 加 `data-update`（`updates.js:42`，黄点在 `app.css` 用 `::after` 画）。

## Goals / Non-Goals

**Goals:**

- 首屏恒定为一屏菜单；每个分类一页且该页无需滚动。
- 后续新增设置项只影响所在子页面，不再改变首屏。
- 更新页按固定槽位呈现状态机，主操作位置固定。
- `window.js`/`updates.js` 的既有逻辑（保存队列、状态机、静默检查、横幅）保持原样。

**Non-Goals:**

- 不改任何设置项的行为与持久化（含 24h 涨跌幅开关）。
- 不改更新检查/下载/安装逻辑本身，不动主界面更新横幅。
- 不引入新对话框、不新增 Rust 命令；面板尺寸仅按 D6 调整一次数值。

## Decisions

### D1. 单对话框内子视图切换，而非多对话框 + 新 Panel（方案 B）

设置仍是一个 `data-panel="settings"` 对话框，内部以「首页菜单 / 通用 / 显示 / 版本更新」四个 section 切换（`hidden` 属性），切换模式照抄 rule-dialog 的页签实现，返回控件照抄 detail-head。

- 为什么不做独立子对话框 + 新 Panel 枚举值：每加一页都要动 Rust 尺寸映射，违背"以后加开关要便宜"；且 320×260 对四个视图都足够。
- 升级路径：未来某页若需要不同尺寸（如超长更新日志），可单独提升为独立 dialog + panel，其余视图不动。

### D2. 视图状态：单变量 + 关闭重置 + 焦点管理

`window.js` 持有当前视图变量，`showView(name)` 切换 section `hidden`；关闭设置对话框时重置回首页（监听对话框 close，顺带收起 `#update-details` 展开态）；进入子视图 `focus()` 到返回按钮，返回首页 `focus()` 回对应菜单项，保证键盘可达。

### D3. 更新页固定槽位（对齐现行更新器）

槽位自上而下固定：版本行（`#update-current`，常驻）→ 状态行（`#update-status`，常驻）→ 更新说明区（`#update-details`，有新版显示，`flex:1` + `overflow:auto` 占满剩余高度，取代原 `max-height` 限制）→ 进度区（`.update-transfer`，下载中）→ 重启提示（`#update-restart-note`）→ 错误行（`#update-error`）→ 底部操作行（常驻：左「打开发布页」，右主操作组 `#check-update` + `#apply-update`）。按钮文案沿用 `updates.js render()` 现有映射（检查更新/重试检查；更新并重启/重试更新并重启），仅移动到固定槽位；下载中两按钮均不可用（`render()` 已有该逻辑）。主界面横幅零改动。

### D6. 设置面板增高到 320×290

「通用」页现有 5 项 + 滑条，320×260 可视区放不下（会违反"子页无需滚动"的规格场景）。`Panel::Settings` 尺寸 260 → 290，一行 Rust 数值改动；「通用」页压缩行距后可无滚动容纳，其余视图（菜单/显示/更新）余量更充裕。

### D4. 黄点复用 `data-update` 模式，两处呈现

`updates.js render()` 在 `available` 时已 toggle 齿轮的 `data-update`；同一处增加 toggle 首页菜单行元素的同名属性；CSS 把现有 `::after` 黄点样式抽成公共选择器（`#open-settings[data-update]::after, .settings-menu [data-update]::after`），齿轮黄点保留。

### D5. 控件 id 全部保留，JS 改动压到最小

`keep-on-top`/`opacity`/`global-opacity`/`free-resize`/`show-change`/更新区块全部元素 id 不变，仅移动 DOM 位置——`window.js` 的读写逻辑、`updates.js` 的状态机零逻辑改动；`watchlist.js`、其余 Rust 文件无改动。

## Risks / Trade-offs

- [R1 updates.js 按 id 查询的元素移入隐藏 section] → 元素仍在 DOM，查询不受影响；验收时核对启动静默检查结果能写进更新页。
- [R2 `viewNotes` 的跨视图联动] → 横幅「查看更新说明」会打开设置并展开 `#update-details`；重开设置已重置回首页，需要 `viewNotes` 流程进入更新子视图。实现时让 `showView` 暴露给 `updates.js`（挂 `window` 或自定义事件），展开逻辑不变。
- [R3 键盘焦点丢失在隐藏视图] → 进入/返回两处显式 `focus()`；验收用 Tab 走一遍三页。
- [R4 通用页 5 项 + 滑条] → 由 D6 增高到 320×290 解决；实现时仍压缩子页行距留出余量。
- [R5 到达开关从 1 步变 2 步] → 已在探索阶段与用户确认接受；「窗口尺寸」两按钮若高频使用，未来可在菜单行右侧直接露出（不在本次范围）。

## Migration Plan

纯前端 DOM 重组 + 一行面板尺寸数值；无数据、无配置迁移；回滚还原 `ui/` 文件与该数值即可。

## Open Questions

（无——导航形态、视图管理、更新页槽位、黄点呈现均已与用户确认。）
