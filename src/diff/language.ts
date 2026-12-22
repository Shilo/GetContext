import { getFiletypeFromFileName } from '@pierre/diffs';
import type { SupportedLanguages } from '@pierre/diffs';

/** File types the viewer's own list leaves plain. */
const more: Readonly<Record<string, SupportedLanguages>> = {
  svg: 'xml', xaml: 'xml', axaml: 'xml', resx: 'xml', plist: 'xml',
  csproj: 'xml', fsproj: 'xml', vbproj: 'xml', props: 'xml', targets: 'xml', slnx: 'xml',
};

/** Past these sizes a file stays plain, so a large one never delays the page. */
const MAX_LINES = 2_000;
const MAX_CHARS = 160_000;

/** The language to color a file in, or 'text'. */
export function highlightLanguage(path: string, lines: number, chars: number): SupportedLanguages {
  if (lines > MAX_LINES || chars > MAX_CHARS) return 'text';
  const name = path.slice(path.lastIndexOf('/') + 1);
  const known = getFiletypeFromFileName(name);
  if (known !== 'text') return known;
  // Extensions are matched in any case, as Windows does: App.TSX is still TypeScript.
  const extension = /\.([^.]+)$/.exec(name)?.[1].toLowerCase() ?? '';
  return Object.hasOwn(more, extension) ? more[extension] : extension ? getFiletypeFromFileName(`file.${extension}`) : 'text';
}
