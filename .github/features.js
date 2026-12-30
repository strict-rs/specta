// Generate the feature list from the comments beside the declarations in Cargo.toml. Keeping the list in src/docs.md lets the published crate and rustdoc share it even when the rest of the guide spans several files.
import { readFile, writeFile } from 'node:fs/promises';
import process from 'node:process';

const startMarker = '[//]: # (FEATURE_FLAGS_START)';
const endMarker = '[//]: # (FEATURE_FLAGS_END)';
const manifest = new URL('../specta/Cargo.toml', import.meta.url);
const guide = new URL('../specta/src/docs.md', import.meta.url);

/**
 * Only a named group or an explicit untitled group starts a list. The ungrouped Cargo default selects other features and has no entry of its own.
 * @param {string} source
 * @returns {{kind: 'rendered', markdown: string} | {kind: 'missingSection'} | {kind: 'invalidFeature', line: string}}
 */
function featureList(source) {
  const lines = source.split('\n').map((line) => line.trim());
  const section = lines.indexOf('[features]');
  const firstLine = 0;
  if (section < firstLine) {
    return { kind: 'missingSection' };
  }

  /** @type {Map<string, string[]>} */
  const groups = new Map();
  /** @type {string[]} */
  const comments = [];
  const nextLine = 1;
  /** @type {string[] | undefined} */
  let group;
  for (const line of lines.slice(section + nextLine)) {
    if (line.startsWith('[') && line.endsWith(']')) {
      break;
    }
    if (line.startsWith('##!') || line.startsWith('#!')) {
      group = [];
      const title = line.startsWith('##!') ? '' : line.slice('#!'.length).trim();
      groups.set(title, group);
    } else if (line.startsWith('##')) {
      comments.push(line.slice('##'.length).trim());
    } else if (line && !line.startsWith('#')) {
      const [feature, dependencies, extra] = line.split('=');
      if (!feature?.trim() || dependencies === undefined || extra !== undefined) {
        return { kind: 'invalidFeature', line };
      }
      if (group) {
        group.push(`- \`${feature.trim()}\` - ${comments.join(' ').trim()}`);
        comments.length = 0;
      }
    }
  }
  const markdown = Array.from(groups, ([title, entries]) => `${title}\n\n${entries.join('\n')}`).join('\n\n');
  return { kind: 'rendered', markdown };
}

/** @param {string} message */
function reject(message) {
  process.stderr.write(`${message}\n`);
  process.exitCode = 1;
}

async function main() {
  const source = await readFile(manifest, 'utf8');
  const docs = await readFile(guide, 'utf8');
  const start = docs.indexOf(startMarker);
  const end = docs.lastIndexOf(endMarker);
  const beginning = 0;
  if (start < beginning || end < start) {
    reject('Expected the start marker before the end marker in specta/src/docs.md.');
    return;
  }
  const result = featureList(source);
  switch (result.kind) {
    case 'missingSection': {
      reject('Missing [features] in specta/Cargo.toml.');
      return;
    }
    case 'invalidFeature': {
      reject(`Invalid feature declaration in specta/Cargo.toml at ${result.line}`);
      return;
    }
    case 'rendered': {
      // Leave both markers and all prose outside the generated region byte-for-byte intact.
      const updated = `${docs.slice(beginning, start + startMarker.length)}\n${result.markdown}\n\n${docs.slice(end)}`;
      if (updated !== docs) {
        await writeFile(guide, updated);
      }
    }
  }
}

await main();
