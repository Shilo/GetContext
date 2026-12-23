// The colors people read by, measured from the tokens themselves, in both themes.
import { describe, expect, it } from 'vitest';
import { SELECTED } from './diff/style';

const css = Object.values(import.meta.glob<string>('./*.css', { query: '?raw', import: 'default', eager: true })).join('\n');

/** A `light-dark()` token as its two hex colors, or its colorblind ones where it has some. */
function token(name: string, colorblind = false): { light: string; dark: string } {
  const pairs = [...css.matchAll(new RegExp(`--${name}: light-dark\\((#[0-9a-f]{6}), (#[0-9a-f]{6})\\)`, 'g'))];
  const pair = (colorblind && pairs[1]) || pairs[0];
  if (!pair) throw new Error(`--${name} is not a light-dark() pair of hex colors.`);
  return { light: pair[1], dark: pair[2] };
}

const linear = (hex: string) => [1, 3, 5].map((at) => parseInt(hex.slice(at, at + 2), 16) / 255)
  .map((value) => value <= 0.04045 ? value / 12.92 : ((value + 0.055) / 1.055) ** 2.4);
const luminance = ([r, g, b]: number[]) => 0.2126 * r + 0.7152 * g + 0.0722 * b;

function ratio(front: number[], back: number[]): number {
  const [dark, light] = [luminance(front), luminance(back)].sort((a, b) => a - b);
  return (light + 0.05) / (dark + 0.05);
}
const contrast = (front: string, back: string) => ratio(linear(front), linear(back));

/** CSS `color-mix(in lab, …)`, as the viewer tints a selected row: `share` percent of `base`, the rest `tint`. */
function mix(base: string, tint: string, share: number): number[] {
  const toXyz = [[0.4360747, 0.3850649, 0.1430804], [0.2225045, 0.7168786, 0.0606169], [0.0139322, 0.0971045, 0.7141733]];
  const toRgb = [[3.1338561, -1.6168667, -0.4906146], [-0.9787684, 1.9161415, 0.033454], [0.0719453, -0.2289914, 1.4052427]];
  const white = [0.96422, 1, 0.82521];
  const times = (rows: number[][], color: number[]) => rows.map((row) => row.reduce((sum, value, index) => sum + value * color[index], 0));
  // Lab's lightness and two axes are linear in these cube roots, so mixing them is mixing in Lab.
  const roots = (hex: string) => times(toXyz, linear(hex)).map((value, index) => value / white[index])
    .map((value) => value > 216 / 24389 ? Math.cbrt(value) : (24389 / 27 * value + 16) / 116);
  const under = roots(tint);
  const mixed = roots(base).map((value, index) => (value * share + under[index] * (100 - share)) / 100)
    .map((root, index) => (root ** 3 > 216 / 24389 ? root ** 3 : (116 * root - 16) / (24389 / 27)) * white[index]);
  return times(toRgb, mixed).map((value) => Math.min(1, Math.max(0, value)));
}

/** A translucent accent over a row, as a note's line and the one being picked have it. */
function under(base: string, tint: string, percent: number): number[] {
  const mixed = [1, 3, 5].map((at) => Math.round((parseInt(base.slice(at, at + 2), 16) * (100 - percent) + parseInt(tint.slice(at, at + 2), 16) * percent) / 100));
  return linear(`#${mixed.map((value) => value.toString(16).padStart(2, '0')).join('')}`);
}

// How a color looks to someone who is missing one kind of cone, in linear RGB (Machado, Oliveira and Fernandes, 2009).
const vision = {
  'no green cones': [[0.367322, 0.860646, -0.227968], [0.280085, 0.672501, 0.047413], [-0.01182, 0.04294, 0.968881]],
  'no red cones': [[0.152286, 1.052583, -0.204868], [0.114503, 0.786281, 0.099216], [-0.003882, -0.048116, 1.051998]],
  'no blue cones': [[1.255528, -0.076749, -0.178779], [-0.078411, 0.930809, 0.147602], [0.004733, 0.691367, 0.3039]],
};

/** How far apart two colors are to that person: the distance in OKLab, times 100. */
function apart(a: string, b: string, cones: number[][]): number {
  const times = (rows: number[][], color: number[]) => rows.map((row) => row.reduce((sum, value, index) => sum + value * color[index], 0));
  const lab = (hex: string) => times(
    [[0.2104542553, 0.793617785, -0.0040720468], [1.9779984951, -2.428592205, 0.4505937099], [0.0259040371, 0.7827717662, -0.808675766]],
    times([[0.4122214708, 0.5363325363, 0.0514459929], [0.2119034982, 0.6806995451, 0.1073969566], [0.0883024619, 0.2817188376, 0.6299787005]],
      times(cones, linear(hex)).map((value) => Math.min(1, Math.max(0, value)))).map(Math.cbrt));
  const [first, second] = [lab(a), lab(b)];
  return 100 * Math.hypot(...first.map((value, index) => value - second[index]));
}

const below = (fronts: string[], backs: string[], least: number, colorblind = false) => fronts.flatMap((front) => backs.flatMap((back) =>
  (['light', 'dark'] as const).map((theme) => ({ pair: `${front} on ${back}, ${theme}`, ratio: contrast(token(front, colorblind)[theme], token(back, colorblind)[theme]) }))))
  .filter(({ ratio }) => ratio < least).map(({ pair, ratio }) => `${pair}: ${ratio.toFixed(2)}`);

