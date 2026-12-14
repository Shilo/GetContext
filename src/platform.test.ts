import { describe, expect, it } from 'vitest';
import { ariaShortcut, detectPlatform, primaryKey, shortcutLabel } from './platform';

describe('platform', () => {
  it('reads the desktop from each webview’s user agent', () => {
    expect(detectPlatform('Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 Chrome/143.0 Edg/143.0')).toBe('windows');
    expect(detectPlatform('Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko)')).toBe('mac');
    expect(detectPlatform('Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/605.1.15 (KHTML, like Gecko)')).toBe('linux');
  });

  it('shows shortcuts with macOS symbols in Apple’s modifier order', () => {
    expect(shortcutLabel('Ctrl+Shift+J', 'mac')).toBe('⇧⌘J');
    expect(shortcutLabel('Ctrl+\\', 'mac')).toBe('⌘\\');
    expect(shortcutLabel('Ctrl+K', 'mac')).toBe('⌘K');
    expect(shortcutLabel('Ctrl+Shift+J', 'windows')).toBe('Ctrl+Shift+J');
    expect(shortcutLabel('Ctrl+Shift+J', 'linux')).toBe('Ctrl+Shift+J');
  });

  it('names the same keys for assistive technology', () => {
    expect(ariaShortcut('Ctrl+Shift+J', 'mac')).toBe('Meta+Shift+J');
    expect(ariaShortcut('Ctrl+P', 'linux')).toBe('Control+P');
  });

  it('uses Command on macOS and Control elsewhere, never both', () => {
    const key = (init: KeyboardEventInit) => ({ ctrlKey: false, metaKey: false, ...init }) as KeyboardEvent;
    expect(primaryKey(key({ metaKey: true }), 'mac')).toBe(true);
    expect(primaryKey(key({ ctrlKey: true }), 'mac')).toBe(false);
    expect(primaryKey(key({ ctrlKey: true }), 'windows')).toBe(true);
    expect(primaryKey(key({ metaKey: true }), 'linux')).toBe(false);
    expect(primaryKey(key({ ctrlKey: true, metaKey: true }), 'windows')).toBe(false);
  });
});
