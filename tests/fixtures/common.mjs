import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';

export const prefix = 'getcontext-acceptance-';
export const schemaVersion = 1;
export const temp = () => fs.realpathSync(os.tmpdir());

export function ownPath(world, candidate) {
  const relative = path.relative(world, candidate);
  assert(relative && !relative.startsWith('..') && !path.isAbsolute(relative),
    `Path must be inside the fixture: ${candidate}`);
  let current = world;
  for (const part of relative.split(path.sep)) {
    current = path.join(current, part);
    const entry = fs.lstatSync(current, { throwIfNoEntry: false });
    assert(!entry?.isSymbolicLink(), `Fixture mutation would follow a link: ${current}`);
  }
  return current;
}

export function loadManifest(filename) {
  const manifestPath = path.resolve(filename);
  const world = path.dirname(manifestPath);
  assert.equal(path.basename(manifestPath), 'manifest.json');
  assert.equal(fs.realpathSync(world), world);
  assert.equal(path.dirname(world), temp());
  assert(path.basename(world).startsWith(prefix), 'Expected a generated temporary fixture world');
  const manifest = JSON.parse(fs.readFileSync(ownPath(world, manifestPath), 'utf8'));
  assert.equal(manifest.schemaVersion, schemaVersion);
  assert.equal(manifest.world, world);
  return manifest;
}

export function put(world, filename, content) {
  const target = ownPath(world, filename);
  const entry = fs.lstatSync(target, { throwIfNoEntry: false });
  assert(!entry || (entry.isFile() && entry.nlink === 1), `Unsafe fixture file: ${target}`);
  fs.mkdirSync(path.dirname(target), { recursive: true });
  fs.writeFileSync(target, content);
}

export function git(world, cwd, args, { status = 0, date, input } = {}) {
  assert.equal(fs.realpathSync(world), world);
  if (cwd !== world) ownPath(world, cwd);
  const control = ownPath(world, path.join(world, 'git-control'));
  const env = Object.fromEntries(Object.entries(process.env).filter(([key]) => !/^GIT_/i.test(key)));
  Object.assign(env, {
    GIT_CONFIG_NOSYSTEM: '1',
    GIT_CONFIG_GLOBAL: path.join(control, 'global'),
    GIT_CONFIG_SYSTEM: path.join(control, 'system'),
    GIT_TEMPLATE_DIR: path.join(control, 'empty'),
    GIT_TERMINAL_PROMPT: '0',
    GIT_ALLOW_PROTOCOL: 'file',
    GIT_OPTIONAL_LOCKS: '0',
    GIT_AUTHOR_NAME: 'Fixture Author',
    GIT_AUTHOR_EMAIL: 'fixture@example.invalid',
    GIT_COMMITTER_NAME: 'Fixture Author',
    GIT_COMMITTER_EMAIL: 'fixture@example.invalid',
    LC_ALL: 'C',
  });
  ownPath(world, env.GIT_CONFIG_GLOBAL);
  ownPath(world, env.GIT_CONFIG_SYSTEM);
  ownPath(world, env.GIT_TEMPLATE_DIR);
  if (date) {
    env.GIT_AUTHOR_DATE = date;
    env.GIT_COMMITTER_DATE = date;
  }
  const result = spawnSync('git', [
    '--no-optional-locks',
    '-c', 'gc.auto=0',
    '-c', 'maintenance.auto=false',
    '-c', 'core.fsmonitor=false',
    '-c', 'core.quotepath=false',
    '-c', 'commit.gpgsign=false',
    '-c', `core.hooksPath=${env.GIT_TEMPLATE_DIR}`,
    '-C', cwd, ...args,
  ], { env, encoding: 'utf8', input, maxBuffer: 16 * 1024 * 1024, windowsHide: true });
  if (result.error) throw result.error;
  const statuses = Array.isArray(status) ? status : [status];
  assert(statuses.includes(result.status),
    `git ${args.join(' ')} in ${cwd}: expected ${statuses.join('/')} but got ${result.status}\n${result.stdout}${result.stderr}`);
  return result;
}
