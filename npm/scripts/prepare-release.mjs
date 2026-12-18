#!/usr/bin/env node

// Prepare the version bump for a reviewed release PR.
//
// The command is deliberately not a publisher. It computes the next stable
// SemVer version, updates every lockstep manifest plus Cargo.lock and
// CHANGELOG.md, commits the result on a release branch, pushes that branch and
// opens a pull request. After the PR is approved and merged, the release
// promotion workflow creates the tag and dispatches Package release, where the
// existing npm-release environment remains the final publish gate.
//
// Usage:
//   node npm/scripts/prepare-release.mjs patch|minor|major|X.Y.Z [--dry-run] [--no-push]

import { spawnSync } from 'node:child_process';
import { readFileSync, writeFileSync } from 'node:fs';
import path from 'node:path';
import process from 'node:process';
import { fileURLToPath } from 'node:url';

const scriptDir = path.dirname(fileURLToPath(import.meta.url));
const repositoryRoot = path.resolve(scriptDir, '..', '..');

export const RELEASE_CARGO_PACKAGES = [
  {
    packageName: 'chutes-build',
    manifestPath: 'crates/codegen/chutes-build/Cargo.toml',
  },
  {
    packageName: 'chutes-pager',
    manifestPath: 'crates/codegen/chutes-pager/Cargo.toml',
  },
  {
    packageName: 'chutes-shell',
    manifestPath: 'crates/codegen/chutes-shell/Cargo.toml',
  },
  {
    packageName: 'chutes-version',
    manifestPath: 'crates/codegen/chutes-version/Cargo.toml',
  },
];

export const RELEASE_NATIVE_PACKAGES = [
  'chutes-build-darwin-arm64',
  'chutes-build-darwin-x64',
  'chutes-build-linux-arm64-gnu',
  'chutes-build-linux-x64-gnu',
  'chutes-build-win32-arm64',
  'chutes-build-win32-x64',
];

function fail(message) {
  throw new Error(message);
}

function stableVersionParts(version) {
  const match = /^(0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)$/.exec(version);
  if (!match) {
    fail(`Expected a stable numeric SemVer version, got "${version}".`);
  }
  return match.slice(1).map(Number);
}

function compareVersions(left, right) {
  const a = stableVersionParts(left);
  const b = stableVersionParts(right);
  for (let i = 0; i < 3; i += 1) {
    if (a[i] !== b[i]) {
      return a[i] < b[i] ? -1 : 1;
    }
  }
  return 0;
}

/**
 * Compute the next stable version from `current` and a bump request.
 * `requested` is `patch`, `minor`, `major`, or an explicit higher stable
 * version such as `2.1.0`.
 */
export function nextVersion(current, requested) {
  const parts = stableVersionParts(current);
  if (requested === 'patch') {
    return `${parts[0]}.${parts[1]}.${parts[2] + 1}`;
  }
  if (requested === 'minor') {
    return `${parts[0]}.${parts[1] + 1}.0`;
  }
  if (requested === 'major') {
    return `${parts[0] + 1}.0.0`;
  }
  stableVersionParts(requested);
  if (compareVersions(requested, current) <= 0) {
    fail(`Explicit version ${requested} must be greater than current ${current}.`);
  }
  return requested;
}

/**
 * Convert the existing Unreleased changelog body into the new version's dated
 * section and leave a fresh, empty Unreleased heading for subsequent work.
 */
