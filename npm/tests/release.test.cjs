'use strict';

const assert = require('node:assert/strict');
const { copyFile, mkdir, mkdtemp, readFile, rm, writeFile } = require('node:fs/promises');
const os = require('node:os');
const path = require('node:path');
const { spawnSync } = require('node:child_process');
const test = require('node:test');

const repositoryRoot = path.resolve(__dirname, '..', '..');
const verifyRelease = path.join(
  repositoryRoot,
  'npm',
  'scripts',
  'verify-release.mjs'
);
const preparePlatformPackage = path.join(
  repositoryRoot,
  'npm',
  'scripts',
  'prepare-platform-package.mjs'
);
const checksumPackages = path.join(
  repositoryRoot,
  'npm',
  'scripts',
  'sha256-packages.mjs'
);

test('release manifests use one version', () => {
  const result = spawnSync(process.execPath, [verifyRelease], {
    cwd: repositoryRoot,
    encoding: 'utf8'
  });

  assert.equal(result.status, 0, result.stderr);
  assert.match(result.stdout, /4 Cargo packages and 6 native npm packages/);
});

test('release verification rejects a stale Cargo.lock', async (context) => {
  const temporaryRoot = await mkdtemp(
    path.join(os.tmpdir(), 'chutes-build-release-lock-test-')
  );
  context.after(() => rm(temporaryRoot, { recursive: true, force: true }));
  const scriptsDir = path.join(temporaryRoot, 'npm', 'scripts');
  await mkdir(scriptsDir, { recursive: true });
  await copyFile(verifyRelease, path.join(scriptsDir, 'verify-release.mjs'));

  const packageNames = [
    'chutes-build-darwin-arm64',
    'chutes-build-darwin-x64',
    'chutes-build-linux-arm64-gnu',
    'chutes-build-linux-x64-gnu',
    'chutes-build-win32-arm64',
    'chutes-build-win32-x64'
  ];
  const optionalDependencies = Object.fromEntries(
    packageNames.map((name) => [name, '1.2.3'])
  );
  await writeFile(
    path.join(temporaryRoot, 'package.json'),
    JSON.stringify({ version: '1.2.3', optionalDependencies })
  );
  const cargoPackages = [
    ['crates/codegen/chutes-build/Cargo.toml', 'chutes-build'],
    ['crates/codegen/chutes-pager/Cargo.toml', 'chutes-pager'],
    ['crates/codegen/chutes-shell/Cargo.toml', 'chutes-shell'],
    ['crates/codegen/chutes-version/Cargo.toml', 'chutes-version']
  ];
  let lock = '# generated\n';
  for (const [manifestPath, packageName] of cargoPackages) {
    const manifestDir = path.join(temporaryRoot, ...manifestPath.split('/').slice(0, -1));
    await mkdir(manifestDir, { recursive: true });
    await writeFile(
      path.join(temporaryRoot, ...manifestPath.split('/')),
      `[package]\nname = "${packageName}"\nversion = "1.2.3"\n`
    );
    lock += `\n[[package]]\nname = "${packageName}"\nversion = "${packageName === 'chutes-shell' ? '1.2.2' : '1.2.3'}"\n`;
  }
  await writeFile(path.join(temporaryRoot, 'Cargo.lock'), lock);

  const stale = spawnSync(process.execPath, [path.join(scriptsDir, 'verify-release.mjs')], {
    cwd: temporaryRoot,
    encoding: 'utf8'
  });
  assert.notEqual(stale.status, 0);
  assert.match(stale.stderr, /Cargo\.lock version mismatch: chutes-shell=1\.2\.2/);

  await writeFile(
    path.join(temporaryRoot, 'Cargo.lock'),
    lock.replace('version = "1.2.2"', 'version = "1.2.3"')
  );
  const aligned = spawnSync(process.execPath, [path.join(scriptsDir, 'verify-release.mjs')], {
    cwd: temporaryRoot,
    encoding: 'utf8'
  });
  assert.equal(aligned.status, 0, aligned.stderr);
  assert.match(aligned.stdout, /manifests and Cargo\.lock are aligned at 1\.2\.3/);
});

test('launcher package ships public policies without lifecycle scripts', async () => {
  const manifest = JSON.parse(
    await readFile(path.join(repositoryRoot, 'package.json'), 'utf8')
  );
  const expectedFiles = [
    'npm/bin',
    'README.md',
    'CHANGELOG.md',
    'SECURITY.md',
    'PRIVACY.md',
    'LICENSE',
    'NOTICE'
  ];

  for (const expectedFile of expectedFiles) {
    assert.ok(
      manifest.files.includes(expectedFile),
      `launcher package must include ${expectedFile}`
    );
  }
  for (const lifecycle of ['preinstall', 'install', 'postinstall']) {
    assert.equal(manifest.scripts?.[lifecycle], undefined);
  }
  assert.equal(manifest.publishConfig?.access, 'public');
});

test('platform package carries public project metadata', async (context) => {
  const temporaryRoot = await mkdtemp(
    path.join(os.tmpdir(), 'chutes-build-package-test-')
  );
  context.after(() => rm(temporaryRoot, { recursive: true, force: true }));

  const fakeBinary = path.join(temporaryRoot, 'chutes-build.exe');
  const outputRoot = path.join(temporaryRoot, 'staging');
  await writeFile(fakeBinary, 'test binary fixture', 'utf8');

  const result = spawnSync(
    process.execPath,
    [
      preparePlatformPackage,
      '--target',
      'win32-x64',
      '--binary',
      fakeBinary,
      '--out-dir',
      outputRoot
    ],
    { cwd: repositoryRoot, encoding: 'utf8' }
  );

  assert.equal(result.status, 0, result.stderr);

  const manifest = JSON.parse(
    await readFile(
      path.join(outputRoot, 'chutes-build-win32-x64', 'package.json'),
      'utf8'
    )
  );
  assert.equal(manifest.name, 'chutes-build-win32-x64');
  assert.equal(manifest.repository.url, 'git+https://github.com/TheStreamCode/chutes-build.git');
  assert.equal(manifest.homepage, 'https://github.com/TheStreamCode/chutes-build#readme');
  assert.deepEqual(manifest.os, ['win32']);
  assert.deepEqual(manifest.cpu, ['x64']);
});

test('package checksums detect archive changes', async (context) => {
  const temporaryRoot = await mkdtemp(
    path.join(os.tmpdir(), 'chutes-build-checksum-test-')
  );
  context.after(() => rm(temporaryRoot, { recursive: true, force: true }));

  const archive = path.join(temporaryRoot, 'chutes-build-0.1.0.tgz');
  await writeFile(archive, 'package fixture', 'utf8');

  const writeResult = spawnSync(
    process.execPath,
    [checksumPackages, 'write', temporaryRoot],
    { cwd: repositoryRoot, encoding: 'utf8' }
  );
  assert.equal(writeResult.status, 0, writeResult.stderr);

  const verifyResult = spawnSync(
    process.execPath,
    [checksumPackages, 'verify', temporaryRoot],
    { cwd: repositoryRoot, encoding: 'utf8' }
  );
  assert.equal(verifyResult.status, 0, verifyResult.stderr);

  await writeFile(archive, 'tampered package fixture', 'utf8');
  const tamperedResult = spawnSync(
    process.execPath,
    [checksumPackages, 'verify', temporaryRoot],
    { cwd: repositoryRoot, encoding: 'utf8' }
  );
  assert.notEqual(tamperedResult.status, 0);
  assert.match(tamperedResult.stderr, /Checksum mismatch/);
});
