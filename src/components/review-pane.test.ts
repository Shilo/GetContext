import { describe, expect, it } from 'vitest';
import { bytesOf } from '../review-client';
import { childPath, imageMimeType, pathKey, refLabel } from './review-pane';

describe('Git review navigation', () => {
  it('keeps raw path bytes separate even when they decode to the same text', () => {
    expect(childPath([115, 114, 99], [255])).toEqual([115, 114, 99, 47, 255]);
    expect(childPath([], [255])).toEqual([255]);
    expect(pathKey([255])).not.toEqual(pathKey([254]));
  });

  it('distinguishes branches, remote branches and tags', () => {
    expect(refLabel(bytesOf('refs/heads/origin/main'))).toBe('origin/main');
    expect(refLabel(bytesOf('refs/remotes/origin/main'))).toBe('Remote · origin/main');
    expect(refLabel(bytesOf('refs/tags/origin/main'))).toBe('Tag · origin/main');
  });
});

describe('file preview formats', () => {
  it.each([
    ['image/png', [137, 80, 78, 71, 13, 10, 26, 10]],
    ['image/jpeg', [255, 216, 255, 224]],
    ['image/gif', bytesOf('GIF89a')],
    ['image/webp', bytesOf('RIFF\0\0\0\0WEBP')],
  ])('identifies %s from its bytes', (mime, bytes) => {
    expect(imageMimeType(Uint8Array.from(bytes))).toBe(mime);
  });

  it('rejects active content, truncated headers and unrelated RIFF files', () => {
    for (const input of ['<svg onload="alert(1)">', 'GIF89', 'RIFF\0\0\0\0WAVE']) {
      expect(imageMimeType(Uint8Array.from(bytesOf(input)))).toBeUndefined();
    }
  });
});
