# OKX 只读账户验收记录

2026-12-17 在 Windows x64 上验证。桌面回归使用隔离的测试配置及虚构数据，另行实连全球站公开标记价频道。未使用个人 API Key，未向真实私有接口发送请求，未核对实盘手机端的显示差异。

## 已完成

| 检查 | 结果 |
| --- | --- |
| `cargo test --manifest-path src-tauri/Cargo.toml --locked` | 97 项通过，9 项默认跳过。覆盖登录、校准、增量更新、乱序、正反向合约、双向持仓、掉线和权限变化 |
| `cargo test --manifest-path src-tauri/Cargo.toml --bin crypto-coin-tool account::wire::tests -- --include-ignored` | 10 项通过，包含真实 BTC 和 ETH 永续公开标记价及模拟私有登录、订阅、断流与心跳 |
| `npm run test:trend` | 60 项通过，含 16 项账户、首页多空显示、防截图和偏好测试 |
| Windows 防截图开关 | 通过 `GetWindowDisplayAffinity` 检查测试窗口。默认值为 0，开启后首页持仓和账户面板为 0x11，进入设置或关闭选项后恢复为 0。重启保留选择。开关的两种状态下任务栏缩略图均为中性占位 |
| `cargo test --manifest-path src-tauri/Cargo.toml --bin crypto-coin-tool account::vault::tests -- --include-ignored` | 6 项通过。随机 Windows 普通凭据完成保存、重新读取及删除，已确认删除后无法再读取 |
| `cargo test --manifest-path src-tauri/Cargo.toml --bin crypto-coin-tool taskbar_preview::tests -- --include-ignored` | 3 项通过。包含 Windows 桌面窗口管理器的真实缩略图调用 |
| `node scripts/desktop/dual-exchange.mjs` | 币安和 OKX 现货、搜索、提醒、K 线、趋势及重启恢复通过 |
| `node scripts/desktop/account.mjs src-tauri/target/debug/crypto-coin-tool.exe --native-vault` | 两种尺寸的首页多空行、空自选、双交易所、摘要定位、标记价实时变化、持仓展开与焦点、单侧平仓、部分及全部成交、策略明细、断流回退及恢复、清空过期金额、隐藏和换页通过。重启后验证仅本次和记住两种路径，清除了临时系统条目 |
| Windows 预览构建 | `cargo build --manifest-path src-tauri/Cargo.toml --release --features custom-protocol --locked` 成功。预览沿用上一版预览标识 `com.cryptocointool.okxpreview`，与已安装版隔离。确认构建产物不含模拟账户命令和样例数据 |
| Windows x64 测试版 1.0.2、1.0.3 | NSIS 和独立 EXE 构建成功，沿用 1.0.1 测试标识 `com.cryptocointool.okxaccounttest`。检查版本、发布命令及样例数据隔离，复制前后 SHA-256 一致，均未签名。未安装或启动用户配置下的测试版 |
| 代码检查 | OpenSpec 严格校验、`git diff --check` 和账户模块 rustfmt 检查通过。全仓 rustfmt 仍报告 desktop.rs、main.rs、updates.rs 和 widget_window.rs 中已有的排版差异 |

桌面测试基于带 `custom-protocol` 的调试版，使用独立应用标识和 WebView2 配置。模拟 API 返回体经实际客户端解码及权限判断。脚本在账户页向测试窗口请求 DWM 缩略图，确认获取中性占位，且现货事件、标题、提醒记录、浏览器存储和测试配置无虚构账户标记。未对外部录屏或其他软件的截屏行为作保证。

## 仍待 macOS 实机验证

凭据模块及其测试已在 Windows 上为 Apple Silicon 和 Intel 两个 macOS 目标单独通过 Rust 元数据编译。整应用跨平台检查缺少 macOS Objective-C 编译环境，无法在本机验证钥匙串弹窗、菜单栏和窗口保护。任务 7.3 保留未勾选状态。

1. 在 Mac 上运行本记录中的 `account::vault::tests` 命令，验证当前系统用户的钥匙串读写、删除与重新读取失败。
2. 用独立配置启动调试版，确保仅使用虚构凭据。可从仓库根目录执行以下命令。

```sh
npm run build:trend
export CRYPTO_COIN_TOOL_TEST_CONFIG="$(mktemp -d)/settings.json"
export CRYPTO_COIN_TOOL_DEMO=1 CRYPTO_COIN_TOOL_DEMO_ACCOUNT=1
export TAURI_CONFIG='{"identifier":"com.cryptocointool.test.okxaccount"}'
cargo run --manifest-path src-tauri/Cargo.toml --features custom-protocol
```

3. 验证默认关闭摘要、仅本次连接、主动记住、退出后用同一临时目录重新启动、首次查看重新验权，以及钥匙串拒绝访问时的提示。
4. 快速隐藏再恢复、最小化、切换模式，核对原面板和密码输入未重现。检查应用生成的预览、菜单栏、通知、悬停卡、日志和配置均无测试账户标记。
5. 点击「断开并忘记」，确认本次测试的随机条目已从钥匙串删除，重启不能自动恢复。记录系统版本和结果后再更新任务 7.3。
