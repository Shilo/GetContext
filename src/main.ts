import { mount } from 'svelte';
import { init } from 'whisper-i18n/svelte';
import { LANGUAGE_KEY } from './i18n';
import App from './App.svelte';
import './diff.css';
import './shell.css';
import './work.css';

// The live demo's production build counts as a dev build (see vite.demo.config.ts), so the missing-text
// overlay is tied to the dev server instead: website visitors never see it.
await init({ fallback: 'en', persistKey: LANGUAGE_KEY, devOverlay: import.meta.env.MODE === 'development' });
mount(App, { target: document.getElementById('app')! });
