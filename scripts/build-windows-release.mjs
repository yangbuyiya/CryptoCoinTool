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

requireRelease(process.platform === 'win32', 'Windows installer builds require Windows.');
requireRelease(version, 'Use a stable version tag such as v0.1.1.');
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
  requireRelease(build.status === 0, 'Signed Tauri build failed.');

  const targetDir = resolve(root, process.env.CARGO_TARGET_DIR || 'src-tauri/target');
  const bundle = join(targetDir, target, 'release', 'bundle', 'nsis');
  const installers = readdirSync(bundle).filter(name => name.endsWith(`_${version}_x64-setup.exe`));
  requireRelease(installers.length === 1, 'Expected one Windows x64 NSIS installer for the release.');
  const [installer] = installers;
  const sigName = installer + '.sig';
  const signature = readFileSync(join(bundle, sigName), 'utf8').trim();
  const signed = Buffer.from(signature, 'base64').toString('utf8').split(/\r?\n/);
  const pub = Buffer.from(publicKey, 'base64').toString('utf8').trim().split(/\r?\n/);
  const signedComment = signed[2]?.split('\t') || [];
  const signatureKeyId = Buffer.from(signed[1] || '', 'base64').subarray(2, 10);
  const publicKeyId = Buffer.from(pub[1] || '', 'base64').subarray(2, 10);
  requireRelease(signatureKeyId.length === 8 && signatureKeyId.equals(publicKeyId), 'Installer signature must match the public key in the application.');
  requireRelease(signedComment.includes(`version:${version}`) && signedComment.includes(`file:${installer}`),
    'Tauri must sign the exact version and installer that are being published.');

  // Publish the same filename GitHub will expose for NSIS names with spaces.
  const assetName = installer.replaceAll(' ', '.');
  requireRelease(/^[A-Za-z0-9_.-]+$/.test(assetName), 'Unsupported Windows release asset name.');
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
