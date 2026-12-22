import { describe, expect, it } from 'vitest';
import { errorPlace, trustCommand } from './shell-client';

describe('the trust command', () => {
  it('quotes a folder only when a terminal needs it', () => {
    expect(trustCommand('C:/code/app')).toBe('git config --global --add safe.directory C:/code/app');
    expect(trustCommand('C:/My Code/app')).toBe('git config --global --add safe.directory "C:/My Code/app"');
    expect(trustCommand('%(prefix)///wsl.localhost/Ubuntu/app'))
      .toBe('git config --global --add safe.directory "%(prefix)///wsl.localhost/Ubuntu/app"');
  });
});

describe('a reported interface error', () => {
  it('names the kind and place, never the message', () => {
    const error = new TypeError('const secret = "from a file"');
    error.stack = `${error}\n    at render (http://tauri.localhost/assets/index-Bx1.js?v=2:12:340)`;
    expect(errorPlace(error)).toEqual({ kind: 'TypeError', place: 'index-Bx1.js:12:340' });
    expect(errorPlace('a rejected string')).toEqual({ kind: 'string', place: 'unknown' });
  });
});
