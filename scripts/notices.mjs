// Writes the third-party notices from what the builds really contain:
//
//   node scripts/notices.mjs
//
//   site/THIRD-PARTY-NOTICES.txt            npm packages in the app, the website and its demo
//   src-tauri/THIRD-PARTY-NOTICES-RUST.txt  Rust crates in the Windows app
//
// The website serves the first file and the installer carries both. Run it after any dependency change.
// Needs npm ci, cargo, and network access for the notices of the packages Shiki was built from.

import { execFileSync } from 'node:child_process';
import { mkdtempSync, readdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { build } from 'vite';
import { gplGrammars, gplThemes } from './gpl-grammars.ts';

const root = resolve(fileURLToPath(new URL('..', import.meta.url)));
process.chdir(root);
const own = readFileSync('LICENSE', 'utf8');
const read = (...path) => readFileSync(join(...path), 'utf8');

/** Groups packages that share one license text, so each text appears once. */
function render(title, entries) {
  const groups = new Map();
  for (const { name, text } of entries) {
    const clean = text.replace(/\r\n/g, '\n').replace(/[ \t]+$/gm, '').replace(/^\n+|\n+$/g, '');
    const key = clean.replace(/\s+/g, ' ');
    if (!groups.has(key)) groups.set(key, { names: new Set(), text: clean });
    groups.get(key).names.add(name);
  }
  const line = '='.repeat(78);
  const parts = [...groups.values()].map(({ names, text }) => `${line}\n${[...names].join('\n')}\n${line}\n\n${text}\n`);
  return `${title}\n\nGetContext itself is under the MIT License:\n\n${own.replace(/\r\n/g, '\n').trim()}\n\n\n${parts.join('\n\n')}`;
}

/** The license and notice files of a package folder. Of "MIT or something else", the MIT text is enough. */
function licenseTexts(folder, license) {
  const files = readdirSync(folder).filter((file) => /^(licen[sc]e|copying|notice|unlicense|copyright)/i.test(file) && !/\.(html|json|spdx)$/i.test(file));
  const mit = /\bMIT\b/.test(license) && !/\bAND\b/.test(license) && files.filter((file) => /mit/i.test(file));
  return (mit && mit.length ? mit : files).flatMap((file) => {
    try {
      return [read(folder, file)];
    } catch (error) {
      if (error.code !== 'EISDIR') throw error;
      return readdirSync(join(folder, file)).map((inner) => read(folder, file, inner));
    }
  });
}

// npm: ask Vite which packages have code in the three builds.
const packages = new Set();
const collect = {
  name: 'collect-packages',
  generateBundle(_options, bundle) {
    for (const chunk of Object.values(bundle)) {
      for (const [id, module] of Object.entries(chunk.modules ?? {})) {
        const path = id.replaceAll('\\', '/').split('node_modules/').pop();
        if (module.renderedLength && path !== id.replaceAll('\\', '/')) packages.add(path.match(/^(@[^/]+\/)?[^/]+/)[0]);
      }
    }
  },
};
const common = { logLevel: 'error', plugins: [collect], worker: { plugins: () => [collect] } };
await build({ ...common, configFile: 'vite.config.ts', build: { write: false } });
await build({ ...common, configFile: 'vite.demo.config.ts', build: { write: false } });
await build({ ...common, configFile: false, build: { write: false, rollupOptions: { input: 'scripts/site-i18n.js', preserveEntrySignatures: 'strict' } } });

const npm = [];
for (const name of [...packages].sort()) {
  const folder = join('node_modules', name);
  const info = JSON.parse(read(folder, 'package.json'));
  const texts = licenseTexts(folder, info.license);
  // lru_map keeps its license in the README.
  if (!texts.length && name === 'lru_map') texts.push(read(folder, 'README.md').split(/^# MIT license$/m)[1]);
  if (!texts[0]) throw new Error(`No license text for ${name}`);
  for (const text of texts) npm.push({ name: `${name} ${info.version} (${info.license})`, text });
}

// Shiki's grammars, themes and Oniguruma engine come from packages it bundles without their notices.
// These versions are the ones in Shiki's own lockfile. Look them up again when Shiki changes.
const shikiVersion = JSON.parse(read('node_modules/shiki/package.json')).version;
if (shikiVersion !== '4.6.0') throw new Error(`Update the Shiki source versions in scripts/notices.mjs for Shiki ${shikiVersion}`);
const temp = mkdtempSync(join(tmpdir(), 'notices-'));
try {
  for (const spec of ['tm-grammars@1.32.22', 'tm-themes@1.12.12', 'vscode-oniguruma@1.7.0']) {
    const archive = execFileSync(`npm pack ${spec} --silent`, { cwd: temp, encoding: 'utf8', shell: true }).trim();
    execFileSync('tar', ['xzf', archive], { cwd: temp });
    const folder = join(temp, 'package');
    for (const file of readdirSync(folder).filter((file) => /^(license|notice)/i.test(file))) {
      const text = read(folder, file);
      // Each section is a ruled header naming the files, their source and license, then the license text.
      const sections = [...text.matchAll(/^={20,}\r?\nFiles: +(.+)\r?\nLicense: +(.+)\r?\nSPDX: +(.+)\r?\n-{20,}\r?\n([\s\S]*?)(?=^={20,}\r?$|(?![\s\S]))/gm)];
      for (const [, files, source, spdx, license] of sections) {
        // The builds leave these out. A new one under the GPL has to be left out too.
        if ([...gplGrammars, ...gplThemes].some((name) => files.trim() === `${name}.json`)) continue;
        if (/GPL|GNU/.test(spdx)) throw new Error(`${files} is under ${spdx}. Add it to scripts/gpl-grammars.ts`);
        npm.push({ name: `${spec}: ${files} (${spdx}), ${source}`, text: license });
      }
      if (!sections.length) npm.push({ name: spec, text });
    }
    rmSync(folder, { recursive: true });
  }
} finally {
  rmSync(temp, { recursive: true, force: true });
}
writeFileSync('site/THIRD-PARTY-NOTICES.txt', render('Third-party notices for GetContext: the interface, the website and the live demo', npm));

// Rust: every crate the Windows app links or builds with macros from.
const metadata = JSON.parse(
  execFileSync('cargo', ['metadata', '--locked', '--format-version', '1', '--filter-platform', 'x86_64-pc-windows-msvc', '--manifest-path', 'src-tauri/Cargo.toml'], { encoding: 'utf8', maxBuffer: 1 << 28 }),
);
const nodes = new Map(metadata.resolve.nodes.map((node) => [node.id, node]));
const reached = new Set();
const queue = [metadata.resolve.root];
while (queue.length) {
  const id = queue.pop();
  if (reached.has(id)) continue;
  reached.add(id);
  for (const dep of nodes.get(id).deps) if (dep.dep_kinds.some(({ kind }) => kind === null)) queue.push(dep.pkg);
}
const crates = metadata.packages.filter(({ id, source }) => reached.has(id) && source).sort((a, b) => a.name.localeCompare(b.name));
const folderOf = (name) => dirname(crates.find((crate) => crate.name === name).manifest_path);
// Crates published without their license file: the same text from a sibling crate, or a copy from their repository.
const missing = {
  'alloc-stdlib': () => licenseTexts(folderOf('alloc-no-stdlib'), 'BSD-3-Clause'),
  selectors: () => licenseTexts(folderOf('cssparser'), 'MPL-2.0'),
  'webview2-com': () => [read('scripts/notices/webview2-com.txt')],
  'webview2-com-macros': () => [read('scripts/notices/webview2-com.txt')],
  'webview2-com-sys': () => [read('scripts/notices/webview2-com.txt')],
};
const rust = [];
for (const { name, version, license, repository, manifest_path } of crates) {
  let texts = licenseTexts(dirname(manifest_path), license ?? '');
  if (!texts.length) texts = missing[name]?.() ?? [];
  if (!texts.length) throw new Error(`No license text for the crate ${name} ${version}`);
  // MPL-2.0 asks for the place to get the source, so every crate names its repository.
  for (const text of texts) rust.push({ name: `${name} ${version} (${license}), ${repository ?? `https://crates.io/crates/${name}`}`, text });
}
const sysroot = execFileSync('rustc', ['--print', 'sysroot'], { encoding: 'utf8' }).trim();
rust.push({ name: 'Rust standard library (MIT OR Apache-2.0), https://github.com/rust-lang/rust', text: read(sysroot, 'share/doc/cargo/LICENSE-MIT') });
rust.push({ name: 'Microsoft WebView2 loader (BSD-3-Clause), https://www.nuget.org/packages/Microsoft.Web.WebView2', text: read('scripts/notices/webview2-loader.txt') });
writeFileSync('src-tauri/THIRD-PARTY-NOTICES-RUST.txt', render('Third-party notices for GetContext: the Rust crates in the Windows app', rust));
console.log(`Wrote notices for ${packages.size} npm packages and ${crates.length} crates`);
