# Tasks

## 1. HTML：设置对话框重排为菜单 + 子视图

- [x] 1.1 `ui/index.html`：`#settings-dialog` 内重排为四个 section——首页菜单（「通用 ›」「显示 ›」「版本更新 ›」三行菜单 + 菜单行黄点元素 + 底部「触发记录/退出应用」操作行）、「通用」（置顶/不透明度滑条/全局不透明度/自由缩放/窗口尺寸 + 原注释）、「显示」（24h 涨跌幅开关行）、「版本更新」（原更新区块整体迁入，元素 id 全部保留）。每个子视图带 `detail-head` 风格的「‹ 返回」按钮。验证：打开设置目测首页菜单渲染，子视图默认隐藏。
- [x] 1.2 确认 `#open-history`、`#exit-window` 按钮及 `data-close` 关闭按钮均在且事件目标不变。验证：触发记录、退出应用、右上角 × 均可点。

## 2. CSS 与面板尺寸

- [x] 2.0 `src-tauri/src/widget_window.rs`：`Panel::Settings` 尺寸 260 → 290（design D6）。验证：打开设置窗口高度变为 290。
- [x] 2.1 `ui/app.css`：新增菜单行样式（行高、`›` 指示、悬停态）与黄点公共选择器（现 `#open-settings[data-update]::after` 扩展为含菜单行的公共规则）。验证：首页菜单行渲染正常、有新版时菜单行出现黄点。
- [x] 2.2 子视图布局：section 高度 100%、更新页说明区 `flex:1; overflow:auto`（取代原高度限制）、底部操作行贴底固定；核对「通用」页（5 项 + 滑条）与「显示」页在 320×290 内无需滚动（可压缩子页行距，design R4）。验证：逐页目测无滚动条、无溢出。

## 3. JS：设置视图导航

- [x] 3.1 `ui/window.js`：实现 `showView(name)`（切换四个 section `hidden`，见 design D2）；菜单项点击进入子视图并 `focus()` 返回按钮，「‹ 返回」回首页并 `focus()` 回对应菜单项；对话框 close 时重置回首页并收起 `#update-details`；将进入更新子视图的能力暴露给 `updates.js`（design R2 的 viewNotes 联动）。验证：点菜单进出三页、Tab 键焦点可达、关闭重开显示首页。
- [x] 3.2 核对 `window.js` 其余逻辑（置顶/透明度/全局不透明度/自由缩放/尺寸/涨跌幅开关的读写保存）在新 DOM 位置下不受影响。验证：切换各项设置均生效并持久化。

## 4. JS：更新页联动

- [x] 4.1 `ui/updates.js`：`render()` 中 `available` 分支增加 toggle 首页菜单行的 `data-update` 属性（design D4）；确认状态机其余逻辑零改动（按钮文案映射、静默检查、进度、横幅行为原样）。验证：dev 模式下触发一次检查更新，黄点两处同步、各状态文案正确。
- [x] 4.2 核对 `updates.js` 启动时按 id 查询的元素在隐藏 section 内仍可读写，横幅「查看更新说明」能经 viewNotes 流程落到更新子视图（design R1/R2）。验证：启动后不进更新页，检查更新状态写入无误。

## 5. 集成验收

- [x] 5.1 `npm run dev` 手动验收，对照 specs 全部 Scenario：首页菜单无滚动、三页进出与焦点、关闭重置、更新页三状态（可更新/下载中/检查失败）、黄点双层、涨跌幅开关与持久化不受影响。验证：逐条勾对 `specs/settings-navigation/spec.md` 与 `specs/display-preferences/spec.md`。
- [x] 5.2 `cargo test` 全绿（确认 Rust 侧无回归）+ devtools console 无新增错误。验证：命令输出全绿。
