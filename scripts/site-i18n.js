// The website's language module, bundled with whisper-i18n into _site/assets/i18n.js by
// scripts/site.mjs. The page loads it only for a reader who needs a language other than English,
// so this file and the library cost a reader of English nothing.
import { createWhisper } from 'whisper-i18n';
import { browser } from 'whisper-i18n/browser';

// English first, then the rest in the order the menu lists them. Each has a file in site/locales.
export const LOCALES = ['en', 'es', 'zh-Hans', 'pt-BR', 'ja', 'de', 'fr', 'ko', 'tr', 'id'];

/**
 * Starts the languages. `english` holds the page's own text by key, `asked` is a language named in
 * the address for this visit, and `render` runs after each change, once the marked text is rewritten.
 */
export function start({ english, storageKey, asked, render }) {
  const whisper = createWhisper();
  whisper.addDictionary('en', english);
  whisper.registerLoader(async (locale) => {
    const response = await fetch(new URL(`locales/${locale}.json`, document.baseURI));
    if (!response.ok) throw new Error(`locales/${locale}.json answered ${response.status}`);
    return response.json();
  });
  // Detects the browser's language, remembers a choice and keeps <html lang> and dir in step.
  const language = browser(whisper, { persistKey: storageKey, locales: LOCALES });
  let forced = LOCALES.includes(asked) ? asked : '';

  // Elements name their text with data-i18n="key", and attributes with data-i18n-attr="name:key;name:key".
  function paint() {
    for (const element of document.querySelectorAll('[data-i18n]')) {
      const words = whisper.t(element.dataset.i18n);
      if (element.textContent !== words) element.textContent = words;
    }
    for (const element of document.querySelectorAll('[data-i18n-attr]')) {
      for (const pair of element.dataset.i18nAttr.split(';')) {
        const [name, key] = pair.split(':');
        element.setAttribute(name, whisper.t(key));
      }
    }
    render();
  }
  whisper.subscribe(paint);

  const ready = (forced ? whisper.init({ fallback: 'en', initial: forced }) : language.init({ fallback: 'en' })).then(paint, paint);

  return {
    ready,
    t: whisper.t,
    /** What the menu shows: the language asked for or chosen, or nothing while the browser decides. */
    choice: () => (forced && whisper.getLocale() === forced ? forced : language.getChoice() ?? ''),
    /** A choice from the menu: a locale to remember, or nothing to follow the browser again. */
    pick(locale) {
      forced = '';
      return locale ? language.setLocale(locale) : language.resetLocale().then(() => true);
    },
  };
}
