// The hand-off that asks an agent to resolve conflicts. Like the other
// prompts it is English in every language of the app.
import type { GitOperation } from './client';
import type { ConflictFile, OperationState } from './integrate-client';
import type { PromptContext } from './notes';
import { openFiles } from './operation';

const FILE_LIMIT = 50;

const names: Record<GitOperation, string> = {
  merge: 'merge', rebase: 'rebase', cherryPick: 'cherry-pick', revert: 'revert', patch: 'patch series', bisect: 'bisect', other: 'operation',
};

function kindOf(file: ConflictFile, ours: string, theirs: string): string {
  switch (file.kind) {
    case 'both_modified': return 'both changed';
    case 'both_added': return 'added on both sides';
    case 'deleted_here': return `deleted in ${ours}, changed in ${theirs}`;
    case 'deleted_there': return `changed in ${ours}, deleted in ${theirs}`;
    case 'other': return (file.detail ?? 'in conflict').replace(/\.$/, '');
  }
}

/** Lists only the files that are still open. */
export function conflictPrompt({ folder, repository, branch }: PromptContext, state: OperationState): string {
  const { thisSide, otherSide } = state;
  const files = openFiles(state);
  const name = names[state.operation];
  const left = files.length - FILE_LIMIT;
  const listed = files.slice(0, FILE_LIMIT).map((file) => `- ${file.path} (${kindOf(file, thisSide, otherSide)})`);
  return [
    `Resolve the merge conflicts in ${folder} (repository ${repository}, branch ${branch}).`,
    '',
    `Git is in the middle of ${name === 'operation' ? 'an' : 'a'} ${name}: ${thisSide} with ${otherSide}.`,
    `Files in conflict (${files.length}):`,
    ...listed,
    ...left > 0 ? [`and ${left} more`] : [],
    '',
    'Keep the intent of both sides. If they contradict each other, ask me instead of choosing.',
    'Remove every conflict marker, then run the project\'s checks for these files.',
    `Do not commit, stage, abort or continue the ${name}. I will review the result and finish it.`,
    'Tell me in one line per file what you kept.',
  ].join('\n');
}
