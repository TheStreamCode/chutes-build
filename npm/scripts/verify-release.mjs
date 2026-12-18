import { readFile } from 'node:fs/promises';
import path from 'node:path';
import process from 'node:process';
import { fileURLToPath } from 'node:url';

const scriptDir = path.dirname(fileURLToPath(import.meta.url));
const repositoryRoot = path.resolve(scriptDir, '..', '..');
const rootManifest = JSON.parse(
  await readFile(path.join(repositoryRoot, 'package.json'), 'utf8')
);
const releaseCargoManifests = [
  'crates/codegen/chutes-build/Cargo.toml',
  'crates/codegen/chutes-pager/Cargo.toml',
  'crates/codegen/chutes-shell/Cargo.toml',
  'crates/codegen/chutes-version/Cargo.toml'
];
const cargoLock = await readFile(
  path.join(repositoryRoot, 'Cargo.lock'),
  'utf8'
);

for (const relativeManifestPath of releaseCargoManifests) {
  const cargoManifest = await readFile(
    path.join(repositoryRoot, ...relativeManifestPath.split('/')),
    'utf8'
  );
  const cargoPackageName = cargoManifest.match(/^name\s*=\s*"([^"]+)"\s*$/m)?.[1];
  const cargoVersion = cargoManifest.match(
    /^version\s*=\s*"([^"]+)"\s*$/m
  )?.[1];

  if (!cargoPackageName || !cargoVersion) {
    throw new Error(`Unable to read the version from ${relativeManifestPath}.`);
  }

  if (rootManifest.version !== cargoVersion) {
    throw new Error(
      `Version mismatch: package.json=${rootManifest.version}, ${relativeManifestPath}=${cargoVersion}`
    );
  }

  const lockPattern = new RegExp(
    `\\[\\[package\\]\\]\\r?\\nname = "${cargoPackageName}"\\r?\\nversion = "([^"]+)"`,
    'g'
  );
  const lockVersions = [...cargoLock.matchAll(lockPattern)].map((match) => match[1]);
  if (lockVersions.length !== 1) {
    throw new Error(
      `Cargo.lock must contain exactly one ${cargoPackageName} package entry, found ${lockVersions.length}.`
    );
  }
  if (lockVersions[0] !== rootManifest.version) {
    throw new Error(
      `Cargo.lock version mismatch: ${cargoPackageName}=${lockVersions[0]}, package.json=${rootManifest.version}. Regenerate Cargo.lock after bumping the manifests.`
    );
  }
}

const expectedNativePackages = [
  'chutes-build-darwin-arm64',
  'chutes-build-darwin-x64',
  'chutes-build-linux-arm64-gnu',
  'chutes-build-linux-x64-gnu',
  'chutes-build-win32-arm64',
  'chutes-build-win32-x64'
];

for (const packageName of expectedNativePackages) {
  const dependencyVersion = rootManifest.optionalDependencies?.[packageName];
  if (dependencyVersion !== rootManifest.version) {
    throw new Error(
      `Version mismatch: ${packageName}=${dependencyVersion ?? 'missing'}, expected=${rootManifest.version}`
    );
  }
}

const unexpectedNativePackages = Object.keys(
  rootManifest.optionalDependencies ?? {}
).filter((packageName) => !expectedNativePackages.includes(packageName));

if (unexpectedNativePackages.length > 0) {
  throw new Error(
    `Unexpected optional dependencies: ${unexpectedNativePackages.join(', ')}`
  );
}

process.stdout.write(
  `Release manifests and Cargo.lock are aligned at ${rootManifest.version} for ${releaseCargoManifests.length} Cargo packages and ${expectedNativePackages.length} native npm packages.\n`
);
