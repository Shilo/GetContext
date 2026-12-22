// The words and rules for an unfinished merge, rebase or other Git operation.
import { formatNumber, t } from 'whisper-i18n/svelte';
import type { CheckoutStatus } from './client';
import type { ConflictFile, ConflictSide, OperationState } from './integrate-client';

/** Whether the status shows something that `operationState` can explain. */
export const isUnfinished = (status: CheckoutStatus): boolean =>
  status.operation !== null || status.files.some((file) => file.kind === 'conflict');

/** A file someone still has to decide about or clean up. */
export const isOpen = (file: ConflictFile): boolean => !file.resolved || file.markers;

export const openFiles = (state: OperationState): ConflictFile[] => state.files.filter(isOpen);

export function operationTitle(state: OperationState): string {
  const { operation, sourceName, targetName, step, steps } = state;
  const source = sourceName ?? state.otherSide;
  const target = targetName ?? state.thisSide;
  const at = step && steps ? { step: formatNumber(step), steps: formatNumber(steps) } : undefined;
  switch (operation) {
    case 'merge': return t('operation.title.merge', { source, target });
    case 'rebase': return at ? t('operation.title.rebaseStep', { source, target, ...at }) : t('operation.title.rebase', { source, target });
    case 'cherryPick': return t('operation.title.cherryPick', { source });
    case 'revert': return t('operation.title.revert', { source });
    case 'patch': return at ? t('operation.title.patchStep', at) : t('operation.title.patch');
    case 'bisect': return t('operation.title.bisect');
    case 'other': return state.files.length ? t('operation.title.conflicts') : t('operation.title.other');
  }
}

export function conflictText(file: ConflictFile, { thisSide, otherSide }: OperationState): string {
  const sides = { this: thisSide, other: otherSide };
  switch (file.kind) {
    case 'both_modified': return file.binary ? t('operation.kind.bothBinary') : t('operation.kind.bothModified');
    case 'both_added': return t('operation.kind.bothAdded');
    case 'deleted_here': return t('operation.kind.deletedHere', sides);
    case 'deleted_there': return t('operation.kind.deletedThere', sides);
    case 'other': return file.detail ?? t('operation.kind.other');
  }
}

/**
 * Whether only a choice settles the file. Text that both sides changed is
 * done once its markers are gone; the rest never had any.
 */
export const needsChoice = (file: ConflictFile): boolean =>
  !file.resolved && !file.markers && (file.binary || (file.kind !== 'both_modified' && file.kind !== 'both_added'));

/** "Use main’s version", or what that means when that side has no file. */
export function sideLabel(file: ConflictFile, side: Exclude<ConflictSide, 'file'>, { thisSide, otherSide }: OperationState): string {
  const name = side === 'this' ? thisSide : otherSide;
  const deleted = file.kind === (side === 'this' ? 'deleted_here' : 'deleted_there');
  return deleted ? t('operation.deleteLike', { side: name }) : t('operation.useSide', { side: name });
}

export function keepLabel(file: ConflictFile): string {
  if (file.identity === null) return t('operation.keepDeleted');
  return needsChoice(file) ? t('operation.keepFile') : t('operation.markResolved');
}

/** A message from the core: its sentence, then what Git or a hook printed. */
export function splitOutput(message: string): { text: string; output: string } {
  const at = message.indexOf('\n\n');
  return at < 0 ? { text: message, output: '' } : { text: message.slice(0, at), output: message.slice(at + 2).trim() };
}
