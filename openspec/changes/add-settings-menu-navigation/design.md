# Design

## Context

- 设置面板尺寸由 `Panel::Settings` 固定为 320×260（`widget_window.rs:43`）；当前平铺内容约 360px 高，超出可视区约 150px。
- `views.js` 维护对话框栈并按 `data-panel` 调 `set_panel`；rule-dialog 已示范**同一对话框内视图切换**（`.detail-tabs` 切换 `hidden` section）；detail-head 已有 `‹ 返回` 模式。
- `updates.js` 是 7 状态状态机（检查中/已最新/可更新/检查失败/下载中/已就绪/安装中 + 手动构建兜底），启动静默检查一次，有新版时给齿轮 `#open-settings` 加 `data-update` 属性（黄点在 `app.css` 用 `::after` 画）。
- `window.js`/`updates.js` 全部按元素 id 查询控件；`updates.js:115` 已监听 `settings-dialog` 的 close 事件重置确认盒。

## Goals / Non-Goals

**Goals:**

- 首屏恒定为一屏菜单；每个分类一页且该页无需滚动。
- 后续新增设置项只影响所在子页面，不再改变首屏。
- 更新页按固定槽位呈现状态机，主操作按钮位置固定。
- `window.js`/`updates.js` 的既有逻辑（保存队列、状态机、静默检查）保持原样。

**Non-Goals:**

- 不改任何设置项的行为与持久化（含 24h 涨跌幅开关）。
- 不改更新检查/下载/安装逻辑本身。
- 不引入新对话框、不新增 Rust 命令、不改面板尺寸。

## Decisions

### D1. 单对话框内子视图切换，而非多对话框 + 新 Panel（方案 B）

设置仍是一个 `data-panel="settings"` 对话框，内部以「首页菜单 / 通用 / 显示 / 版本更新」四个 section 切换（`hidden` 属性），切换模式照抄 rule-dialog 的页签实现，返回控件照抄 detail-head。

- 为什么不做独立子对话框 + 新 Panel 枚举值：每加一页都要动 Rust 尺寸映射，违背"以后加开关要便宜"；且 320×260 对四个视图都足够。
- 升级路径：未来某页若需要不同尺寸（如超长更新日志），可单独提升为独立 dialog + panel，其余视图不动。

### D2. 视图状态：单变量 + 关闭重置 + 焦点管理

`window.js` 持有当前视图变量，`showView(name)` 切换 section `hidden`；关闭设置对话框时重置回首页（与 `updates.js:115` 的 close 重置同一时机，避免两处监听）；进入子视图 `focus()` 到返回按钮，返回首页 `focus()` 回对应菜单项，保证键盘可达。

### D3. 更新页固定槽位 + 主按钮随状态变文字

槽位自上而下固定：版本行（常驻）→ 状态行（常驻）→ 更新日志区（有新版显示，`flex:1` + `overflow:auto` 占满剩余高度，取代现 `max-height:6em`）→ 进度区（下载中）→ 确认警告盒（确认中）→ 错误行（出错）→ 底部操作行（常驻：左「打开发布页」、右主操作按钮）。主按钮沿用 `updates.js render()` 已有的文案映射（检查更新/重试检查/下载更新/重试下载/安装并重启），只是收拢到固定槽位；**下载中隐藏主按钮**（下载自动进行，无可按动作）。

### D4. 黄点复用 `data-update` 模式，两处呈现

`updates.js render()` 在 `available` 时已 toggle 齿轮的 `data-update`；同一处增加 toggle 首页菜单行元素的同名属性；CSS 把现有 `::after` 黄点样式抽成公共选择器（`#open-settings[data-update]::after, .settings-menu [data-update]::after`），齿轮黄点保留。

### D5. 控件 id 全部保留，JS 改动压到最小

`keep-on-top`/`opacity`/`show-change`/更新区块全部元素 id 不变，仅移动 DOM 位置——`window.js` 的读写逻辑、`updates.js` 的状态机零逻辑改动；`watchlist.js`、Rust 各文件无改动。

## Risks / Trade-offs

- [R1 updates.js 按 id 查询的元素移入隐藏 section] → 元素仍在 DOM，查询不受影响；验收时核对启动静默检查结果能写进更新页。
- [R2 确认盒跨视图残留] → 在更新页打开确认盒后切走再切回会看到旧状态；选择"离开更新子视图即重置确认盒"，与对话框关闭行为一致，实现于 `showView`。
- [R3 键盘焦点丢失在隐藏视图] → 进入/返回两处显式 `focus()`；验收用 Tab 走一遍三页。
- [R4 通用页 4 行内容 + 注释在 320×260 是否溢出] → 估算 ~190px < 可视区 ~215px，有少量余量；验收核对，超出则压缩行距。
- [R5 到达开关从 1 步变 2 步] → 已在探索阶段与用户确认接受；「窗口尺寸」两按钮若高频使用，未来可在菜单行右侧直接露出（不在本次范围）。

## Migration Plan

纯前端 DOM 重组，无数据、无配置迁移；回滚还原 `ui/` 三个文件即可。

## Open Questions

（无——导航形态、视图管理、更新页槽位、黄点呈现均已与用户确认。）
