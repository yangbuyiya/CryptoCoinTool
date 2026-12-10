import { spawnSync } from 'node:child_process';
import { existsSync, mkdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const root = fileURLToPath(new URL('../', import.meta.url));
const main = 'refs/heads/main';
const versionPattern = /^(0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)$/;
const versionFiles = new Map([
  ['package.json', [/^(  "version":\s*")([^"]+)(")/m]],
  ['package-lock.json', [
    /^(  "version":\s*")([^"]+)(")/m,
    /^(    "": \{\r?\n      "name": "crypto-coin-tool",\r?\n      "version":\s*")([^"]+)(")/m,
  ]],
  ['src-tauri/tauri.conf.json', [/^(  "version":\s*")([^"]+)(")/m]],
  ['src-tauri/Cargo.toml', [/^(\[package\]\r?\nname = "crypto-coin-tool"\r?\nversion = ")([^"]+)(")/m]],
  ['src-tauri/Cargo.lock', [/^(name = "crypto-coin-tool"\r?\nversion = ")([^"]+)(")/m]],
]);

function git(...args) {
  const result = spawnSync('git', args, { cwd: root, encoding: 'utf8', stdio: ['ignore', 'pipe', 'inherit'] });
  if (result.error) throw result.error;
  if (result.status !== 0) throw new Error(`Git 命令执行失败（git ${args[0]}）`);
  return result.stdout.trim();
}

function compareVersions(a, b) {
  return a[0] - b[0] || a[1] - b[1] || a[2] - b[2];
}

function parseVersion(version) {
  const match = versionPattern.exec(version);
  if (!match || match[0] !== version) return undefined;
  const parts = match.slice(1).map(Number);
  return parts.every(Number.isSafeInteger) ? parts : undefined;
}

function loadVersions() {
  const files = [...versionFiles].map(([path, fields]) => ({
    path, fields, before: readFileSync(join(root, path), 'utf8'),
  }));
  const version = files[0].fields[0].exec(files[0].before)?.[2];
  if (!parseVersion(version)) throw new Error('package.json 需要有效的正式版本号。');
  for (const { path, fields, before } of files) {
    if (fields.some(field => field.exec(before)?.[2] !== version)) {
      throw new Error(`${path} 的版本与 package.json 不一致，或找不到预期的版本字段。`);
    }
  }
  return { files, version };
}

function releaseNotes(tag, subjects) {
  const groups = { feat: [], fix: [], perf: [], other: [] };
  for (const subject of subjects) {
    const match = /^(feat|fix|perf)(?:\([^)]*\))?!?:\s+(.+)$/.exec(subject);
    const description = (match?.[2] ?? subject).replace(/[<>&]/g, character => ({
      '<': '&lt;', '>': '&gt;', '&': '&amp;',
    })[character]);
    groups[match?.[1] ?? 'other'].push(description);
  }
  const lines = [`# 刻度 TICK ${tag}`];
  for (const [kind, label] of [['feat', '新增功能'], ['fix', '问题修复'], ['perf', '性能优化'], ['other', '其他改动']]) {
    if (groups[kind].length) lines.push('', `## ${label}`, '', ...groups[kind].map(subject => `- ${subject}`));
  }
  lines.push('', '## 安装与更新', '',
    'Windows x64 提供 NSIS 安装包。已安装支持应用内更新的版本可在设置中检查更新。', '');
  return lines.join('\n');
}

function prepareCommit(head, tag, files, notesPath, notes, replacedTag) {
  const version = tag.slice(1);
  const changes = files.map(({ path, fields, before }) => ({
    path,
    before,
    after: fields.reduce((content, field) =>
      content.replace(field, (_, prefix, _version, suffix) => prefix + version + suffix), before),
  }));
  const notePath = join(root, notesPath);
  const beforeNotes = existsSync(notePath) ? readFileSync(notePath, 'utf8') : undefined;
  mkdirSync(dirname(notePath), { recursive: true });
  const written = [];
  const paths = [...files.map(file => file.path), notesPath];
  try {
    for (const change of changes) {
      writeFileSync(join(root, change.path), change.after);
      written.push(change);
    }
    writeFileSync(notePath, notes, { flag: beforeNotes === undefined ? 'wx' : 'w' });
    written.push({ path: notesPath, before: beforeNotes, after: notes });
    git('add', '--', ...paths);
    const message = replacedTag
      ? ['--allow-empty', '-m', `chore(republish): ${tag}`, '-m', `Replaces-Tag: ${replacedTag}`]
      : ['-m', `chore(release): ${tag}`];
    git('commit', '--only', ...message, '--', ...paths);
  } catch (error) {
    if (written.length && git('rev-parse', 'HEAD') === head) {
      git('reset', '--quiet', 'HEAD', '--', ...written.map(change => change.path));
      for (const { path, before, after } of written) {
        const file = join(root, path);
        if (readFileSync(file, 'utf8') !== after) continue;
        if (before === undefined) rmSync(file);
        else writeFileSync(file, before);
      }
    }
    throw error;
  }
}

function release() {
  const args = process.argv.slice(2);
  const modes = args.filter(arg => arg !== '--dry-run');
  const reissue = modes[0] === '--republish';
  const requestedTag = reissue ? modes[1] : undefined;
  const component = ['major', 'minor', 'patch'].indexOf(modes[0] ?? 'patch');
  const dryRun = args.includes('--dry-run');
  if (reissue ? modes.length !== 2 || !requestedTag?.startsWith('v') || !parseVersion(requestedTag.slice(1))
    : component < 0 || modes.length > 1) {
    throw new Error('用法：npm run release -- [patch|minor|major | --republish vX.Y.Z] [--dry-run]');
  }
  if (git('symbolic-ref', '--short', 'HEAD') !== 'main' || git('status', '--porcelain')) {
    throw new Error('请在工作区干净的 main 分支执行发版。');
  }
  const { files, version } = loadVersions();
  const head = git('rev-parse', 'HEAD');
  const currentTag = `v${version}`;
  const currentNotes = `release-notes/${currentTag}.md`;
  const headSubject = git('log', '-1', '--format=%s');
  const prepared = headSubject === `chore(release): ${currentTag}`
    && existsSync(join(root, currentNotes));

  if (dryRun && prepared) {
    console.log(readFileSync(join(root, currentNotes), 'utf8'));
    return;
  }
  const remote = dryRun ? new Map() : new Map(
    git('ls-remote', '--refs', 'origin', main, 'refs/tags/v*')
      .split('\n').filter(Boolean).map(line => line.split(/\s+/).reverse()),
  );
  if (!dryRun) {
    const upstream = remote.get(main);
    if (!upstream) throw new Error('origin 上找不到 main。');
    git('merge-base', '--is-ancestor', upstream, head);
  }

  if (reissue) {
    republish(requestedTag, dryRun, remote, head, headSubject, files, version);
    return;
  }

  if (prepared) {
    const ref = `refs/tags/${currentTag}`;
    const localTag = git('tag', '--list', currentTag);
    if (localTag && git('rev-parse', `${ref}^{commit}`) !== head) {
      throw new Error(`${currentTag} 已指向其他提交。`);
    }
    if (remote.has(ref)) {
      if (localTag && remote.get(ref) === git('rev-parse', ref) && remote.get(main) === head) {
        console.log(`${currentTag} 已推送。已有新改动后可再次发版。`);
        return;
      }
      throw new Error(`远端标签 ${currentTag} 已存在，请核对其提交。`);
    }
    if (!localTag) git('tag', '-a', currentTag, '-m', `刻度 TICK ${currentTag}`);
    pushRelease(currentTag);
    return;
  }

  const tags = git('tag', '--merged', 'HEAD', '--sort=-version:refname').split('\n');
  const lastTag = tags.find(tag => tag.startsWith('v') && parseVersion(tag.slice(1)));
  let values = parseVersion(version);
  const stableTags = [...tags, ...remote.keys()].map(ref => ref.replace(/^refs\/tags\//, ''));
  for (const tag of stableTags) {
    const candidate = tag.startsWith('v') && parseVersion(tag.slice(1));
    if (candidate && compareVersions(candidate, values) > 0) values = candidate;
  }
  const next = values.map((value, index) => index > component ? 0 : value + Number(index === component)).join('.');
  if (!parseVersion(next)) throw new Error('下一个版本超出支持的范围。');
  const tag = `v${next}`;
  if (git('tag', '--list', tag) || remote.has(`refs/tags/${tag}`)) {
    throw new Error(`标签 ${tag} 已存在。`);
  }
  const range = lastTag ? `${lastTag}..HEAD` : 'HEAD';
  const subjects = git('log', '--no-merges', '--format=%s', range).split('\n').filter(Boolean);
  if (!subjects.length) throw new Error('自上个版本以来没有可发布的提交。');
  const notesPath = `release-notes/${tag}.md`;
  if (existsSync(join(root, notesPath))) throw new Error(`${notesPath} 已存在。`);
  const notes = releaseNotes(tag, subjects);
  console.log(`${version} → ${next}，发布说明写入 ${notesPath}`);
  console.log(notes);
  if (dryRun) return;

  prepareCommit(head, tag, files, notesPath, notes);
  git('tag', '-a', tag, '-m', `刻度 TICK ${tag}`);
  pushRelease(tag);
}

function republish(tag, dryRun, remote, head, headSubject, files, version) {
  const ref = `refs/tags/${tag}`;
  const remoteTag = remote.get(ref);
  const localTag = git('tag', '--list', tag) ? git('rev-parse', ref) : undefined;
  const notesPath = `release-notes/${tag}.md`;
  const alreadyPushed = remoteTag && remoteTag === localTag && git('rev-parse', `${ref}^{commit}`) === head;
  const prepared = headSubject === `chore(republish): ${tag}` && version === tag.slice(1) && !alreadyPushed;
  let replacedTag = remoteTag;

  if (prepared) {
    replacedTag = /^Replaces-Tag: ([0-9a-f]{40,64})\s*$/m.exec(git('log', '-1', '--format=%b'))?.[1];
    if (!replacedTag || !existsSync(join(root, notesPath))) throw new Error(`${tag} 的重发提交不完整。`);
    if (remoteTag && remoteTag !== replacedTag) throw new Error(`远端标签 ${tag} 已由其他操作更新。`);
    if (dryRun) {
      console.log(readFileSync(join(root, notesPath), 'utf8'));
      return;
    }
  } else {
    if (!(dryRun ? localTag : remoteTag)) throw new Error(`找不到要重发的标签 ${tag}。`);
    const targetVersion = parseVersion(tag.slice(1));
    const mergedTags = git('tag', '--merged', 'HEAD', '--sort=-version:refname').split('\n');
    const previousTag = mergedTags.find(name => {
      const candidate = name.startsWith('v') && parseVersion(name.slice(1));
      return candidate && compareVersions(candidate, targetVersion) < 0;
    });
    const base = previousTag ?? (mergedTags.includes(tag) ? tag : undefined);
    const range = base ? `${base}..HEAD` : 'HEAD';
    const subjects = git('log', '--no-merges', '--format=%s', range).split('\n')
      .filter(subject => subject && !/^chore\((release|republish)\): v/.test(subject));
    const notes = !subjects.length && existsSync(join(root, notesPath))
      ? readFileSync(join(root, notesPath), 'utf8')
      : releaseNotes(tag, subjects);
    console.log(`重发 ${tag}，同步版本文件并更新 ${notesPath}`);
    console.log(notes);
    if (dryRun) return;
    prepareCommit(head, tag, files, notesPath, notes, replacedTag);
  }

  if (!localTag || git('rev-parse', `${ref}^{commit}`) !== git('rev-parse', 'HEAD')) {
    git('tag', '-f', '-a', tag, '-m', `刻度 TICK ${tag}`);
  }
  try {
    if (remoteTag) git('push', `--force-with-lease=${ref}:${replacedTag}`, 'origin', `:${ref}`);
    git('push', '--atomic', `--force-with-lease=${ref}:`, 'origin', `HEAD:${main}`, ref);
  } catch (error) {
    throw new Error(`${tag} 已在本地准备好。可以重新运行 npm run release -- --republish ${tag} 续推。`, { cause: error });
  }
  console.log(`${tag} 已重新推送到 GitHub。Windows Build and Release 将自动运行。`);
}

function pushRelease(tag) {
  try {
    git('push', '--atomic', 'origin', `HEAD:${main}`, `refs/tags/${tag}`);
  } catch (error) {
    throw new Error(`${tag} 已在本地准备好。解决推送问题后重新运行 npm run release，脚本会检查并续推此版本。`, { cause: error });
  }
  console.log(`${tag} 已推送到 GitHub。Windows Build and Release 将自动运行。`);
}

try {
  release();
} catch (error) {
  console.error(error.message);
  process.exitCode = 1;
}
