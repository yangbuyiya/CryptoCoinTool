# Windows 发版指南

在项目根目录的 `main` 分支执行发版命令。先提交本次要发布的代码，并确认工作区干净、本地包含 `origin/main` 的最新提交，且 Git 有推送权限。

## 发布下一个版本

```powershell
npm run release -- --dry-run
npm run release
```

第一条预览版本号和发布说明。第二条默认增加修订号，同步 npm、Cargo、Tauri 的版本和锁文件，根据 Git 提交生成 `release-notes/vX.Y.Z.md`，再将发版提交和新标签一起推送。推送标签会自动触发 GitHub Actions，无需本机安装或登录 `gh`。

要增加次版本，运行 `npm run release -- minor`。要增加主版本，运行 `npm run release -- major`。两条命令都可追加 `--dry-run`。

## 重发指定标签

开发测试期间，可把当前 `main` 的代码重发为指定的已有版本。把示例中的 `v0.1.1` 换成要重发的标签。

```powershell
npm run release -- --republish v0.1.1 --dry-run
npm run release -- --republish v0.1.1
```

重发会将版本文件同步到指定版本，重新生成发布说明，删除并重建该标签，再推送标签触发同一套工作流。工作流会更新同一条 Release 的安装包、签名、清单和说明。重发较早版本时，更新入口仍提供较高版本。

应用内更新只提示更高版本。已经安装同一版本的用户，可以从 Releases 下载重发的安装包并覆盖安装。[GitHub Releases](https://github.com/yangbuyiya/Crypto-Coin-Tool/releases)

## 确认发布结果

1. 在 Actions 打开目标标签对应的 `Windows Build and Release` 运行记录。确认 `release` 作业成功，包括公开更新地址校验。[Windows Build and Release](https://github.com/yangbuyiya/Crypto-Coin-Tool/actions/workflows/windows-release.yml)
2. 在 Release 页面确认 Windows x64 NSIS 安装包 `.exe`、对应的 `.exe.sig` 和 `latest.json` 均可下载。清单应指向本次发布的安装包，版本号应与标签一致。[GitHub Releases](https://github.com/yangbuyiya/Crypto-Coin-Tool/releases)
3. 从低于该版本、且已经支持应用内更新的 Windows 安装版打开「窗口设置 → 版本更新」。检查、下载并确认安装，重启后核对版本号、自选顺序和提醒。

## 失败恢复与测试包

- **Git 推送失败。** 如果脚本提示标签已在本地准备好，修复连接或凭据后执行原发版命令。重发时仍传入原标签。
- **标签已推送，Action 失败。** 打开对应运行查看失败步骤，修复临时故障后在该运行中点 **Re-run failed jobs**。若发版工作流或构建脚本已经在 `main` 上修好，可在 **Run workflow** 中选择 `main`，填写已有的 `release_tag`，继续用该标签对应的应用源码发版。若修复涉及应用代码，使用新版本发版，或在开发测试阶段按上面的命令重发标签。
- **只需测试包。** 在 **Run workflow** 中留空 `release_tag`，从运行结果下载 `tick-windows-x64-test`。测试包可手动安装。应用内更新使用正式签名版本。[Windows Build and Release](https://github.com/yangbuyiya/Crypto-Coin-Tool/actions/workflows/windows-release.yml)

## 维护签名和下载源

| 配置项 | 存放位置 | 用途 |
| --- | --- | --- |
| `TICK_UPDATER_PUBLIC_KEY` | GitHub Actions Variable | Tauri 更新公钥，写入正式安装包 |
| `TAURI_SIGNING_PRIVATE_KEY` | GitHub Actions Secret | 与公钥配对的签名私钥 |
| `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` | GitHub Actions Secret | 私钥有密码时填写 |
| `TICK_UPDATER_MIRROR_ORIGIN` | GitHub Actions Variable，可选 | 自有 HTTPS 镜像源站地址，只填协议和域名，可带端口 |

保管签名私钥，使已安装版本可以验证后续更新。维护者也可在 Windows 本机通过同名环境变量配置签名，使用已同步版本的源码生成发布附件。例如在 `0.1.2` 对应的源码目录中执行：

```powershell
node scripts/build-windows-release.mjs v0.1.2 release-notes/v0.1.2.md
```

配置镜像后，Action 会输出 `tick-windows-mirror` 附件。先将 `Crypto-Coin-Tool/releases/<标签>/` 中的安装包和签名上传到镜像。该标签是最新发布版本时，再上传 `Crypto-Coin-Tool/releases/latest/latest.json`。同标签重发时，更新清单前先确认镜像能下载到新附件。客户端优先查镜像，GitHub Releases 提供备用下载。

仓库实现见[发版脚本](../scripts/release.mjs)、[签名构建脚本](../scripts/build-windows-release.mjs)和[工作流配置](../.github/workflows/windows-release.yml)。
