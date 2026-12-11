# Tasks

## 1. Rust：显示偏好持久化与命令

- [x] 1.1 核对 `src-tauri/src/store.rs` 迁移逻辑是否按精确字段集拷贝旧配置；为「旧配置文件 + 新增 `DisplayPrefs` 默认字段」补一条反序列化单测（缺字段 → `show_change == true`，其余内容不变）。验证：`cargo test` 通过。
- [x] 1.2 在 `store.rs` 的 `Config` 新增 `display: DisplayPrefs`（`DisplayPrefs { show_change: bool }`，`#[serde(default)]`，默认 `true`）。验证：`cargo test` 全绿。
- [x] 1.3 在 `widget_window.rs` 新增命令 `display_prefs`（返回 `DisplayPrefs`）与 `set_display_prefs`（校验并在 `store.edit` 中持久化，返回保存后的值），并在 `main.rs` 的 `invoke_handler` 注册。验证：`cargo check`/`cargo test` 通过，命令出现在注册列表。

## 2. 前端：设置分组与开关

- [x] 2.1 重排 `ui/index.html` 设置对话框为分组结构：「通用」分组标题 + 置顶/不透明度/窗口尺寸；「显示」分组标题 + 新开关 `#show-change`（`role="switch"`，样式对齐 `#keep-on-top`）；触发记录/退出应用与版本更新区块位置不动。验证：打开窗口设置目测分组标题与开关渲染正常。
- [x] 2.2 `ui/app.css` 增加分组标题样式，并核对 320×260 Settings 面板不纵向溢出（超出则微调面板高度或间距，见 design R3）。验证：打开设置页目测无溢出、无滚动异常。
- [x] 2.3 `ui/window.js`：启动时 `invoke('display_prefs')` 读取并回填开关勾选状态 + 写 `document.body.dataset.showChange`；开关 change 时经保存队列 `invoke('set_display_prefs', ...)`，以返回值为准回填。验证：切换开关后重启应用，勾选状态与列表显示保持。
- [x] 2.4 `ui/app.css` 增加 `body[data-show-change="false"]` 规则：隐藏 `.quote-notice` 与列头「24h」，`.quote-grid` 列模板切换为两列。验证：关闭开关后在 312×180 与 280×140 两种尺寸下列表无空列、价格列位置正常（design R1）。

## 3. 前端：列表渲染遵循开关

- [x] 3.1 `ui/watchlist.js`：`displayQuotes()` 中当开关关闭时行 aria-label 省略「24 小时涨跌」片段。验证：关闭开关后检查行 aria-label 不含涨跌幅文案，开启后恢复。

## 4. 集成验证

- [x] 4.1 手动验收全链路：默认显示涨跌幅 → 关闭开关（列表徽章与「24h」列头消失、设置页立即生效）→ 退出重开（保持隐藏）→ 重新开启恢复；期间到价提醒详情页现价条徽章始终显示。验证：对照 specs/display-preferences/spec.md 三条 Requirement 的全部 Scenario 逐条核对。
- [x] 4.2 `cargo test` 与前端加载无报错（devtools console 无新增错误）。验证：命令输出全绿。
