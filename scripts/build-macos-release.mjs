import { spawnSync } from 'node:child_process';
import { copyFileSync, mkdtempSync, mkdirSync, readFileSync, readdirSync, rmSync, rmdirSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { basename, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

// macOS 发布脚本：构建 aarch64/x86_64 两个架构的签名更新产物（.app.tar.gz）与
// 首次安装用的 DMG，生成 latest.json 的 darwin-* 条目。与 build-windows-release.mjs
// 写同一个发行页的 latest.json：本脚本只写 darwin 平台键，工作流的发布步骤
// 负责与现有 manifest 合并，两个平台互不覆盖。
const root = fileURLToPath(new URL('../', import.meta.url));
const readJson = path => JSON.parse(readFileSync(join(root, path), 'utf8'));
const [tag, notesFile, ...targetArgs] = process.argv.slice(2);
const version = /^v((?:0|[1-9]\d*)\.(?:0|[1-9]\d*)\.(?:0|[1-9]\d*))$/.exec(tag || '')?.[1];
const repository = process.env.GITHUB_REPOSITORY || 'yangbuyiya/Crypto-Coin-Tool';
const publicKey = process.env.TICK_UPDATER_PUBLIC_KEY?.trim();
const mirrorOrigin = process.env.TICK_UPDATER_MIRROR_ORIGIN?.trim();
const targets = targetArgs.length > 0 ? targetArgs : ['aarch64-apple-darwin', 'x86_64-apple-darwin'];
const validTargets = targets.every(value => /^(aarch64|x86_64)-apple-darwin$/.test(value));

function requireRelease(condition, message) {
  if (!condition) throw new Error(message);
}

requireRelease(process.platform === 'darwin', 'macOS 发布包必须在 macOS 上构建。');
requireRelease(version, '请使用正式版本号标签，如 v0.1.3。');
requireRelease(validTargets, '构建目标只能是 aarch64-apple-darwin 或 x86_64-apple-darwin。');
requireRelease(/^[\w.-]+\/[\w.-]+$/.test(repository), 'GitHub 仓库名格式无效。');
requireRelease(publicKey && process.env.TAURI_SIGNING_PRIVATE_KEY?.trim(), '请先配置 TICK 更新公钥（TICK_UPDATER_PUBLIC_KEY）和 Tauri 签名私钥（TAURI_SIGNING_PRIVATE_KEY）。');
let mirror;
if (mirrorOrigin) {
  const url = new URL(mirrorOrigin);
  requireRelease(url.protocol === 'https:' && !url.username && !url.password
    && url.pathname === '/' && !url.search && !url.hash, '镜像地址必须是 HTTPS 源，且不能带路径、凭据、查询或片段。');
  mirror = new URL('/Crypto-Coin-Tool/releases/', url);
}
const tauri = readJson('src-tauri/tauri.conf.json');
const cargo = readFileSync(join(root, 'src-tauri/Cargo.toml'), 'utf8');
const cargoLock = readFileSync(join(root, 'src-tauri/Cargo.lock'), 'utf8');
const npmLock = readJson('package-lock.json');
const versions = [
  tauri.version,
  readJson('package.json').version,
  npmLock.version,
  npmLock.packages[''].version,
  /^version = "([^"]+)"/m.exec(cargo)?.[1],
  /^name = "crypto-coin-tool"\r?\nversion = "([^"]+)"/m.exec(cargoLock)?.[1],
];
requireRelease(versions.every(value => value === version), '发布标签必须与 Tauri、Cargo 和 npm 的版本号一致。');

