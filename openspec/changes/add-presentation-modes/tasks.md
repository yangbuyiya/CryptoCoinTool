# Tasks

## 1. 配置与数据模型（Rust）

- [x] 1.1 `store.rs`：新增 `Presentation` 枚举（`Default`/`Subtle`/`Strip`/`Trace`，camelCase 序列化，带 `is_stealth()` 与基准尺寸方法）；`DisplayPrefs` 增加 `presentation` 字段；`WindowSettings` 增加 `boss_hotkey` 字段；为序列化默认值与旧 v3 配置兼容补单元测试
- [x] 1.2 `market.rs`：`Market` 为每个币维护最近 48 个价格点的环形缓存，在 `accept` 与 `demo_update` 追加；补缓存上限的单元测试
- [x] 1.3 `quotes.rs`：`Row` 增加 `spark: Option<Vec<f64>>`，仅在非默认模式下填充

## 2. 窗口与面板（Rust）

- [x] 2.1 `widget_window.rs`：`Panel` 增加 `Card`；`set_panel` 增加可选 `size` 参数；非默认模式下其它面板与卡片按右上角对齐；非默认模式不写回 `config.window`（`persist_current_position`、`save_before_exit`）；启动时按模式基准尺寸放置；`fit_presentation` 命令（仅行情主面板生效、右上角不动、夹紧到工作区）；非默认模式 `set_resizable(false)`/`set_shadow(false)`；`set_quote_preset` 在非默认模式报错
- [x] 2.2 对齐与夹紧计算的单元测试（右上角对齐、工作区溢出、最小尺寸）

## 3. 静默与托盘（Rust）

- [x] 3.1 `desktop.rs`：`is_stealth()` 时跳过系统通知（`delivery` 记 `None`，`alerts-changed` 照发）；托盘菜单新增「展示模式」子菜单（四个模式）与「隐藏小窗」；补静默判定的单元测试
- [x] 3.2 `main.rs`：静默时窗口标题固定为 `APP_TITLE`（不走 `quotes::summary`）；`taskbar_preview::update` 传入 `neutral` 标记
- [x] 3.3 `taskbar_preview.rs`：`Preview` 增加 `neutral` 标记，缩略图只画应用名与恢复提示（改动保持最小）

## 4. 老板键（Rust）

- [x] 4.1 `Cargo.toml` 引入 `tauri-plugin-global-shortcut`，经代理 `cargo fetch` 拉取（另修复：`tauri.macos.conf.json` 启用了 `macOSPrivateApi` 但依赖缺 `macos-private-api` feature，导致 Mac 上 cargo 无法编译）
- [x] 4.2 `main.rs`：注册插件；`set_boss_hotkey(Option<String>)` 命令（先注销旧键再注册新键，失败返回错误并保留旧值；`None` 表示注销且不保存）；快捷键触发时在「最小化窗口」与「恢复并置顶」间切换；补快捷键解析的单元测试（注意：global-hotkey 的修饰键是 `Ctrl`/`Alt`/`Cmd`/`Super`/`CmdOrCtrl`，无 `Meta` 记号，macOS 上 `CmdOrCtrl` 解析为 `Super`）
- [x] 4.3 `set_presentation` 命令：写配置、更新静默状态、发 `presentation-changed` 事件、重建托盘菜单

## 5. 前端管理器与模式（`ui/presentation/`）

- [x] 5.1 `index.mjs`：模式注册表与按需加载、`data-presentation` 切换、报价事件转发（含主动 `quote_snapshot` 兜底：首帧广播可能早于模块注册监听）、悬停卡片状态机（220ms 延迟、命中区扩展、与对话框互斥、老板键隐藏时复位）、尺寸申报（`setTimeout(0)` 合并、`scrollWidth` 兜底溢出）、空态与「+N」、未读标记（监听 `alerts-changed`）、老板键事件
- [x] 5.2 `modes/subtle.mjs`：单行紧凑看板（币种 + 价格 + 涨跌幅），最多 3 行
- [x] 5.3 `modes/strip.mjs`：细条（全部自选并排显示无千分位价格，数字下方短线表涨跌幅度，滚轮/单击切换价格↔涨跌幅并存 localStorage）
- [x] 5.4 `modes/trace.mjs`：痕迹（全部自选并排的 48 点微缩走势线，只有方向没有数字，单色无红绿）
- [x] 5.5 `modes/default.mjs`：仅元信息声明（不接管渲染）
- [x] 5.6 `card.mjs`：悬停卡片（全部自选、走势线、点击进详情、空态入口）；`dom.mjs` 极小构建助手（含 SVG 命名空间）
- [x] 5.7 `sparkline.mjs`：48 点走势线渲染（纯函数可被 node:test 导入）
- [x] 5.8 `presentation.css`：三种模式收起态与卡片样式、`:root:not([data-presentation="default"])` 隐藏默认子元素、琥珀色过期态、设置页竖排分段

## 6. 设置入口（前端）

- [x] 6.1 `index.html`：显示子页新增「展示模式」分段按钮（默认/低调/隐身条/痕迹）与「老板键」录制行；`presentation.css` 的 `<link>`；`ui/presentation/index.mjs` 的 `<script type="module">`
- [x] 6.2 `window.js`：`saveDisplay` 提交带上当前 `presentation`（避免重置）；展示模式分段按钮由 `presentation-changed` 同步；老板键录制调用 `set_boss_hotkey` 并显示占用错误；非默认模式禁用自由缩放与窗口尺寸控件

## 7. 测试与验收

- [x] 7.1 Rust：`cargo test --manifest-path src-tauri/Cargo.toml --features custom-protocol` 通过（30 通过；`updates` 的 2 个失败为原有问题：bundle targets 仅 nsis，macOS 本机无法满足，与本次改动无关）
- [x] 7.2 Node：新增 `scripts/tests/presentation.test.mjs`（sparkline 路径与色调、隐身条涨跌幅度、痕迹走势坐标）；`npm run test:trend` 全部通过
- [x] 7.3 无头 Chrome + mock `window.__TAURI__` 的前端集成验证：七种场景（strip/trace/subtle/卡片展开/空态/切换 trace/切换 default）调用链与 DOM 全部符合设计；发现并修复三处问题（初始快照竞态、`replaceChildren` 的 null/数组参数、320 宽面板分段按钮溢出）；截图留档后已删除临时文件
- [x] 7.4 Windows 交叉检查：不可行——rustup 目标已装、feature 白名单检查可用 `TAURI_CONFIG='{"app":{"macOSPrivateApi":true}}'` 环境变量对齐通过，但 tauri-winres 需要 `llvm-rc`（Windows 资源编译器）本机缺失，build script 无法完成；Windows 专用代码（任务栏缩略图、透明/描边、托盘、全局快捷键）待实机验证

## 8. 文档

- [x] 8.1 README.md 与 README.en-US.md：功能特性补充四种展示模式、悬停卡片、老板键、静默提醒
- [x] 8.2 `openspec` 提案任务全部完成后核对 proposal/design/spec 与实现一致（含三处偏差补齐：卡片底部主题/提醒/设置入口、strip/trace 未读点与收起态闪烁、悬停卡片走势线措辞「48 个价格点」）
