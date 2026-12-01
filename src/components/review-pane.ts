import { textOf } from '../review-client';
import type { BinaryResponse, PatchMetadata, ReviewChange, ReviewRange } from '../review-client';

export interface HistoryPatch {
  checkoutId: string;
  range: ReviewRange;
  change: ReviewChange;
  patch: BinaryResponse<PatchMetadata>;
}

export const pathKey = (path: number[]): string => path.join(',');

export function childPath(directory: number[], name: number[]): number[] {
  return directory.length ? [...directory, 47, ...name] : name;
}

export function refLabel(name: number[]): string {
  const ref = textOf(name);
  if (ref.startsWith('refs/tags/')) return `Tag · ${ref.slice(10)}`;
  if (ref.startsWith('refs/remotes/')) return `Remote · ${ref.slice(13)}`;
  return ref.replace(/^refs\/heads\//, '');
}

export function errorMessage(error: unknown, fallback: string): string {
  if (error instanceof Error && error.message) return error.message;
  return typeof error === 'string' && error ? error : fallback;
}

export function formatSize(bytes: number): string {
  const units = ['B', 'KiB', 'MiB', 'GiB', 'TiB', 'PiB'];
  const magnitude = Math.min(units.length - 1, Math.max(0, Math.floor(Math.log2(bytes) / 10)));
  return `${new Intl.NumberFormat(undefined, { maximumFractionDigits: 1 }).format(bytes / 1024 ** magnitude)} ${units[magnitude]}`;
}

export function imageMimeType(bytes: Uint8Array): string | undefined {
  const startsWith = (signature: number[], offset = 0) =>
    signature.every((byte, index) => bytes[offset + index] === byte);

  if (startsWith([137, 80, 78, 71, 13, 10, 26, 10])) return 'image/png';
  if (startsWith([255, 216, 255])) return 'image/jpeg';
  if (startsWith([71, 73, 70, 56, 55, 97]) || startsWith([71, 73, 70, 56, 57, 97])) return 'image/gif';
  if (startsWith([82, 73, 70, 70]) && startsWith([87, 69, 66, 80], 8)) return 'image/webp';
}
