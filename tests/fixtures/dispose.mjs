import assert from 'node:assert/strict';
import fs from 'node:fs';
import { loadManifest } from './common.mjs';

assert.equal(process.argv.length, 3, 'Usage: node tests/fixtures/dispose.mjs <manifest.json>');
// loadManifest resolves the world and requires it to be a genuine non-link child of the temp directory.
const { world } = loadManifest(process.argv[2]);
fs.rmSync(world, { recursive: true });
console.log(`Removed ${world}`);
