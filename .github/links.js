// Fails when a crate declaring a native `links` key appears in specta's
// dependency tree. Cargo allows only one version of a crate per `links` value
// per build, so a supported crate that reaches one could not gain a second
// major feature without the two majors fighting over it.
//
// `cargo tree` provides the graph instead of `cargo metadata` because metadata
// lists optional dependencies that no enabled feature activates. `--target all`
// keeps platform-specific edges, such as the wasm32 paths to wasm-bindgen.

import { execFile } from 'node:child_process';
import process from 'node:process';
import { promisify } from 'node:util';

const root = new URL('../', import.meta.url);
const cargo = promisify(execFile);
const maxBuffer = 67_108_864;

/** @param {readonly string[]} args */
async function run(args) {
  const [command] = args;
  process.stderr.write(`Reading cargo ${command ?? 'output'} for specta\n`);
  const invocation = cargo('cargo', args, { cwd: root, encoding: 'utf8', maxBuffer });
  // Keep Cargo's own diagnostics visible while its machine-readable output is still arriving.
  invocation.child.stderr?.pipe(process.stderr, { end: false });
  const { stdout } = await invocation;
  return stdout;
}

// Keyed by `links` value, not crate name: Cargo enforces uniqueness per links
// value, and differently named crates can declare the same one. `wasm_bindgen`
// is tolerated because wasm-bindgen-shared declares the link and `--target all`
// unions edges that never coexist on one platform. On wasm32 it is reached
// through uuid (js-sys), bson (getrandom), bevy_ecs/bevy_input (web-task), and
// ulid (web-time); the union additionally routes chrono through iana-time-zone.
// Those are all large, widely used crates -- chrono is also effectively
// unmaintained -- so the exception is kept rather than dropping a feature. If a
// second major of one of them ever needs a different wasm-bindgen line, the
// exception becomes a real conflict and this entry must be revisited.
const allowed = new Map([
  ["wasm_bindgen", "reached through uuid, bson, Bevy, ulid, and chrono"],
]);

/**
 * Retain every provider of a package and version. Different registries can publish the same pair with different native links.
 * @param {string} source
 * @returns {{kind: 'packages', links: Map<string, Set<string>>} | {kind: 'invalidMetadata', rejected: unknown}}
 */
function nativeLinks(source) {
  /** @type {unknown} */
  const metadata = JSON.parse(source);
  if (!metadata || typeof metadata !== 'object' || !('packages' in metadata) || !Array.isArray(metadata.packages)) {
    return { kind: 'invalidMetadata', rejected: metadata };
  }
  return packageLinks(metadata.packages);
}

/**
 * @param {readonly unknown[]} packages
 * @returns {{kind: 'packages', links: Map<string, Set<string>>} | {kind: 'invalidMetadata', rejected: unknown}}
 */
function packageLinks(packages) {
  /** @type {Map<string, Set<string>>} */
  const links = new Map();
  for (const pkg of packages) {
    if (!pkg || typeof pkg !== 'object' || !('name' in pkg) || typeof pkg.name !== 'string'
      || !('version' in pkg) || typeof pkg.version !== 'string'
      || !('links' in pkg) || !(pkg.links === null || typeof pkg.links === 'string')) {
      return { kind: 'invalidMetadata', rejected: pkg };
    }
    const id = `${pkg.name} ${pkg.version}`;
    /** @type {Set<string>} */
    const providers = links.get(id) ?? new Set();
    if (pkg.links !== null) {
      providers.add(pkg.links);
    }
    links.set(id, providers);
  }
  return { kind: 'packages', links };
}

/** @param {string} tree */
function selectedPackages(tree) {
  /** @type {Set<string>} */
  const checked = new Set();
  for (const line of tree.split('\n')) {
    const match = /^(?<crate>\S+) v(?<version>\S+)/u.exec(line.trim());
    if (match?.groups) {
      const { crate, version } = match.groups;
      if (crate && version) {
        checked.add(`${crate} ${version}`);
      }
    }
  }
  return checked;
}

/** @param {string} message */
function reject(message) {
  process.stderr.write(`${message}\n`);
  process.exitCode = 1;
}

async function main() {
  const tree = await run(['tree', '-p', 'specta', '--all-features', '--target', 'all', '--edges', 'normal,build', '--prefix', 'none', '--format', '{p}']);
  const checked = selectedPackages(tree);
  // A Cargo display change must never turn an empty or truncated tree into a passing check.
  const minimumPackages = 100;
  const hasRoot = [...checked].some((id) => id.startsWith('specta '));
  if (!hasRoot || checked.size < minimumPackages) {
    reject(`Parsed ${String(checked.size)} packages from cargo tree (specta root ${hasRoot ? 'found' : 'missing'}). Expected at least ${String(minimumPackages)} packages including specta. Check Cargo's output format.`);
    return;
  }

  // Match the tree's feature selection. An optional adapter can be the only path to a native link, so default-feature metadata can miss an active package.
  const metadata = nativeLinks(await run(['metadata', '--format-version', '1', '--all-features']));
  if (metadata.kind === 'invalidMetadata') {
    reject('Expected cargo metadata to describe each package with a name, version, and nullable links key.');
    return;
  }
  const unexpected = [];
  for (const id of checked) {
    const providers = metadata.links.get(id);
    if (!providers) {
      reject(`No cargo metadata entry for ${id} from cargo tree.`);
      return;
    }
    for (const link of providers) {
      const reason = allowed.get(link);
      if (reason) {
        process.stderr.write(`note: ${id} declares links = "${link}" (${reason})\n`);
      } else {
        unexpected.push({ id, link });
      }
    }
  }
  const none = 0;
  if (unexpected.length > none) {
    for (const { id, link } of unexpected) {
      process.stderr.write(`  ${id} (links = "${link}")\n`);
    }
    reject("Cargo allows only one version per `links` value, so a supported crate that reaches one cannot gain a second major feature. Drop the feature or add a justified entry to `allowed` in .github/links.js.");
    return;
  }
  process.stdout.write(`Checked ${String(checked.size)} packages: no unexpected native links crates.\n`);
}

await main();