export function releaseChangelog(changelog, version, date) {
  stableVersionParts(version);
  if (!/^\d{4}-\d{2}-\d{2}$/.test(date)) {
    fail(`Release date must be YYYY-MM-DD, got "${date}".`);
  }
  const lines = changelog.split(/\r?\n/);
  const start = lines.findIndex((line) => /^## \[Unreleased\]\s*$/.test(line));
  if (start === -1) {
    fail('CHANGELOG.md has no "## [Unreleased]" heading.');
  }
  if (lines.some((line) => line === `## [${version}]` || line.startsWith(`## [${version}] `))) {
    fail(`CHANGELOG.md already has a section for ${version}.`);
  }
  let end = lines.findIndex((line, index) => index > start && /^## \[/.test(line));
  if (end === -1) {
    end = lines.length;
  }
  const body = lines.slice(start + 1, end).join('\n').trim();
  if (!body) {
    fail('The "## [Unreleased]" section is empty; add release notes before preparing a release.');
  }
  const result = [
    ...lines.slice(0, start),
    '## [Unreleased]',
    '',
    `## [${version}] - ${date}`,
    '',
    ...body.split('\n'),
    '',
  ];
  if (end < lines.length) {
    result.push(...lines.slice(end));
  }
  return result.join('\n');
}

/** Bump package.json and all six native optional-dependency pins together. */
export function bumpPackageManifest(manifestText, next) {
  const original = JSON.parse(manifestText);
  stableVersionParts(original.version);
  let updated = manifestText;

  const replaceStringValue = (key, indent) => {
    const escapedKey = key.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
    const pattern = new RegExp(`^(${indent}"${escapedKey}"\\s*:\\s*)"[^"]+"`, 'm');
    const matches = [...updated.matchAll(new RegExp(pattern.source, 'gm'))];
    if (matches.length !== 1) {
      fail(`package.json must contain exactly one ${key} version field.`);
    }
    updated = updated.replace(pattern, `$1"${next}"`);
  };
  replaceStringValue('version', '  ');
  for (const packageName of RELEASE_NATIVE_PACKAGES) {
    if (original.optionalDependencies?.[packageName] === undefined) {
      fail(`package.json is missing optionalDependencies.${packageName}.`);
    }
    replaceStringValue(packageName, '    ');
  }

  const manifest = JSON.parse(updated);
  if (
    manifest.version !== next ||
    RELEASE_NATIVE_PACKAGES.some((name) => manifest.optionalDependencies?.[name] !== next)
  ) {
    fail('package.json version update did not produce the expected manifest.');
  }
  return updated;
}

/** Bump the package version in one Cargo.toml. */
export function bumpCargoManifest(manifestText, next) {
  const pattern = /^version\s*=\s*"([^"]+)"\s*$/gm;
  const matches = [...manifestText.matchAll(pattern)];
  if (matches.length !== 1) {
    fail(`Expected exactly one package version line in a Cargo manifest, found ${matches.length}.`);
  }
  return manifestText.replace(
    pattern,
    (match) => match.replace(/"[^"]+"/, `"${next}"`)
  );
}

/**
 * Cargo metadata must produce exactly this lockfile after the workspace
 * version bump. Returning the expected text lets the CLI reject unrelated
 * dependency churn before committing.
 */
export function expectedCargoLockUpdate(lockText, current, next) {
  const eol = lockText.includes('\r\n') ? '\r\n' : '\n';
  const lines = lockText.split(/\r?\n/);
  for (const { packageName } of RELEASE_CARGO_PACKAGES) {
    const matches = [];
    for (let i = 0; i < lines.length - 2; i += 1) {
      if (
        lines[i] === '[[package]]' &&
        lines[i + 1] === `name = "${packageName}"` &&
        lines[i + 2] === `version = "${current}"`
      ) {
        matches.push(i + 2);
      }
    }
    if (matches.length !== 1) {
      fail(
        `Cargo.lock must contain exactly one ${packageName} entry at ${current}, found ${matches.length}.`
      );
    }
    lines[matches[0]] = `version = "${next}"`;
  }
  return lines.join(eol);
}

function run(command, args, options = {}) {
  const stdio = options.capture === false
    ? ['ignore', options.discardStdout ? 'ignore' : 'pipe', 'pipe']
    : ['ignore', 'pipe', 'pipe'];
  const result = spawnSync(command, args, {
    cwd: options.cwd ?? repositoryRoot,
    encoding: 'utf8',
    stdio,
  });
  if (result.error) {
    fail(`Could not run ${command}: ${result.error.message}`);
  }
  if (result.status !== 0 && !options.allowFailure) {
    const detail = `${result.stdout ?? ''}${result.stderr ?? ''}`.trim();
    fail(`${command} ${args.join(' ')} failed (exit ${result.status})${detail ? `:\n${detail}` : ''}`);
  }
  return result;
}

