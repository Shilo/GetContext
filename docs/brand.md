# GetContext brand assets

Use these files to link to GetContext, feature it in a project, or write about it.

## Logos

All logos have transparent backgrounds. The previews follow your theme. Choose the `-light` file for a light background and the plain filename for a dark one.

| Preview | Best for | Download |
| --- | --- | --- |
| <picture><source media="(prefers-color-scheme: dark)" srcset="../public/brand/inline.svg"><img src="../public/brand/inline-light.svg" width="210" alt="GetContext"></picture> | Headers, directories and compact links | Dark background [SVG](https://shilo.github.io/GetContext/brand/inline.svg)<br>Light background [SVG](https://shilo.github.io/GetContext/brand/inline-light.svg) |
| <picture><source media="(prefers-color-scheme: dark)" srcset="../public/brand/stacked.svg"><img src="../public/brand/stacked-light.svg" width="290" alt="GetContext() // Git client for AI-assisted development."></picture> | README headers, articles and introductions | Dark background [SVG](https://shilo.github.io/GetContext/brand/stacked.svg)<br>Light background [SVG](https://shilo.github.io/GetContext/brand/stacked-light.svg) |

## Icons

The app icon has its own charcoal background. The symbol, called the Inverse Spark, is transparent.

| Preview | Best for | Download |
| --- | --- | --- |
| <img src="../public/brand/icon.svg" width="64" alt="GetContext on charcoal"> | Avatars, tiles and unknown backgrounds | [SVG](https://shilo.github.io/GetContext/brand/icon.svg) · [PNG 1024 px](https://shilo.github.io/GetContext/brand/icon.png) |
| <img src="../public/brand/symbol.svg" width="56" alt="Transparent Inverse Spark"> | Transparent app icons and Windows shortcuts | [SVG](https://shilo.github.io/GetContext/brand/symbol.svg) · [PNG 256 px](https://shilo.github.io/GetContext/brand/app.png) · [Windows ICO](https://shilo.github.io/GetContext/brand/app.ico) |
| <img src="../public/brand/favicon.svg" width="16" alt="GetContext favicon"> | Browser tabs and small icons | [SVG](https://shilo.github.io/GetContext/brand/favicon.svg) · [PNG 16 px](https://shilo.github.io/GetContext/brand/favicon-16.png) · [32 px](https://shilo.github.io/GetContext/brand/favicon-32.png) · [48 px](https://shilo.github.io/GetContext/brand/favicon-48.png) · [ICO](https://shilo.github.io/GetContext/brand/favicon.ico) |

## Social preview

The website and the GitHub repository share this 1280 × 640 image. [Download PNG](https://shilo.github.io/GetContext/og.png).

<img src="../public/og.png" alt="GetContext() // Git client for AI-assisted development." width="640">

## Colors

| Name | Hex | Use |
| --- | --- | --- |
| Orchid | `#D05AAD` | Inverse Spark on both themes |
| Ink | `#222233` | Lettering on light backgrounds |
| Paper | `#F1F0FA` | Lettering on dark backgrounds |
| Slate | `#5B5D74` | Comment on light backgrounds |
| Mist | `#B7B7CC` | Comment on dark backgrounds |
| Charcoal | `#1B1B24` | Icon tile and social preview |

## Link to GetContext

Save both horizontal SVGs in your site's `/brand/` folder. This link follows the reader's color preference. If your header stays dark in both themes, use `inline.svg` throughout.

```html
<a href="https://shilo.github.io/GetContext/">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="/brand/inline.svg">
    <img src="/brand/inline-light.svg" alt="GetContext" width="224" height="41">
  </picture>
</a>
```

For a square link, save `icon.svg` in the same folder.

```html
<a href="https://shilo.github.io/GetContext/">
  <img src="/brand/icon.svg" alt="GetContext" width="48" height="48">
</a>
```

## Usage guidelines

- Write **GetContext** as one word with a capital G and C. Use `GetContext()` only in the artwork and its alt text.
- Leave at least one spark's width clear around the logo. For the symbol alone, leave a quarter of its width.
- Keep the proportions and colors intact. Don't stretch, rotate, recolor or add effects to the artwork.
- Use a plain background with enough contrast. Use the icon if the name would be too small.
- Don't use the artwork as your own mark or suggest that GetContext endorses or sponsors your project.

GetContext uses the [MIT license](../LICENSE). For questions about the artwork, [open an issue](https://github.com/Shilo/GetContext/issues/new).

---

## Maintaining the brand artwork

Inverse Spark A uses the space between two symmetric parentheses to suggest AI-generated work. The custom lettering reads as a getter function. The neutral comment is outlined in Cascadia Mono. Its slashes align with the G and its last letter aligns with the outer edge of the symbol.

Orchid identifies the brand. Controls and selections retain the application's purple accents. Git changes and status indicators keep their own colors. See the [design system](../DESIGN.md) and [earlier studies](design/inverse-spark-color/README.md).

The [public masters](../public/brand/) are `symbol.svg`, the 16 px optical cut `favicon.svg`, the approved horizontal lockup `inline.svg` and the outlined `comment.svg`. Keep the symbol in the lockup identical to the standalone drawing. The `-light` suffix describes the background. Windows packaging reads the generated files in [src-tauri/icons](../src-tauri/icons/).

Run `uv run scripts/brand.py` from the repository root to regenerate both stacked logos, the light horizontal logo, tile, PNGs, ICOs, installer bitmaps and [public/og.png](../public/og.png). The [script](../scripts/brand.py) centers the 1024 px dark-background stacked logo on an opaque 1280 × 640 charcoal canvas. Keep artwork within the central 90% and the PNG under 1 MB.

The [Pages workflow](../.github/workflows/pages.yml) publishes [the website](WEBSITE.md), the brand folder and that single PNG. After changing the image, upload the same file under GitHub repository **Settings → Social preview**.

### Product copy

Use the following paragraph for the README, GitHub About, the website, package descriptions and link preview descriptions (`og:description`).

> Know what your AI agents changed. A desktop Git client for AI-assisted development: review changes across repos, turn review notes into AI prompts, commit with AI in one click, and clean up stale branches and worktrees.

If a document needs only the comment from the artwork, `// Git client for AI-assisted development.`, use its own code block as shown in the [design guide](../DESIGN.md#brand). Keep the two slashes and final period. Omit the period only in the artwork. When the stacked logo or social preview already shows the comment, skip the standalone code block.
