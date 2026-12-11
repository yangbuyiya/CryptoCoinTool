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

requireRelease(process.platform === 'darwin', 'macOS release builds require macOS.');
requireRelease(version, 'Use a stable version tag such as v0.1.3.');
requireRelease(validTargets, 'Targets must be aarch64-apple-darwin or x86_64-apple-darwin.');
requireRelease(/^[\w.-]+\/[\w.-]+$/.test(repository), 'Invalid GitHub repository name.');
requireRelease(publicKey && process.env.TAURI_SIGNING_PRIVATE_KEY?.trim(), 'Configure the TICK updater public key and Tauri signing private key.');
let mirror;
if (mirrorOrigin) {
  const url = new URL(mirrorOrigin);
  requireRelease(url.protocol === 'https:' && !url.username && !url.password
    && url.pathname === '/' && !url.search && !url.hash, 'The mirror must be an HTTPS origin without a path, credentials, query or fragment.');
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
requireRelease(versions.every(value => value === version), 'Release tag must match the Tauri, Cargo and npm versions.');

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
    const build = spawnSync(process.execPath, [
      join(root, 'node_modules/@tauri-apps/cli/tauri.js'),
      'build', '--target', target, '--config', overrideFile, '--', '--locked',
    ], { cwd: root, stdio: 'inherit' });
    if (build.error) throw build.error;
    requireRelease(build.status === 0, `Signed Tauri build failed for ${target}.`);

    const macosBundle = join(targetDir, target, 'release', 'bundle', 'macos');
    const artifacts = readdirSync(macosBundle).filter(name => name.endsWith('.app.tar.gz'));
    requireRelease(artifacts.length === 1, `Expected one macOS updater artifact for ${target}.`);
    const [artifact] = artifacts;
    const sigName = artifact + '.sig';
    const signature = readFileSync(join(macosBundle, sigName), 'utf8').trim();
    const signed = Buffer.from(signature, 'base64').toString('utf8').split(/\r?\n/);
    const pub = Buffer.from(publicKey, 'base64').toString('utf8').trim().split(/\r?\n/);
    const signedComment = signed[2]?.split('\t') || [];
    const signatureKeyId = Buffer.from(signed[1] || '', 'base64').subarray(2, 10);
    const publicKeyId = Buffer.from(pub[1] || '', 'base64').subarray(2, 10);
    requireRelease(signatureKeyId.length === 8 && signatureKeyId.equals(publicKeyId), 'Updater artifact signature must match the public key in the application.');
    requireRelease(signedComment.includes(`version:${version}`) && signedComment.includes(`file:${artifact}`),
      'Tauri must sign the exact version and updater artifact that are being published.');

    const dmgBundle = join(targetDir, target, 'release', 'bundle', 'dmg');
    const disks = readdirSync(dmgBundle).filter(name => name.endsWith(`_${version}_${target.split('-')[0]}.dmg`));
    requireRelease(disks.length === 1, `Expected one macOS ${target.split('-')[0]} DMG for the release.`);
    const [disk] = disks;

    // 与 Windows 相同处理：发行资产名去掉空格，避免 GitHub 下载地址被转义。
    const assetName = artifact.replaceAll(' ', '.');
    requireRelease(/^[A-Za-z0-9_.-]+$/.test(assetName), 'Unsupported macOS release asset name.');
    const diskName = disk.replaceAll(' ', '.');
    requireRelease(/^[A-Za-z0-9_.-]+$/.test(diskName), 'Unsupported macOS release asset name.');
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
