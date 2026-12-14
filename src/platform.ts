/** The desktop the page runs on: WebView2 on Windows, WKWebView on macOS, WebKitGTK on Linux. */
export type Platform = 'windows' | 'mac' | 'linux';

export function detectPlatform(agent: string): Platform {
  if (/Macintosh|Mac OS X/.test(agent)) return 'mac';
  if (/Windows/.test(agent)) return 'windows';
  return 'linux';
}

export const platform: Platform = detectPlatform(typeof navigator === 'undefined' ? '' : navigator.userAgent);
export const mac = platform === 'mac';

/** Command on macOS and Control elsewhere: the modifier every app shortcut uses. */
export function primaryKey(event: KeyboardEvent, on: Platform = platform): boolean {
  return on === 'mac' ? event.metaKey && !event.ctrlKey : event.ctrlKey && !event.metaKey;
}

const macSymbols: Record<string, string> = { Ctrl: '⌘', Shift: '⇧', Alt: '⌥' };

/** A shortcut written as `Ctrl+Shift+J`, as this platform shows it: `⇧⌘J` on macOS, unchanged elsewhere. */
export function shortcutLabel(shortcut: string, on: Platform = platform): string {
  if (on !== 'mac') return shortcut;
  const keys = shortcut.split(/\+(?!$)/);
  const key = keys.pop() ?? '';
  // macOS lists modifiers in a fixed order: Control, Option, Shift, Command.
  const order = ['Alt', 'Shift', 'Ctrl'];
  return keys.sort((a, b) => order.indexOf(a) - order.indexOf(b)).map((name) => macSymbols[name] ?? name).join('') + key;
}

/** The same shortcut in `aria-keyshortcuts` form: `Control+Shift+J`, or `Meta+Shift+J` on macOS. */
export function ariaShortcut(shortcut: string, on: Platform = platform): string {
  return shortcut.split(/\+(?!$)/).map((name) => name === 'Ctrl' ? (on === 'mac' ? 'Meta' : 'Control') : name).join('+');
}

/** What the desktop calls the app that shows folders. */
export const fileManager = { windows: 'File Explorer', mac: 'Finder', linux: 'File manager' }[platform];

/** What the desktop calls the place deleted files go. */
export const trash = platform === 'windows' ? 'Recycle Bin' : 'Trash';

/** Where the operating system keeps the API keys the app saves. */
export const keyStore = { windows: 'Windows Credential Manager', mac: 'the macOS Keychain', linux: 'the system keyring' }[platform];
