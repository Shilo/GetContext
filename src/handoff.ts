// Text handed to an agent when Git needs a fix in the code: a hook refused a
// commit, or a merge has conflicts. Like the prompt built from review notes,
// it is only copied, in English, and says exactly what the agent may not do.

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

export interface ConflictFile {
  path: string;
  /** Git's two letters for the conflict, such as "UU" or "DU". */
  code: string;
}

export interface Conflict {
  /** What Git is in the middle of, in English: "merge", "rebase", "cherry-pick". */
  operation: string;
  /**
   * The two sides by name. During a rebase Git's "ours" is the branch being
   * rebased onto, so name branches here, never "ours" or "theirs".
   */
  ours: string;
  theirs: string;
  files: readonly ConflictFile[];
}

/** What happened to a file on the two sides, from Git's status letters. */
const conflictKinds: Readonly<Record<string, string>> = {
  UU: 'both changed',
  AA: 'added on both sides',
  DU: 'deleted here, changed there',
  UD: 'changed here, deleted there',
  AU: 'added here',
  UA: 'added there',
  DD: 'deleted on both sides',
};

/** What the agent needs to resolve conflicts, leaving Git's state to the user. */
export function conflictText(place: HandoffPlace, conflict: Conflict): string {
  const files = conflict.files.map(({ path, code }) => `${path} (${conflictKinds[code] ?? 'both changed'})`);
  return [
    `Resolve the merge conflicts in ${where(place)}.`,
    `Git is in the middle of a ${conflict.operation}: ${conflict.ours} with ${conflict.theirs}.\n`
      + `Files in conflict (${files.length}):\n${fileList(files)}`,
    'Keep the intent of both sides. If they contradict each other, ask me instead of choosing.\n'
      + "Remove every conflict marker, then run the project's checks for these files.\n"
      + `Do not commit, stage, abort or continue the ${conflict.operation}. I will review the result and finish it.\n`
      + 'Tell me in one line per file what you kept.',
  ].join('\n\n');
}
