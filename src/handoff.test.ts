import { describe, expect, it } from 'vitest';
import { conflictText, hookFailedText } from './handoff';

const place = { folder: 'C:\\work\\shop', repository: 'shop', branch: 'feat/cart' };

describe('hookFailedText', () => {
  it('names the exact files, the end of the output and the limits', () => {
    expect(hookFailedText(place, { hook: 'pre-commit', output: 'src/a.ts\n\n  3:1  error\n```', code: 1 }, ['src/a.ts', 'src/b.ts'])).toBe(
      `The pre-commit hook stopped my commit in C:\\work\\shop (repository shop, branch feat/cart). Nothing was committed.

Files in the commit (2):
- src/a.ts
- src/b.ts

End of the hook's output (exit code 1):
    src/a.ts

      3:1  error
    \`\`\`

Fix the cause in the code. Do not skip, disable or edit the hook, and do not commit.
If the failure has nothing to do with these files, tell me instead of changing other code.`,
    );
  });

  it('keeps the last 60 lines and the first 50 files', () => {
    const output = Array.from({ length: 70 }, (_, line) => `line ${line}`).join('\n');
    const files = Array.from({ length: 53 }, (_, file) => `f${file}`);
    const text = hookFailedText(place, { hook: 'pre-commit', output, code: null }, files);
    expect(text).not.toContain('line 9\n');
    expect(text).toContain('    line 10\n');
    expect(text).toContain("End of the hook's output:\n");
    expect(text).toContain('Files in the commit (53):');
    expect(text).toContain('- f49\n- and 3 more\n');
  });

  it('says so when the hook printed nothing', () => {
    expect(hookFailedText(place, { hook: 'commit-msg', output: '', code: 2 }, ['a'])).toContain('The hook printed nothing (exit code 2).');
  });
});

describe('conflictText', () => {
  it('says what each side did and leaves the operation to the user', () => {
    expect(conflictText(place, {
      operation: 'rebase', ours: 'main', theirs: 'feat/cart',
      files: [{ path: 'a.ts', code: 'UU' }, { path: 'b.ts', code: 'DU' }, { path: 'c.ts', code: 'AA' }],
    })).toBe(
      `Resolve the merge conflicts in C:\\work\\shop (repository shop, branch feat/cart).

Git is in the middle of a rebase: main with feat/cart.
Files in conflict (3):
- a.ts (both changed)
- b.ts (deleted here, changed there)
- c.ts (added on both sides)

Keep the intent of both sides. If they contradict each other, ask me instead of choosing.
Remove every conflict marker, then run the project's checks for these files.
Do not commit, stage, abort or continue the rebase. I will review the result and finish it.
Tell me in one line per file what you kept.`,
    );
  });
});
