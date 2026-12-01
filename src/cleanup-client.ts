import { Channel, invoke } from '@tauri-apps/api/core';

export type ScanOutcome = 'complete' | 'cancelled' | 'entry_limit' | 'time_limit' | 'protection_unverified';

export interface CleanupSize {
  complete: boolean;
  logical_bytes: number;
  files: number;
  issues: FilesystemIssue[];
}

export interface CleanupArtifact {
  kind: 'npm' | 'cargo' | 'svelte_kit' | 'vite';
  directory: string;
  reasons: CleanupReason[];
  size: CleanupSize;
}

interface Registration {
  path: string;
  head: string | null;
  branch: number[] | null;
  main: boolean;
  bare: boolean;
  locked: boolean;
  prunable: boolean;
}

export interface CleanupCheckout {
  path: string;
  registration: Registration | null;
  tool: 'claude' | 'codex' | 't3' | null;
  tier: 'finished' | 'review' | 'kept';
  reasons: CleanupReason[];
  size: CleanupSize;
  quiet_for_secs: number | null;
  ancestry: { state: 'unknown' } | { state: 'merged' | 'unmerged'; base_ref: string; base_oid: string };
  artifacts: CleanupArtifact[];
}

export type CleanupUpdate =
  | { event: 'checking_folders' }
  | { event: 'registration_issue'; path: string; message: string }
  | ({ event: 'checkout' } & CleanupCheckout)
  | { event: 'root_issue'; path: string; issue: FilesystemIssue }
  | { event: 'finished'; outcome: ScanOutcome };

type CleanupIssue = Extract<CleanupUpdate, { event: 'root_issue' | 'registration_issue' }>;

export interface CleanupInventory {
  candidates: { path: string; artifact: CleanupArtifact }[];
  finished: CleanupCheckout[];
  leftovers: CleanupCheckout[];
  review: CleanupCheckout[];
  kept: CleanupCheckout[];
  issues: CleanupIssue[];
  candidateBytes: number;
  incompleteSizes: boolean;
  checked: number;
}

export function emptyInventory(): CleanupInventory {
  return {
    candidates: [],
    finished: [],
    leftovers: [],
    review: [],
    kept: [],
    issues: [],
    candidateBytes: 0,
    incompleteSizes: false,
    checked: 0,
  };
}

export function recordUpdate(
  inventory: CleanupInventory,
  update: Exclude<CleanupUpdate, { event: 'checking_folders' | 'finished' }>,
): void {
  if (update.event !== 'checkout') {
    inventory.issues.push(update);
    return;
  }
  inventory.checked++;
  if (update.tier === 'kept') {
    inventory.kept.push(update);
  } else if (update.reasons.includes('unmatched_tool_folder')) {
    inventory.leftovers.push(update);
  } else {
    inventory[update.tier].push(update);
  }
  for (const artifact of update.artifacts) {
    inventory.candidates.push({ path: artifactPath(update.path, artifact.directory), artifact });
    inventory.candidateBytes += artifact.size.logical_bytes;
    inventory.incompleteSizes ||= !artifact.size.complete;
  }
}

function artifactPath(checkout: string, directory: string): string {
  const separator = /^([A-Za-z]:|\\\\)/.test(checkout) ? '\\' : '/';
  return checkout + separator + directory;
}

let nextScanId = 0;

export function scanCleanup(onUpdate: (update: CleanupUpdate) => void) {
  const scanId = ++nextScanId;
  const onUpdateChannel = new Channel<CleanupUpdate>(onUpdate);
  return {
    done: invoke<void>('scan_cleanup', { scanId, onUpdate: onUpdateChannel }),
    cancel: () => invoke<void>('cancel_cleanup', { scanId }),
  };
}

const bytes = new Intl.NumberFormat(undefined, { maximumFractionDigits: 1 });

export function formatBytes(value: number): string {
  const units = ['B', 'KiB', 'MiB', 'GiB', 'TiB'];
  let index = 0;
  while (value >= 1024 && index < units.length - 1) {
    value /= 1024;
    index++;
  }
  return `${bytes.format(value)} ${units[index]}`;
}

export function formatBranch(branch: number[]): string {
  try {
    return new TextDecoder('utf-8', { fatal: true }).decode(Uint8Array.from(branch));
  } catch {
    const hex = branch.map((byte) => byte.toString(16).padStart(2, '0')).join(' ');
    return `Git ref bytes (${hex})`;
  }
}

export const reasonLabels = {
  main_checkout: 'Main checkout. Disk sizing skipped.',
  protected_path: 'Protected path. Disk sizing skipped.',
  bare: 'Bare Git repository. No working folder to size.',
  locked: 'Git reports a locked worktree.',
  prunable_registration: 'Git reports a prunable registration.',
  unmatched_tool_folder: 'No matching registration was found among the repositories checked.',
  git_evidence_unavailable: 'Git registration only. File state, merge ancestry, and agent activity are unverified.',
  git_evidence_mismatch: 'The working files and Git evidence did not match.',
  git_evidence_limit: 'The Git evidence exceeded the scan limit.',
  in_progress: 'Git operation in progress.',
  operation_unknown: 'Git operation state is unverified.',
  active: 'The checkout is active.',
  activity_unknown: 'Agent activity is unverified.',
  recent_changes: 'Filesystem activity within 24 hours.',
  quiet_time_unknown: 'Filesystem activity could not be measured.',
  dirty: 'Git reports changed paths.',
  untracked: 'Git reports untracked paths.',
  ignored_data_unverified: 'Ignored files have unverified contents.',
  unmerged: 'The checkout commit is outside the verified base history.',
  ancestry_unknown: 'Merge ancestry is unverified.',
  tool_lifecycle_unverified: 'External removal and agent session recovery are unverified.',
  filesystem_unverified: 'The folder was only partially inspected.',
  build_manifest_unverified: 'No verified build or install manifest covers these files.',
  build_inputs_unverified: 'The required tracked build inputs could not be verified.',
  artifact_paths_unverified: 'The files in this folder could not be verified as generated.',
} as const;

export type CleanupReason = keyof typeof reasonLabels;

export const issueLabels = {
  missing: 'Path is missing.',
  reparse_point: 'A link or reparse point was skipped.',
  inaccessible: 'Some entries could not be read.',
  unexpected_type: 'An entry had an unexpected filesystem type.',
  unsafe_path: 'The path could not be used safely.',
  nested_repository: 'A nested Git repository was skipped.',
  depth_limit: 'The folder exceeded the scan depth limit.',
  changed_during_scan: 'The folder changed during the scan.',
  timestamp_unavailable: 'A file or directory timestamp was unavailable.',
  interrupted: 'The folder scan was interrupted.',
} as const;

export type FilesystemIssue = keyof typeof issueLabels;
