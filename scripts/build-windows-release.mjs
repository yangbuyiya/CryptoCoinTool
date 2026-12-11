import { spawnSync } from 'node:child_process';
import { copyFileSync, mkdtempSync, mkdirSync, readFileSync, readdirSync, rmSync, rmdirSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const root = fileURLToPath(new URL('../', import.meta.url));
const readJson = path => JSON.parse(readFileSync(join(root, path), 'utf8'));
const [tag, notesFile] = process.argv.slice(2);
const version = /^v((?:0|[1-9]\d*)\.(?:0|[1-9]\d*)\.(?:0|[1-9]\d*))$/.exec(tag || '')?.[1];
const repository = process.env.GITHUB_REPOSITORY || 'yangbuyiya/Crypto-Coin-Tool';
const publicKey = process.env.TICK_UPDATER_PUBLIC_KEY?.trim();
const mirrorOrigin = process.env.TICK_UPDATER_MIRROR_ORIGIN?.trim();
const target = 'x86_64-pc-windows-msvc';

function requireRelease(condition, message) {
  if (!condition) throw new Error(message);
}

requireRelease(process.platform === 'win32', 'Windows 安装包必须在 Windows 上构建。');
requireRelease(version, '请使用正式版本号标签，如 v0.1.1。');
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

const temp = mkdtempSync(join(tmpdir(), 'tick-windows-release-'));
const overrideFile = join(temp, 'release.json');
try {
  const releaseBase = `https://github.com/${repository}/releases`;
  const githubEndpoint = `${releaseBase}/latest/download/latest.json`;
  const endpoints = mirror ? [new URL('latest/latest.json', mirror).href, githubEndpoint] : [githubEndpoint];
  writeFileSync(overrideFile, JSON.stringify({
    bundle: { createUpdaterArtifacts: true },
    plugins: { updater: { pubkey: publicKey, endpoints } },
  }));
  const build = spawnSync(process.execPath, [
    join(root, 'node_modules/@tauri-apps/cli/tauri.js'),
    'build', '--target', target, '--config', overrideFile, '--', '--locked',
  ], { cwd: root, stdio: 'inherit' });
  if (build.error) throw build.error;
  requireRelease(build.status === 0, 'Tauri 签名构建失败。');

  const targetDir = resolve(root, process.env.CARGO_TARGET_DIR || 'src-tauri/target');
  const bundle = join(targetDir, target, 'release', 'bundle', 'nsis');
  const installers = readdirSync(bundle).filter(name => name.endsWith(`_${version}_x64-setup.exe`));
  requireRelease(installers.length === 1, '发布目录里应恰好有一个 Windows x64 NSIS 安装包。');
  const [installer] = installers;
  const sigName = installer + '.sig';
  const signature = readFileSync(join(bundle, sigName), 'utf8').trim();
  const signed = Buffer.from(signature, 'base64').toString('utf8').split(/\r?\n/);
  const pub = Buffer.from(publicKey, 'base64').toString('utf8').trim().split(/\r?\n/);
  const signedComment = signed[2]?.split('\t') || [];
  const signatureKeyId = Buffer.from(signed[1] || '', 'base64').subarray(2, 10);
  const publicKeyId = Buffer.from(pub[1] || '', 'base64').subarray(2, 10);
  requireRelease(signatureKeyId.length === 8 && signatureKeyId.equals(publicKeyId), '安装包签名与应用内公钥不匹配。');
  requireRelease(signedComment.includes(`version:${version}`) && signedComment.includes(`file:${installer}`),
    'Tauri 签的版本或文件名与本次要发布的不一致。');

  // Publish the same filename GitHub will expose for NSIS names with spaces.
  const assetName = installer.replaceAll(' ', '.');
  requireRelease(/^[A-Za-z0-9_.-]+$/.test(assetName), 'Windows 发行资产名包含不支持的字符。');
  const output = join(root, 'dist', 'windows-release');
  mkdirSync(output, { recursive: true });
  const copyAssets = directory => {
    copyFileSync(join(bundle, installer), join(directory, assetName));
    copyFileSync(join(bundle, sigName), join(directory, assetName + '.sig'));
  };
  copyAssets(output);
  const manifest = {
    version,
    notes: notesFile ? readFileSync(resolve(root, notesFile), 'utf8').trim() : '',
    pub_date: new Date().toISOString(),
    platforms: {
      'windows-x86_64': {
        url: `${releaseBase}/download/${tag}/${assetName}`,
        signature,
      },
    },
  };
  const writeManifest = (path, contents) => writeFileSync(path, JSON.stringify(contents, null, 2) + '\n');
  writeManifest(join(output, 'latest.json'), manifest);
  if (mirror) {
    const mirrorOut = join(root, 'dist', 'windows-mirror', 'Crypto-Coin-Tool', 'releases');
    const mirrorVersion = join(mirrorOut, tag);
    const mirrorLatest = join(mirrorOut, 'latest');
    mkdirSync(mirrorVersion, { recursive: true });
    mkdirSync(mirrorLatest, { recursive: true });
    copyAssets(mirrorVersion);
    const mirroredAsset = {
      url: new URL(`${tag}/${assetName}`, mirror).href,
      signature,
    };
    writeManifest(join(mirrorLatest, 'latest.json'), {
      ...manifest, platforms: { 'windows-x86_64': mirroredAsset },
    });
  }
  console.log(`Signed Windows release staged in ${output}`);
} finally {
  rmSync(overrideFile, { force: true });
  rmdirSync(temp);
}