function git(args, options) {
  return run('git', args, options);
}

function runNode(script, args = []) {
  return run(process.execPath, [path.join(repositoryRoot, ...script.split('/')), ...args]);
}

function read(relativePath) {
  return readFileSync(path.join(repositoryRoot, ...relativePath.split('/')), 'utf8');
}

function write(relativePath, content) {
  writeFileSync(path.join(repositoryRoot, ...relativePath.split('/')), content, 'utf8');
}

function parseArgs(argv) {
  const options = { bump: null, dryRun: false, noPush: false, help: false };
  for (const arg of argv) {
    if (arg === '--dry-run') {
      options.dryRun = true;
    } else if (arg === '--no-push') {
      options.noPush = true;
    } else if (arg === '--help' || arg === '-h') {
      options.help = true;
    } else if (arg.startsWith('-')) {
      fail(`Unknown option ${arg}.`);
    } else if (options.bump === null) {
      options.bump = arg;
    } else {
      fail(`Unexpected argument ${arg}.`);
    }
  }
  if (!options.help && !options.bump) {
    fail('Usage: prepare-release.mjs patch|minor|major|X.Y.Z [--dry-run] [--no-push]');
  }
  return options;
}

const usage = [
  'Usage: npm run release:prepare -- patch|minor|major|X.Y.Z [--dry-run] [--no-push]',
  '',
  'Computes the next stable version from package.json, updates package.json,',
  'the four release Cargo manifests, Cargo.lock and CHANGELOG.md, commits on',
  'release/v<version>, pushes the branch and opens a pull request.',
  'Merging that PR promotes the version: tag + Package release.',
  '',
  '  --dry-run  Print the version change without editing anything.',
  '  --no-push  Commit on release/v<version> but do not push or open a PR.',
].join('\n');

function ensureCleanMain() {
  const branch = git(['branch', '--show-current']).stdout.trim();
  if (branch !== 'main') {
    fail(`Release preparation must run on main, not "${branch || 'detached HEAD'}".`);
  }
  if (git(['status', '--porcelain', '--untracked-files=no'], { allowFailure: true }).stdout.trim()) {
    fail('Tracked files are modified; commit or stash them before preparing a release.');
  }
}

function preflight({ noPush }) {
  ensureCleanMain();
  if (!noPush) {
    const gh = run('gh', ['--version'], { allowFailure: true });
    if (gh.status !== 0) {
      fail('GitHub CLI (gh) is required to push and open the release PR; use --no-push otherwise.');
    }
    const auth = run('gh', ['auth', 'status'], { allowFailure: true });
    if (auth.status !== 0) {
      fail('gh is not authenticated; run `gh auth login` or use --no-push.');
    }
    git(['fetch', 'origin', 'main']);
    const head = git(['rev-parse', 'HEAD']).stdout.trim();
    const remote = git(['rev-parse', 'origin/main']).stdout.trim();
    if (head !== remote) {
      fail('Local main is not at origin/main; pull with --ff-only first.');
    }
  }
}

function preparePlan(bump, date) {
  const packageText = read('package.json');
  const current = JSON.parse(packageText).version;
  const next = nextVersion(current, bump);
  return { current, next, packageText, date };
}

