'use strict';

const assert = require('node:assert/strict');
const { readFileSync } = require('node:fs');
const path = require('node:path');
const { spawnSync } = require('node:child_process');
const test = require('node:test');
const { pathToFileURL } = require('node:url');

const repositoryRoot = path.resolve(__dirname, '..', '..');
const script = path.join(repositoryRoot, 'npm', 'scripts', 'prepare-release.mjs');
const moduleUrl = pathToFileURL(script).href;
const rootManifest = JSON.parse(
  readFileSync(path.join(repositoryRoot, 'package.json'), 'utf8')
);

async function releaseModule() {
  return import(moduleUrl);
}

test('nextVersion computes patch, minor, major and explicit higher versions', async () => {
  const { nextVersion } = await releaseModule();
  assert.equal(nextVersion('2.0.11', 'patch'), '2.0.12');
  assert.equal(nextVersion('2.0.11', 'minor'), '2.1.0');
  assert.equal(nextVersion('2.0.11', 'major'), '3.0.0');
  assert.equal(nextVersion('2.0.11', '2.2.0'), '2.2.0');
  assert.throws(() => nextVersion('2.0.11', '2.0.11'), /must be greater/);
  assert.throws(() => nextVersion('2.0.11', '1.9.0'), /must be greater/);
  assert.throws(() => nextVersion('2.0.11', 'next'), /stable numeric SemVer/);
});

test('releaseChangelog dates the existing Unreleased notes and leaves a fresh heading', async () => {
  const { releaseChangelog } = await releaseModule();
  const sample = [
    '# Changelog',
    '',
    '## [Unreleased]',
    '',
    '### Added',
    '',
    '- A new flag.',
    '',
    '## [2.0.11] - 2026-11-08',
    '',
    '### Fixed',
    '',
    '- An older fix.',
    '',
  ].join('\n');
  const output = releaseChangelog(sample, '2.1.0', '2026-12-18');
  assert.match(output, /^# Changelog\n\n## \[Unreleased\]\n\n## \[2\.1\.0\] - 2026-12-18\n\n### Added\n\n- A new flag\.\n\n## \[2\.0\.11\]/);
  assert.match(output, /- An older fix\./);
  assert.throws(() => releaseChangelog(sample, '2.0.11', '2026-12-18'), /already has a section/);
  assert.throws(
    () => releaseChangelog('# Changelog\n\n## [Unreleased]\n\n## [2.0.11] - 2026-11-08\n\n- Old.\n', '2.0.12', '2026-12-18'),
    /is empty/
  );
});

test('bumpPackageManifest pins all native packages and keeps the launcher metadata', async () => {
  const { bumpPackageManifest, RELEASE_NATIVE_PACKAGES } = await releaseModule();
  const text = readFileSync(path.join(repositoryRoot, 'package.json'), 'utf8');
  const bumped = JSON.parse(bumpPackageManifest(text, '9.9.9'));
  assert.equal(bumped.version, '9.9.9');
  for (const name of RELEASE_NATIVE_PACKAGES) {
    assert.equal(bumped.optionalDependencies[name], '9.9.9');
  }
  assert.deepEqual(bumped.scripts, rootManifest.scripts);
  assert.deepEqual(bumped.files, rootManifest.files);
});

test('bumpCargoManifest changes exactly the package version', async () => {
  const { bumpCargoManifest, RELEASE_CARGO_PACKAGES } = await releaseModule();
  for (const { manifestPath } of RELEASE_CARGO_PACKAGES) {
    const original = readFileSync(path.join(repositoryRoot, ...manifestPath.split('/')), 'utf8');
    const changed = bumpCargoManifest(original, '9.9.9');
    const versionLines = changed.split(/\r?\n/).filter((line) => /^version\s*=/.test(line));
    assert.deepEqual(versionLines, ['version = "9.9.9"']);
    assert.equal(changed.replace('version = "9.9.9"', `version = "${rootManifest.version}"`), original);
  }
});

test('expectedCargoLockUpdate changes only the four workspace package versions', async () => {
  const { expectedCargoLockUpdate, RELEASE_CARGO_PACKAGES } = await releaseModule();
  const original = readFileSync(path.join(repositoryRoot, 'Cargo.lock'), 'utf8');
  const expected = expectedCargoLockUpdate(original, rootManifest.version, '9.9.9');
  const before = original.split('\n');
  const after = expected.split('\n');
  assert.equal(after.length, before.length);
  const changed = after
    .map((line, index) => (line === before[index] ? null : `${before[index]} -> ${line}`))
    .filter(Boolean);
  assert.equal(changed.length, RELEASE_CARGO_PACKAGES.length);
  for (const { packageName } of RELEASE_CARGO_PACKAGES) {
    const index = after.indexOf(`name = "${packageName}"`);
    assert.equal(after[index + 1], 'version = "9.9.9"');
  }
  assert.match(expected, /name = "chutes-build"\nversion = "9\.9\.9"/);
});

test('CLI dry run reports the next version without modifying the tree', () => {
  const result = spawnSync(process.execPath, [script, 'patch', '--dry-run'], {
    cwd: repositoryRoot,
    encoding: 'utf8',
  });
  assert.equal(result.status, 0, result.stderr);
  assert.match(result.stdout, new RegExp(`release ${rootManifest.version.replace(/\./g, '\\.')} -> \\d+\\.\\d+\\.\\d+`));
  assert.match(result.stdout, /Would update package\.json/);
});

test('CLI rejects an invalid bump with a clear error', () => {
  const result = spawnSync(process.execPath, [script, 'banana', '--dry-run'], {
    cwd: repositoryRoot,
    encoding: 'utf8',
  });
  assert.notEqual(result.status, 0);
  assert.match(result.stderr, /prepare-release: Expected a stable numeric SemVer version/);
});
