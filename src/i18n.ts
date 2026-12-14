// The interface's languages. English is bundled, so it is on screen at once and fills in any text a
// translation lacks; every other locale is its own chunk, loaded only when chosen.
import { addDictionary, registerLoader } from 'whisper-i18n/svelte';
import en from './locales/en.json';

/** Where the language picked in Settings is remembered. Without one the app follows the system language. */
export const LANGUAGE_KEY = 'getcontext-language';

addDictionary('en', en);
registerLoader(import.meta.glob(['./locales/*.json', '!./locales/en.json']));
