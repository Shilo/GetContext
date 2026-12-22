// The colors people read by, measured from the tokens themselves, in both themes.
import { describe, expect, it } from 'vitest';

const css = Object.values(import.meta.glob<string>('./*.css', { query: '?raw', import: 'default', eager: true })).join('\n');

/** A `light-dark()` token as its two hex colors. */
function token(name: string): { light: string; dark: string } {
  const pair = css.match(new RegExp(`--${name}: light-dark\\((#[0-9a-f]{6}), (#[0-9a-f]{6})\\)`));
  if (!pair) throw new Error(`--${name} is not a light-dark() pair of hex colors.`);
  return { light: pair[1], dark: pair[2] };
}

function luminance(hex: string): number {
  const [r, g, b] = [1, 3, 5].map((at) => parseInt(hex.slice(at, at + 2), 16) / 255)
    .map((value) => value <= 0.04045 ? value / 12.92 : ((value + 0.055) / 1.055) ** 2.4);
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
}

function contrast(front: string, back: string): number {
  const [dark, light] = [luminance(front), luminance(back)].sort((a, b) => a - b);
  return (light + 0.05) / (dark + 0.05);
}

const below = (fronts: string[], backs: string[], least: number) => fronts.flatMap((front) => backs.flatMap((back) =>
  (['light', 'dark'] as const).map((theme) => ({ pair: `${front} on ${back}, ${theme}`, ratio: contrast(token(front)[theme], token(back)[theme]) }))))
  .filter(({ ratio }) => ratio < least).map(({ pair, ratio }) => `${pair}: ${ratio.toFixed(2)}`);

describe('contrast', () => {
  it('keeps the tool letters readable on the sidebar and on a selected row', () => {
    expect(below(['tool-t', 'tool-c', 'tool-x'], ['rail', 'surface', 'editor', 'selected'], 4.5)).toEqual([]);
  });

  it('keeps text readable on every surface', () => {
    expect(below(['label', 'muted', 'accent', 'amber-text'], ['rail', 'surface', 'editor', 'floating'], 4.5)).toEqual([]);
  });

  it('gives a field a border that can be seen', () => {
    expect(below(['field'], ['surface', 'editor', 'floating'], 3)).toEqual([]);
  });
});