const temp = mkdtempSync(join(tmpdir(), 'tick-macos-release-'));
const overrideFile = join(temp, 'release.json');
try {
  const releaseBase = `https://github.com/${repository}/releases`;
  const githubEndpoint = `${releaseBase}/latest/download/latest.json`;
  const endpoints = mirror ? [new URL('latest/latest.json', mirror).href, githubEndpoint] : [githubEndpoint];
  writeFileSync(overrideFile, JSON.stringify({
    bundle: { createUpdaterArtifacts: true },
    plugins: { updater: { pubkey: publicKey, endpoints } },
  }));

  const targetDir = resolve(root, process.env.CARGO_TARGET_DIR || 'src-tauri/target');
  const assets = [];
  for (const target of targets) {
    // tauri 的产物命名后缀与三元组不同：aarch64 → aarch64，x86_64 → x64。
    const dmgArch = target === 'aarch64-apple-darwin' ? 'aarch64' : 'x64';
    const build = spawnSync(process.execPath, [
      join(root, 'node_modules/@tauri-apps/cli/tauri.js'),
      // 项目配置里的 bundle.targets 是 ["nsis"]，必须显式指定 macOS 目标，
      // 否则 tauri 在 macOS 上不打任何 macOS 产物。
      'build', '--target', target, '--bundles', 'app', 'dmg', '--config', overrideFile, '--', '--locked',
    ], { cwd: root, stdio: 'inherit' });
    if (build.error) throw build.error;
    requireRelease(build.status === 0, `Tauri 签名构建失败（${target}）。`);

    const macosBundle = join(targetDir, target, 'release', 'bundle', 'macos');
    const artifacts = readdirSync(macosBundle).filter(name => name.endsWith('.app.tar.gz'));
    requireRelease(artifacts.length === 1, `目录里应恰好有一个 macOS 更新产物（${target}）。`);
    const [artifact] = artifacts;
    const sigName = artifact + '.sig';
    const signature = readFileSync(join(macosBundle, sigName), 'utf8').trim();
    const signed = Buffer.from(signature, 'base64').toString('utf8').split(/\r?\n/);
    const pub = Buffer.from(publicKey, 'base64').toString('utf8').trim().split(/\r?\n/);
    const signedComment = signed[2]?.split('\t') || [];
    const signatureKeyId = Buffer.from(signed[1] || '', 'base64').subarray(2, 10);
    const publicKeyId = Buffer.from(pub[1] || '', 'base64').subarray(2, 10);
    requireRelease(signatureKeyId.length === 8 && signatureKeyId.equals(publicKeyId), '更新产物签名与应用内公钥不匹配。');
    requireRelease(signedComment.includes(`version:${version}`) && signedComment.includes(`file:${artifact}`),
      'Tauri 签的版本或文件名与本次要发布的不一致。');

    const dmgBundle = join(targetDir, target, 'release', 'bundle', 'dmg');
    const disks = readdirSync(dmgBundle).filter(name => name.endsWith(`_${version}_${dmgArch}.dmg`));
    requireRelease(disks.length === 1, `发布目录里应恰好有一个 macOS ${dmgArch} DMG。`);
    const [disk] = disks;

    // 与 Windows 相同处理：发行资产名去掉空格，避免 GitHub 下载地址被转义。
    // 两个架构的更新产物本地名相同，必须加架构后缀，否则后者覆盖前者。
    const assetName = artifact.replaceAll(' ', '.').replace('.app.tar.gz', `_${dmgArch}.app.tar.gz`);
    requireRelease(/^[A-Za-z0-9_.-]+$/.test(assetName), 'macOS 发行资产名包含不支持的字符。');
    const diskName = disk.replaceAll(' ', '.');
    requireRelease(/^[A-Za-z0-9_.-]+$/.test(diskName), 'macOS 发行资产名包含不支持的字符。');
    assets.push({
      target,
      platform: `darwin-${target.split('-')[0]}`,
      signature,
      assetName,
      diskName,
      artifactPath: join(macosBundle, artifact),
      sigPath: join(macosBundle, sigName),
      diskPath: join(dmgBundle, disk),
    });
  }

  const stagedNames = assets.map(asset => asset.assetName).concat(assets.map(asset => asset.diskName));
  requireRelease(new Set(stagedNames).size === stagedNames.length, '发行资产名在多目标间冲突：' + stagedNames.join(', '));

  const output = join(root, 'dist', 'macos-release');
  mkdirSync(output, { recursive: true });
  const platforms = {};
  for (const asset of assets) {
    copyFileSync(asset.artifactPath, join(output, asset.assetName));
    copyFileSync(asset.sigPath, join(output, asset.assetName + '.sig'));
    copyFileSync(asset.diskPath, join(output, asset.diskName));
    platforms[asset.platform] = {
      url: `${releaseBase}/download/${tag}/${asset.assetName}`,
      signature: asset.signature,
    };
  }
  const manifest = {
    version,
    notes: notesFile ? readFileSync(resolve(root, notesFile), 'utf8').trim() : '',
    pub_date: new Date().toISOString(),
    platforms,
  };
  const writeManifest = (path, contents) => writeFileSync(path, JSON.stringify(contents, null, 2) + '\n');
  writeManifest(join(output, 'latest.json'), manifest);
  if (mirror) {
    const mirrorOut = join(root, 'dist', 'macos-mirror', 'Crypto-Coin-Tool', 'releases');
    const mirrorVersion = join(mirrorOut, tag);
    const mirrorLatest = join(mirrorOut, 'latest');
    mkdirSync(mirrorVersion, { recursive: true });
    mkdirSync(mirrorLatest, { recursive: true });
    const mirroredPlatforms = {};
    for (const asset of assets) {
      copyFileSync(asset.artifactPath, join(mirrorVersion, asset.assetName));
      copyFileSync(asset.sigPath, join(mirrorVersion, asset.assetName + '.sig'));
      copyFileSync(asset.diskPath, join(mirrorVersion, asset.diskName));
      mirroredPlatforms[asset.platform] = {
        url: new URL(`${tag}/${asset.assetName}`, mirror).href,
        signature: asset.signature,
      };
    }
    writeManifest(join(mirrorLatest, 'latest.json'), {
      ...manifest, platforms: mirroredPlatforms,
    });
  }
  console.log(`Signed macOS release staged in ${output} for ${assets.map(asset => asset.platform).join(', ')}`);
  console.log(`Updater artifact names: ${assets.map(asset => asset.assetName).join(', ')}`);
  console.log(`DMG names: ${assets.map(asset => asset.diskName).join(', ')}`);
} finally {
  rmSync(overrideFile, { force: true });
  rmdirSync(temp);
}
