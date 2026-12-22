import { describe, expect, it } from 'vitest';
import { turnedLines, turnsDirection } from './direction';

describe('text that turns its reading direction', () => {
  it('names the new lines that have it', () => {
    const patch = '@@ -1,2 +1,3 @@\n if (admin) {\n-old \u202e line\n+/* \u202e } \u2066if (admin)\u2069 */\n+done\n';
    expect(turnedLines(patch)).toEqual([2]);
    expect(turnedLines('@@ -1 +1 @@\n-a\n+b\n')).toEqual([]);
  });

  it('leaves right-to-left letters alone', () => {
    expect(turnsDirection('שלום, مرحبا')).toBe(false);
    expect(turnsDirection('invoice\u202efdp.exe')).toBe(true);
  });
});
