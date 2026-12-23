import { registerCustomTheme } from '@pierre/diffs';
import type { ThemesType } from '@pierre/diffs';

/** The colors of ../diff.css, by what the code is. Every palette shares this one theme through its variables. */
const scopes: Readonly<Record<string, readonly string[]>> = {
  comment: ['comment', 'punctuation.definition.comment'],
  string: [
    'string', 'string.regexp', 'punctuation.definition.string', 'constant.numeric', 'constant.language', 'constant.character',
    'constant.other', 'support.constant', 'markup.inline.raw',
  ],
  keyword: [
    'keyword', 'storage', 'storage.type', 'storage.modifier', 'keyword.control', 'keyword.operator.new', 'keyword.operator.expression',
    'variable.language', 'markup.bold', 'markup.heading',
  ],
  text: [
    'keyword.operator', 'keyword.operator.assignment', 'storage.type.function.arrow', 'variable', 'meta.object-literal.key',
    'string variable', 'meta.template.expression',
  ],
  function: ['entity.name.function', 'support.function', 'entity.name.tag', 'support.class.component', 'entity.name.section', 'markup.underline.link'],
  type: [
    'entity.name.type', 'support.type', 'support.type.primitive', 'support.type.property-name', 'support.class',
    'entity.other.attribute-name', 'entity.other.inherited-class',
  ],
  punctuation: [
    'punctuation', 'meta.brace', 'punctuation.definition.tag', 'punctuation.separator', 'punctuation.terminator',
    'punctuation.section.embedded', 'punctuation.definition.template-expression',
  ],
};

const theme = (type: 'light' | 'dark') => ({
  name: `getcontext-${type}`,
  type,
  colors: { 'editor.background': 'var(--editor)', 'editor.foreground': 'var(--syn-text)' },
  tokenColors: Object.entries(scopes).map(([name, scope]) => ({ scope: [...scope], settings: { foreground: `var(--syn-${name})` } })),
});

for (const type of ['light', 'dark'] as const) registerCustomTheme(`getcontext-${type}`, async () => theme(type));

export const codeThemes: ThemesType = { light: 'getcontext-light', dark: 'getcontext-dark' };
