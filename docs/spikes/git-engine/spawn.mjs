import { spawnSync } from 'node:child_process';
import { performance } from 'node:perf_hooks';
const exes = process.argv.slice(2);
for (const exe of exes) {
  const t = [];
  for (let i = 0; i < 40; i++) { const s = performance.now(); spawnSync(exe, ['--version'], { windowsHide: true }); t.push(performance.now() - s); }
  t.sort((a, b) => a - b);
  console.log(exe, 'p50', t[20].toFixed(1), 'p90', t[36].toFixed(1), 'min', t[0].toFixed(1));
}
const t = [];
for (let i = 0; i < 40; i++) { const s = performance.now(); spawnSync(process.env.ComSpec, ['/c', 'exit'], { windowsHide: true }); t.push(performance.now() - s); }
t.sort((a, b) => a - b); console.log('cmd /c exit p50', t[20].toFixed(1));
