// Mounts one component of src/components/shell on an empty page, the way
// App.svelte does, over a client the test controls.
import { mount } from 'svelte';
import { init } from 'whisper-i18n/svelte';
import '../../src/i18n';
import type { Repository } from '../../src/client';
import About from '../../src/components/shell/About.svelte';
import GitSetup from '../../src/components/shell/GitSetup.svelte';
import MissingRepositories from '../../src/components/shell/MissingRepositories.svelte';
import UntrustedFolders from '../../src/components/shell/UntrustedFolders.svelte';
import type { GitReport, ShellClient, UntrustedFolder } from '../../src/shell-client';
import '../../src/shell.css';
import '../../src/work.css';

export interface Scene {
  component: 'git' | 'trust' | 'missing' | 'about';
  /** Answers to client.gitStatus(), the first one shown at once. */
  reports?: GitReport[];
  folders?: UntrustedFolder[];
  repositories?: Repository[];
  /** The next write fails with this text. */
  failure?: string;
}

declare global {
  interface Window { calls: unknown[][]; copied: string[] }
}

await init({ fallback: 'en' });
const scene: Scene = JSON.parse(document.getElementById('scene')!.textContent!);
const target = document.getElementById('app')!;
const calls: unknown[][] = window.calls = [];
window.copied = [];
Object.defineProperty(navigator, 'clipboard', { value: { writeText: async (text: string) => { window.copied.push(text); } } });

function record(...call: unknown[]) {
  calls.push(call);
  const { failure } = scene;
  scene.failure = undefined;
  if (failure) throw new Error(failure);
}

const reports = [...scene.reports ?? []];
const client: ShellClient = {
  gitStatus: async () => reports.length > 1 ? reports.splice(0, 1)[0] : reports[0],
  untrustedFolders: async () => scene.folders ?? [],
  trustFolder: async (directory) => record('trust', directory),
  forgetRepository: async (id) => { record('forget', id); return [7]; },
  indexLock: async () => null,
  appInfo: async () => ({ version: '0.1.0', commit: '0123456789' }),
  diagnostics: async () => 'GetContext 0.1.0\nGit: 2.52',
  reportError: async () => {},
  openLink: async (link) => record('open', link),
};

if (scene.component === 'git') {
  mount(GitSetup, { target, props: { client, report: reports.shift()!, onReport: (report) => { calls.push(['report', report.problem]); } } });
} else if (scene.component === 'trust') {
  mount(UntrustedFolders, { target, props: { client, scanning: false, onTrusted: () => { calls.push(['scan']); } } });
} else if (scene.component === 'missing') {
  mount(MissingRepositories, { target, props: { client, repositories: scene.repositories ?? [],
    onForgotten: (id, roots) => { calls.push(['forgotten', id, roots]); } } });
} else {
  mount(About, { target, props: { client } });
}
