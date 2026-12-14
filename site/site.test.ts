// Keeps the website's languages in step: English lives in the page itself, in the page's script and
// in locales/en.json, and the list of languages is written in four places. Nothing else compares them.
import { describe, expect, it } from 'vitest';

const raw = (files: Record<string, string>) => Object.values(files)[0] ?? '';
const page = raw(import.meta.glob<string>('./index.html', { query: '?raw', import: 'default', eager: true }));
const script = raw(import.meta.glob<string>('./assets/site.js', { query: '?raw', import: 'default', eager: true }));
const module = raw(import.meta.glob<string>('../scripts/site-i18n.js', { query: '?raw', import: 'default', eager: true }));
const localeFiles = import.meta.glob<string>('./locales/*.json', { query: '?raw', import: 'default', eager: true });

type Messages = { [key: string]: string | Messages };

/** A locale file as the library reads it: nested names joined with dots. */
function flatten(messages: Messages, prefix = '', into: Record<string, string> = {}) {
  for (const [name, value] of Object.entries(messages)) {
    if (typeof value === 'string') into[prefix + name] = value;
    else flatten(value, `${prefix}${name}.`, into);
  }
  return into;
}

const locales = Object.fromEntries(
  Object.entries(localeFiles).map(([path, text]) => [path.replace(/^.*\/|\.json$/g, ''), flatten(JSON.parse(text) as Messages)]),
);
const english = locales.en ?? {};

const decode = (text: string) => text.replace(/&quot;/g, '"').replace(/&#39;/g, "'").replace(/&lt;/g, '<').replace(/&gt;/g, '>').replace(/&amp;/g, '&');

/** Every text the page marks for translation: element text by key, then attributes by key. */
function markedText() {
  const found: [key: string, text: string][] = [];
  for (const [, , key, text] of page.matchAll(/<([a-z0-9]+)\b[^>]*\bdata-i18n="([^"]+)"[^>]*>([^<]*)<\/\1>/g)) found.push([key, decode(text)]);
  for (const [tag, pairs] of page.matchAll(/<[a-z0-9]+\b[^>]*\bdata-i18n-attr="([^"]+)"[^>]*>/g)) {
    for (const pair of pairs.split(';')) {
      const [name, key] = pair.split(':');
      const value = new RegExp(`\\s${name}="([^"]*)"`).exec(tag)?.[1];
      found.push([key, value === undefined ? `(the ${name} attribute is missing)` : decode(value)]);
    }
  }
  return found;
}

/** The text the page's script writes itself, from its `english` table. */
function scriptText() {
  const table = /const english = \{([\s\S]*?)\n {2}\};/.exec(script)?.[1] ?? '';
  return [...table.matchAll(/'([\w.]+)': '((?:[^'\\]|\\.)*)'/g)].map(([, key, text]) => [key, text.replace(/\\(.)/g, '$1')] as const);
}

describe('website languages', () => {
  it('marks every translatable element exactly once per match', () => {
    const marked = (page.match(/\bdata-i18n="/g) ?? []).length;
    const matched = [...page.matchAll(/<([a-z0-9]+)\b[^>]*\bdata-i18n="([^"]+)"[^>]*>([^<]*)<\/\1>/g)].length;
    // An element marked with data-i18n holds text only. Markup inside it would be lost on a language change.
    expect(matched).toBe(marked);
  });

  it('has the same English in the page and in locales/en.json', () => {
    const differences = markedText().filter(([key, text]) => english[key] !== text).map(([key, text]) => `${key}: page "${text}", en.json "${english[key]}"`);
    expect(differences).toEqual([]);
  });

  it('has the same English in the page script and in locales/en.json', () => {
    const written = scriptText();
    expect(written.length).toBeGreaterThan(0);
    expect(written.filter(([key, text]) => english[key] !== text).map(([key]) => key)).toEqual([]);
  });

  it('uses every key of locales/en.json, and reads no key it lacks', () => {
    const used = new Set([...markedText().map(([key]) => key), ...scriptText().map(([key]) => key)]);
    // The script can only write text it has: from its own table, or read from an element the page marks.
    const written = [...script.matchAll(/\btext\(([^;\n]*)/g)].flatMap(([, call]) => [...call.matchAll(/'([a-z]+\.[\w.]+)'/g)].map(([, key]) => key));
    expect(written).toContain('theme.light');
    expect(written.length).toBeGreaterThan(9);
    expect(written.filter((key) => !used.has(key))).toEqual([]);
    expect([...used].filter((key) => !(key in english))).toEqual([]);
    expect(Object.keys(english).filter((key) => !used.has(key))).toEqual([]);
  });

  it('lists the same languages in the page, its first script, the language module and the files', () => {
    const files = Object.keys(locales).sort();
    const listed = [.../LOCALES = \[([^\]]+)\]/.exec(module)![1].matchAll(/'([^']+)'/g)].map(([, id]) => id).sort();
    const menu = [...page.matchAll(/role="menuitemradio"[^>]* value="([^"]+)"/g)].map(([, id]) => id).sort();
    const known = [.../var known = \{([^}]+)\}/.exec(page)![1].matchAll(/: '([^']+)'/g)].map(([, id]) => id).sort();
    expect(listed).toEqual(files);
    expect(menu).toEqual(files);
    expect(known).toEqual(files);
    expect(files).toHaveLength(10);
  });

  it('translates every key in every language, with its placeholders', () => {
    const problems: string[] = [];
    const holes = (text: string) => (text.match(/\{\w+\}/g) ?? []).sort().join();
    for (const [id, messages] of Object.entries(locales)) {
      for (const [key, text] of Object.entries(english)) {
        if (!messages[key]?.trim()) problems.push(`${id}: ${key} is missing`);
        else if (holes(messages[key]) !== holes(text)) problems.push(`${id}: ${key} changes its placeholders`);
      }
      for (const key of Object.keys(messages)) if (!(key in english)) problems.push(`${id}: ${key} is not in en.json`);
    }
    expect(problems).toEqual([]);
  });
});