function applyVersionBump(plan) {
  const { current, next, date, packageText } = plan;
  const changedFiles = ['package.json', ...RELEASE_CARGO_PACKAGES.map((p) => p.manifestPath), 'Cargo.lock', 'CHANGELOG.md'];

  try {
    write('package.json', bumpPackageManifest(packageText, next));
    for (const { manifestPath } of RELEASE_CARGO_PACKAGES) {
      write(manifestPath, bumpCargoManifest(read(manifestPath), next));
    }
    const before = read('CHANGELOG.md');
    write('CHANGELOG.md', releaseChangelog(before, next, date));

    // Cargo owns Cargo.lock. `cargo update --workspace` rewrites only workspace
    // package versions; the expected-text comparison below proves it did not
    // resolve any dependency to a different release.
    const lockBefore = read('Cargo.lock');
    run('cargo', ['update', '--workspace']);
    const lockExpected = expectedCargoLockUpdate(lockBefore, current, next);
    const lockActual = read('Cargo.lock').replace(/\r\n/g, '\n');
    if (lockActual !== lockExpected.replace(/\r\n/g, '\n')) {
      fail('cargo update changed Cargo.lock beyond the four workspace versions; inspect git diff Cargo.lock.');
    }

    runNode('npm/scripts/verify-release.mjs');
    const notes = runNode('npm/scripts/changelog-notes.mjs', [next]).stdout.trim();
    if (!notes) {
      fail(`Release notes for ${next} are empty.`);
    }

    const changed = git(['diff', '--name-only']).stdout.trim().split(/\r?\n/).filter(Boolean).sort();
    const expectedChanged = [...changedFiles].sort();
    if (JSON.stringify(changed) !== JSON.stringify(expectedChanged)) {
      fail(`Unexpected files changed while preparing the release: ${changed.join(', ')}`);
    }
    plan.lockText = lockActual;
    return changedFiles;
  } catch (error) {
    for (const file of changedFiles) {
      git(['checkout', '--', file], { allowFailure: true });
    }
    throw error;
  }
}

function openReleasePr(plan, branch, changedFiles) {
  git(['push', '--set-upstream', 'origin', branch]);
  const body = [
    `Release ${plan.next}.`,
    '',
    `Prepared by \`npm run release:prepare -- ${plan.bump}\`. It updates package.json, the four release Cargo manifests, Cargo.lock and CHANGELOG.md.`,
    '',
    'After this PR is approved and merged, the Promote release workflow creates the tag and dispatches Package release; the npm-release environment remains the final publish gate.',
    '',
    'Changed files:',
    ...changedFiles.map((file) => `- ${file}`),
  ].join('\n');
  const result = run('gh', [
    'pr',
    'create',
    '--base',
    'main',
    '--head',
    branch,
    '--title',
    `release: v${plan.next}`,
    '--body',
    body,
  ]);
  process.stdout.write(result.stdout);
}

function main(argv) {
  const options = parseArgs(argv);
  if (options.help) {
    process.stdout.write(`${usage}\n`);
    return;
  }
  const date = new Date().toISOString().slice(0, 10);
  const current = JSON.parse(read('package.json')).version;
  const next = nextVersion(current, options.bump);
  if (options.dryRun) {
    process.stdout.write(
      `Dry run: release ${current} -> ${next}. Would update package.json, ${RELEASE_CARGO_PACKAGES.length} Cargo manifests, Cargo.lock and CHANGELOG.md, then open release/v${next} as a PR.\n`
    );
    return;
  }

  preflight({ noPush: options.noPush });
  if (git(['show-ref', '--verify', '--quiet', `refs/tags/v${next}`], { allowFailure: true }).status === 0) {
    fail(`Local tag v${next} already exists.`);
  }
  const branch = `release/v${next}`;
  const branchCheck = git(['show-ref', '--verify', '--quiet', `refs/heads/${branch}`], { allowFailure: true });
  if (branchCheck.status === 0) {
    fail(`Branch ${branch} already exists.`);
  }
  if (run('cargo', ['--version'], { allowFailure: true }).status !== 0) {
    fail('cargo is required to regenerate Cargo.lock.');
  }

  const plan = { ...preparePlan(options.bump, date), bump: options.bump };
  let changedFiles;
  try {
    changedFiles = applyVersionBump(plan);
    git(['switch', '-c', branch]);
    git(['add', '--', ...changedFiles]);
    git(['commit', '-m', `release: v${next}`]);
  } catch (error) {
    fail(error.message);
  }

  if (options.noPush) {
    process.stdout.write(`Prepared commit for v${next} on ${branch}. Push it and open a PR when ready.\n`);
    return;
  }
  openReleasePr(plan, branch, changedFiles);
}

if (process.argv[1] && path.resolve(process.argv[1]) === path.resolve(fileURLToPath(import.meta.url))) {
  try {
    main(process.argv.slice(2));
  } catch (error) {
    process.stderr.write(`prepare-release: ${error.message}\n`);
    process.exitCode = 1;
  }
}
