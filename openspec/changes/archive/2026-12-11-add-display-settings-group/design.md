# Design

## Context

设置相关现状（动机见 proposal.md）：

- 偏好持久化在 `Config`（`src-tauri/src/store.rs:148`），其中 `WindowSettings`（`store.rs:128`）承载 position/size/always_on_top/opacity，结构体标有 `#[serde(default, rename_all = "camelCase")]`，旧配置缺字段自动取默认值。
- 前端经 Tauri 命令 `window_settings` / `set_window_settings`（`src-tauri/src/widget_window.rs:127-150`）整体读写窗口偏好；`window.js` 的 `save()` 把置顶与不透明度一次性提交。
- 设置对话框为平铺结构（`ui/index.html:60-97`）；Settings 面板打开时窗口固定为 320×260（`widget_window.rs:43`）。
- 自选列表由 `watchlist.js` 全量重绘（`render()` → `displayQuotes()`），涨跌幅徽章与列头「24h」固定渲染。

## Goals / Non-Goals

**Goals:**

- 为显示类偏好建立独立、可增长的持久化与命令通道，后续开关只加字段不动既有命令。
- 开关状态对列表重绘免疫：无论 `displayQuotes()` 重绘多少次，隐藏状态都成立。
- 旧配置文件零迁移兼容。

**Non-Goals:**

- 不改变涨跌幅的计算口径或数据源。
- 不影响任务栏展示项、到价提醒详情页现价条等列表以外的涨跌显示。
- 本次不新增涨跌幅以外的其他开关。

## Decisions

### D1. 持久化：`Config` 新增独立 `DisplayPrefs` 子结构，而非扩展 `WindowSettings`

`DisplayPrefs { show_change: bool }`，`show_change` 默认 `true`（保持现状），结构与 `Config` 均沿用 `#[serde(default)]`。

- 为什么不放进 `WindowSettings`：该结构语义是窗口几何与行为（位置、尺寸、置顶、透明度）；显示偏好是内容层面的关注点，且用户明确后续开关都会归入此处，独立结构避免语义混杂与字段膨胀。
- 兼容性：旧配置缺该字段时 serde 自动取默认值 `true`，无需 schema 版本升级；新配置文件被旧版本读取时 serde 默认忽略未知字段。实现时需核对 `store.rs` 现有迁移测试是否依赖精确字段集（见 R2）。

### D2. 命令：新增 `display_prefs` / `set_display_prefs`，而非扩展 `set_window_settings`

- 现有 `set_window_settings(always_on_top, opacity)` 是"设置页通用分组整体提交"的通道；往里加显示字段会让两个分组耦合提交，后续每加一个开关都要改动该命令签名与所有调用方。
- 独立命令让每个分组自治：本次在 `widget_window.rs` 增加读取命令（返回 `DisplayPrefs`）与写入命令（校验 + `store.edit` 持久化），后续开关只在 `DisplayPrefs` 上加字段。
- 前端 `window.js` 增加与 `save()` 同模式的串行保存队列（复用 `pending` promise 链），避免并发写。

### D3. 生效机制：`body` 数据属性 + CSS，而非 `watchlist.js` 逐行判断

`window.js` 启动时读取 `display_prefs`，把 `show_change` 写到 `document.body.dataset.showChange`；CSS 增加：

- `body[data-show-change="false"] .quote-notice { display: none; }`（隐藏每行徽章）
- 同选择器下隐藏列头「24h」并切换 `.quote-grid` 列模板（三列 → 两列），避免残留空列。
- 切换开关时只需更新 data 属性，`displayQuotes()` 的全量重绘无需感知该状态。

- 备选方案（在 `watchlist.js` 渲染时判断）被否：需要跨模块传递偏好状态，且每个渲染点重复判断；CSS 方案对重绘天然免疫，布局定义集中在样式层。
- 无障碍：关闭时 `watchlist.js` 的行 aria-label 同步省略"24 小时涨跌"片段。

## Risks / Trade-offs

- [R1 列布局残留空列] → 徽章 `display:none` 后 grid 三列模板会留下空轨道；列头与行使用同一数据属性切换列模板，验收时在 312×180 与 280×140 两种窗口尺寸下核对。
- [R2 store 迁移机制拒收新字段] → `store.rs` 近期有 schema 迁移逻辑（v1 恢复副本）；实现前核对迁移路径是否按精确字段集拷贝，必要时补"旧配置 + 新字段默认值"的单测。
- [R3 设置面板纵向溢出] → Settings 面板固定 320×260，加分组标题与开关后可能超出；实现时核对，必要时微调面板高度或压缩分组间距，不引入滚动条以外的布局改动。
- [R4 两处 UI 状态源不一致] → 设置对话框开关的勾选状态与 `body` data 属性来自同一次 `display_prefs` 读取结果，保存成功后以服务端返回值为准回填，避免双源漂移。

## Migration Plan

纯增量变更：新字段默认值等于现状行为，部署即用；回滚只需还原代码，配置文件中多出的字段对旧版本不可见（serde 忽略未知字段）。

## Open Questions

（无——持久化位置、命令形态、生效机制均已确定。）