describe('contrast', () => {
  it('keeps the tool letters readable on the sidebar and on a selected row', () => {
    expect(below(['tool-t', 'tool-c', 'tool-x'], ['rail', 'surface', 'editor', 'selected'], 4.5)).toEqual([]);
  });

  it('keeps text readable on every surface', () => {
    expect(below(['label', 'muted', 'accent', 'amber-text'], ['rail', 'surface', 'editor', 'floating'], 4.5)).toEqual([]);
  });

  it.each([['red and green', false], ['orange and teal', true]])('keeps code readable on every row of a diff, in %s', (_, colorblind) => {
    const syntax = ['text', 'punctuation', 'comment', 'keyword', 'function', 'type', 'string'].map((name) => `syn-${name}`);
    expect([
      ...below([...syntax, 'line-number'], ['editor'], 4.5, colorblind),
      ...below(syntax, ['add-bg'], 4.5, colorblind),
      ...below(['remove-ink', 'remove-text'], ['remove-bg'], 4.5, colorblind),
      ...below(['add-text'], ['add-bg'], 4.5, colorblind),
      ...below(['word-ink'], ['add-word', 'remove-word'], 7, colorblind),
      ...below(['line-number-changed'], ['add-gutter', 'remove-gutter'], 4.5, colorblind),
    ]).toEqual([]);
  });

  it.each([['red and green', false], ['orange and teal', true]])('keeps the selected line, which the keyboard is reading, readable in %s', (_, colorblind) => {
    // The viewer's own share of a selected row's gutter.
    const gutter = { light: 75, dark: 60 };
    const failing = (['light', 'dark'] as const).flatMap((theme) => {
      const of = (name: string) => token(name, colorblind)[theme];
      const on = (front: string, back: string, share: number) => ({ pair: `${front} on selected ${back}, ${theme}`, value: ratio(linear(of(front)), mix(of(back), of('accent'), share)) });
      return [
        ...['text', 'punctuation', 'comment', 'keyword', 'function', 'type', 'string'].flatMap((name) => ['editor', 'add-bg'].map((row) => on(`syn-${name}`, row, SELECTED))),
        on('remove-ink', 'remove-bg', SELECTED),
        ...['editor', 'add-gutter', 'remove-gutter'].map((row) => on('word-ink', row, gutter[theme])),
      ];
    }).filter(({ value }) => value < 4.5).map(({ pair, value }) => `${pair}: ${value.toFixed(2)}`);
    expect(failing).toEqual([]);
  });

  it.each([['red and green', false], ['orange and teal', true]])('keeps code readable under a note and under the line being picked, in %s', (_, colorblind) => {
    const shares = ['mark', 'pick'].map((name) => {
      const found = css.match(new RegExp(`--${name}: light-dark\\(color-mix\\(in srgb, var\\(--accent\\) (\\d+)%, transparent\\), color-mix\\(in srgb, var\\(--accent\\) (\\d+)%, transparent\\)\\)`));
      if (!found) throw new Error(`--${name} is not the accent at two strengths.`);
      return { light: Number(found[1]), dark: Number(found[2]) };
    });
    const failing = (['light', 'dark'] as const).flatMap((theme) => shares.flatMap((share) => {
      const percent = share[theme];
      const of = (name: string) => token(name, colorblind)[theme];
      const on = (front: string, row: string) => ({ pair: `${front} on ${row} at ${percent}%, ${theme}`, value: ratio(linear(of(front)), under(of(row), of('accent'), percent)) });
      return [
        ...['text', 'punctuation', 'comment', 'keyword', 'function', 'type', 'string'].flatMap((name) => ['editor', 'add-bg'].map((row) => on(`syn-${name}`, row))),
        on('remove-ink', 'remove-bg'),
        ...['editor', 'add-gutter', 'remove-gutter'].map((row) => on('word-ink', row)),
      ];
    })).filter(({ value }) => value < 4.5).map(({ pair, value }) => `${pair}: ${value.toFixed(2)}`);
    expect(failing).toEqual([]);
  });

  // Green and red that match in lightness look the same without red or green cones: these were 0.2 to 2 apart.
  // The signs and the bars say it too, but nobody should need them to see which line is which.
  it.each([
    ['red and green', false, { bg: 2.9, gutter: 5.3, word: 7 }],
    ['orange and teal', true, { bg: 5, gutter: 10, word: 14 }],
  ] as const)('keeps added and removed apart for colorblind people, in %s', (_, colorblind, least) => {
    const failing = Object.entries(vision).flatMap(([who, cones]) => (['light', 'dark'] as const).flatMap((theme) =>
      Object.entries(least).map(([part, distance]) => ({ pair: `${part}, ${theme}, ${who}`, distance,
        value: apart(token(`add-${part}`, colorblind)[theme], token(`remove-${part}`, colorblind)[theme], cones) }))))
      .filter(({ value, distance }) => value < distance).map(({ pair, value }) => `${pair}: ${value.toFixed(1)}`);
    expect(failing).toEqual([]);
  });

  it('gives a field a border that can be seen', () => {
    expect(below(['field'], ['surface', 'editor', 'floating'], 3)).toEqual([]);
  });
});
