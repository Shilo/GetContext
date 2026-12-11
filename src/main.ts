import { mount } from 'svelte';
import App from './App.svelte';
import './shell.css';
import './work.css';

mount(App, { target: document.getElementById('app')! });
