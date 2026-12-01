import assert from 'node:assert/strict';
import { readFile, readdir, writeFile } from 'node:fs/promises';
import path from 'node:path';
import { initRepo, sandbox } from './fixture.mjs';

await sandbox(async (fixture) => {
  const { dir, git, read, readInput } = fixture;
  const repo = path.join(dir, 'repo');
  await initRepo(fixture, repo);
  const filter = path.join(dir, 'uppercase.cjs').split(path.sep).join('/');
  const marker = path.join(dir, 'filter-ran');
  await writeFile(filter,
    `const fs = require('node:fs');
fs.appendFileSync(${JSON.stringify(marker)}, 'run\\n');
process.stdout.write(fs.readFileSync(0, 'utf8').toUpperCase());
`);
  await git(repo, 'config', 'filter.fixture.clean', `node "${filter}"`);
  await git(repo, 'config', 'filter.fixture.required', 'true');
  await writeFile(path.join(repo, '.gitattributes'), [
    '*.keep -text', '*.eol text eol=crlf', '*.ident ident text',
    '*.utf16 text working-tree-encoding=UTF-16LE', '*.upper filter=fixture text', '',
  ].join('\n'));
  const cases = [
    ['-café 山.txt', 'one\r\ntwo\r\n', 'one\ntwo\n'],
    ['mixed.txt', 'one\r\ntwo\nthree\r\n', 'one\ntwo\nthree\n'],
    ['raw.keep', 'raw\r\n', 'raw\r\n'],
    ['forced.eol', 'text\r\n', 'text\n'],
    ['expanded.ident', '$Id: fixture $\r\n', '$Id$\n'],
    ['encoded.utf16', Buffer.from('café 山\r\n', 'utf16le'), 'café 山\n'],
    ['external.upper', 'mixed Case\r\n', 'MIXED CASE\n'],
    ['data.bin', Buffer.from([0, 13, 10, 255]), Buffer.from([0, 13, 10, 255])],
  ];
  if (process.platform !== 'win32') cases.push(['line\nbreak.txt', 'x\r\n', 'x\n']);
  const filenames = cases.map(([filename]) => filename);
  await Promise.all(cases.map(([filename, bytes]) => writeFile(path.join(repo, filename), bytes)));
  const objects = path.join(repo, '.git', 'objects');
  const listObjects = async () => (await readdir(objects, { recursive: true })).sort();
  const before = await listObjects();
  const index = await readFile(path.join(repo, '.git', 'index'));
  // Git accepts C-quoted lines. Raw newline-delimited paths can't represent
  // every valid filename on platforms where newline is legal.
  const input = filenames.map((filename) => /[\r\n"\\]/.test(filename)
    ? JSON.stringify(filename)
    : filename).join('\n') + '\n';
  const batched = (await readInput(repo, input, 'hash-object', '--stdin-paths')).stdout.trim().split(/\r?\n/);
  assert.equal(batched.length, cases.length);
  for (const [i, [filename, bytes, clean]] of cases.entries()) {
    const rawBytes = (await readInput(repo, clean, 'hash-object', '--stdin')).stdout.trim();
    const pinnedBytes = (await readInput(repo, bytes, 'hash-object', '--stdin', `--path=${filename}`)).stdout.trim();
    const fileArgument = (await read(repo, 'hash-object', '--', filename)).stdout.trim();
    assert.equal(batched[i], rawBytes, filename);
    assert.equal(pinnedBytes, rawBytes, filename);
    assert.equal(fileArgument, rawBytes, filename);
  }
  assert.match(await readFile(marker, 'utf8'), /run/);
  assert.deepEqual(await listObjects(), before);
  assert.deepEqual(await readFile(path.join(repo, '.git', 'index')), index);

  await git(repo, 'add', '--', '.gitattributes', ...filenames);
  await git(repo, 'commit', '-qm', 'Commit reviewed bytes');
  for (const [i, name] of filenames.entries()) {
    assert.equal((await read(repo, 'rev-parse', `HEAD:${name}`)).stdout.trim(), batched[i]);
    assert.equal((await read(repo, 'rev-parse', `:${name}`)).stdout.trim(), batched[i]);
  }
  await writeFile(path.join(repo, filenames[0]), 'one\ntwo\n');
  assert.equal((await read(repo, 'hash-object', '--', filenames[0])).stdout.trim(), batched[0]);
  await writeFile(path.join(repo, filenames[0]), 'new working copy\n');
  assert.notEqual((await read(repo, 'hash-object', '--', filenames[0])).stdout.trim(), batched[0]);
  assert.equal((await read(repo, 'rev-parse', `:${filenames[0]}`)).stdout.trim(), batched[0]);
  await git(repo, 'config', 'filter.fixture.clean', 'false');
  await assert.rejects(read(repo, 'hash-object', '--', 'external.upper'), /clean filter/);
  console.log(JSON.stringify({ cases: filenames, committedParity: true, pinnedBytesParity: true,
    worktreeVsIndexDivergence: true, lineEndingOnlyParity: true, indexAndObjectsUnchanged: true,
    launchesExternalFilter: true, requiredFilterFailure: true }));
});
