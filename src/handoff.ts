// Text handed to an agent when a hook refused a commit. Like the prompt built
// from review notes, it is only copied, in English, and says exactly what the
// agent may not do. Conflicts have theirs in conflict-prompt.ts.

/** Files named before "and N more". */
const MAX_FILES = 50;
/** Lines of a hook's output, from its end. The core already hid credentials in it. */
const MAX_OUTPUT_LINES = 60;

export interface HandoffPlace {
  folder: string;
  repository: string;
  /** The branch, or the folder's label when it has none. */
  branch: string;
}

const where = ({ folder, repository, branch }: HandoffPlace) => `${folder} (repository ${repository}, branch ${branch})`;

function fileList(lines: readonly string[]): string {
  const named = lines.slice(0, MAX_FILES).map((line) => `- ${line}`);
  if (lines.length > MAX_FILES) named.push(`- and ${lines.length - MAX_FILES} more`);
  return named.join('\n');
}

export interface FailedHook {
  hook: string;
  /** Redacted by the core. Empty when the hook said nothing. */
  output: string;
  /** Its exit code, when it ended with one. */
  code?: number | null;
}

/** What the agent needs to fix the cause of a refused commit. */
export function hookFailedText(place: HandoffPlace, failed: FailedHook, files: readonly string[]): string {
  const output = failed.output.split('\n').slice(-MAX_OUTPUT_LINES).map((line) => `    ${line}`.trimEnd()).join('\n');
  const code = failed.code == null ? '' : ` (exit code ${failed.code})`;
  return [
    `The ${failed.hook} hook stopped my commit in ${where(place)}. Nothing was committed.`,
    `Files in the commit (${files.length}):\n${fileList(files)}`,
    // Indented, not fenced: the output may hold a fence of its own.
    failed.output.trim() ? `End of the hook's output${code}:\n${output}` : `The hook printed nothing${code}.`,
    'Fix the cause in the code. Do not skip, disable or edit the hook, and do not commit.\n'
      + 'If the failure has nothing to do with these files, tell me instead of changing other code.',
  ].join('\n\n');
}
