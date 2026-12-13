# GetContext Inverse Spark color study

**Approved brand — solid Orchid `#D05AAD` on both Windows themes.** Keep the approved letterforms and the 16 px optical drawing. Use the app's label color for GetContext and muted text for the monospace comment. Retain the existing purple UI accents `#5341BC` and `#BEB1FF`.

[Final wordmark comparison](final-pairing.png) · [Native icon renders and taskbar studies](final-native.png) · [Production artwork and guidelines](../../brand.md)

The original ranking below favored Iris for continuity. A second comparison held comment contrast nearly constant and changed the neighboring apps. Orchid stands out near blue tools, while Iris stands out beside GraphQL and Sass. Both preserve the center opening. Orchid gives the brand a distinct role alongside purple controls. The neutral comment keeps attention on the symbol.

Windows 11 loaded both multi-size icons using LoadImageW and rendered them using DrawIconEx at 17 sizes from 16 to 256 px on ten backgrounds. The center showed the background in each render. Windows accepted and removed both temporary tray icons, but the reported tray region did not show their colored pixels. The surrounding taskbars are simulations. The later [Windows check](../../STATUS.md) confirmed the Orchid icon in the expanded tray.

[Color comparisons](palette.png) · [Windows mockups](windows.png) · [Size and blur tests](sizes.png) · [Syntax studies](syntax.png)

## Fallback brand color

Iris `#906CFF` is the alternative if we want a cooler blue-violet that matches the app’s purple accents more closely. It offers similar contrast to Orchid on the tested backgrounds, with less visual separation from purple controls. See [Iris with neutral lettering and comment](final-pairing.png) and the [small icon comparison](final-native.png).

If adopted, replace Orchid with solid Iris across both themes in the symbol, wordmarks, favicon and app icons. Preserve the Inverse Spark geometry, 16 px optical variant, neutral lettering and comment colors, and all UI tokens. Regenerate the PNG and multi-size ICO from the recolored artwork and check the README, title bar, taskbar and tray in both themes. Until then, maintain only the Orchid production assets.

## First-round ranking

The light tray and dark active tile impose opposing limits. Balancing their relative luminances puts the theoretical best minimum contrast at about 3.03:1. Iris reaches that balance within rounding. Several other hues tie at two decimals. Choosing among them is a visual judgment.

1. **Iris** keeps the app’s purple identity. The open center is easy to find at 16 px and the violet separates it from blue editor icons.
2. **Orchid** stands out most among the reference tools. It takes a cue from the second bracket color in VS Code Dark+ and the pink in Dracula. It moves the identity closer to the app’s coral deletion color.
3. **Lagoon** adapts the teal family of JetBrains Light declarations. Its contrast is competitive, though it sits close to the workspace’s teal tool indicator.
4. **Violet** is a brighter-looking, redder purple. It adds little separation from Iris at 16 px.
5. **Spectrum** moves from violet to indigo vertically. It meets the modeled Windows target but is hard to distinguish from a flat color at tray size.
6. **Periwinkle** draws on Tokyo Night’s blue function names. It is close to the blues in VS Code and Docker.
7. **Ember** revisits the warm function-name colors of Light+. It competes with Git and Postman in the mockup.
8. **Dusk** has a wider violet-to-blue shift. Its brighter edge falls below 3:1 on the light tray.
9. **Indigo** balances pure black and white well but loses definition on the active dark tile.

The sparkle stays open in the 16 px raster and the 24, 32 and 64 px renders. Under blur, the 16 px mark reads mainly as two curved halves. The strongest cue is the opening between them. The gradients add very little at this size.

## App and editor sources

[Shell tokens](../../../src/shell.css) set the light and dark accent pair to `#5341BC` and `#BEB1FF`. Accent fills use `#5843C2` and `#644ECE`. [Workspace aliases](../../../src/work.css) map focus to the accent and specify Cascadia Code, Cascadia Mono and Consolas. The study keeps the previous Consolas comment. A neutral comment measures 6.08:1 on the light page and 8.67:1 on the dark editor. The optional VS Code green treatment measures 4.85:1 and 5.13:1 on those same surfaces.

These are source theme rules relevant to JS and TS. Resolved calls can differ from declarations, and semantic tokens, nesting depth and user preferences can change the colors. Only the VS Code study in row 03 changes the pair between themes. It illustrates editor syntax, outside the proposed universal identity.

| Source | Function name | Parentheses or bracket levels | Line comment |
|---|---|---|---|
| [VS Code Light+](https://raw.githubusercontent.com/microsoft/vscode/main/extensions/theme-defaults/themes/light_plus.json) · [base](https://raw.githubusercontent.com/microsoft/vscode/main/extensions/theme-defaults/themes/light_vs.json) | #795E26 | #0431FA / #319331 / #7B3814 | #008000 |
| [VS Code Dark+](https://raw.githubusercontent.com/microsoft/vscode/main/extensions/theme-defaults/themes/dark_plus.json) · [base](https://raw.githubusercontent.com/microsoft/vscode/main/extensions/theme-defaults/themes/dark_vs.json) | #DCDCAA | #FFD700 / #DA70D6 / #179FFF | #6A9955 |
| [JetBrains expUI Dark](https://raw.githubusercontent.com/JetBrains/intellij-community/master/platform/platform-resources/src/themes/expUI/expUI_darkScheme.xml) | #56A8F5 for declarations and JS global functions, #BCBEC4 for default calls | #BCBEC4 | #7A7E85 |
| [JetBrains expUI Light](https://raw.githubusercontent.com/JetBrains/intellij-community/master/platform/platform-resources/src/themes/expUI/expUI_lightScheme.xml) | #00627A for declarations | Inherited | #8C8C8C |
| [Tokyo Night](https://raw.githubusercontent.com/enkia/tokyo-night-vscode-theme/master/themes/tokyo-night-color-theme.json) | #7AA2F7 | #698CD6 / #68B3DE / #9A7ECC | See theme |
| [Dracula](https://raw.githubusercontent.com/dracula/visual-studio-code/master/src/dracula.yml) | #50FA7B | #F8F8F2 / #FF79C6 / #8BE9FD | #6272A4 |

The [VS Code editor registry](https://raw.githubusercontent.com/microsoft/vscode/1.95.3/src/vs/editor/common/core/editorColorRegistry.ts) supplies the first three light and dark bracket levels shown here. [Bracket pair colorization](https://code.visualstudio.com/docs/editing/editingevolved#_bracket-pair-colorization) is configurable.

## Measurements

All ratios use the [W3C relative luminance formula](https://www.w3.org/WAI/WCAG22/Understanding/contrast-minimum.html). Values are foreground to background, rounded to two decimals. The [3:1 non-text contrast benchmark](https://www.w3.org/WAI/WCAG22/Understanding/non-text-contrast.html) is a design target here. Ratios use the nominal opaque color, excluding antialiased edges. Gradient results use the lowest contrast of 257 evenly spaced sRGB samples. Both gradients run top to bottom.

The Windows panels are illustrative mockups. Actual tint, wallpaper, transparency, scaling and selection states vary. The neighboring reference icons are VS Code, Git, WebStorm, Docker, Postman and Visual Studio. The blur test applies a Gaussian radius of 0.89 px at 16 px and 1.78 px at 32 px after compositing. Inspect at 100% zoom for the size comparison.

**Limit.** The light selected row gives Iris 2.79:1. Place the mark on the editor or page instead. If a selected row needs an icon, use the existing UI foreground there. The text and interactive accent tokens remain unchanged.

### Windows and extremes

| Color | HEX | White #FFFFFF | Black #000000 | Light tray #E3EBF7 | Dark tray #24262D | Light tile #F8FBFF | Dark tile #393C44 |
|---|---|---:|---:|---:|---:|---:|---:|
| Iris | #906CFF | 3.64 | 5.77 | 3.03 | 4.15 | 3.50 | 3.03 |
| Orchid | #D05AAD | 3.65 | 5.75 | 3.04 | 4.13 | 3.52 | 3.02 |
| Lagoon | #00959C | 3.63 | 5.78 | 3.03 | 4.16 | 3.50 | 3.04 |
| Violet | #9D66FF | 3.63 | 5.78 | 3.03 | 4.16 | 3.50 | 3.04 |
| Periwinkle | #7278FA | 3.63 | 5.78 | 3.03 | 4.16 | 3.50 | 3.04 |
| Indigo | #635FFF | 4.55 | 4.61 | 3.79 | 3.32 | 4.39 | 2.42 |
| Ember | #DB6120 | 3.66 | 5.74 | 3.05 | 4.13 | 3.52 | 3.02 |
| Spectrum | #9D66FF → #7E73FF | 3.63 | 5.75 | 3.02 | 4.14 | 3.50 | 3.02 |
| Dusk | #A766F3 → #707CFF | 3.49 | 5.81 | 2.91 | 4.18 | 3.36 | 3.05 |
| Light accent | #5341BC | 7.37 | 2.85 | 6.14 | 2.05 | 7.10 | 1.50 |
| Dark accent | #BEB1FF | 1.92 | 10.92 | 1.60 | 7.86 | 1.85 | 5.74 |
| Light fill | #5843C2 | 7.01 | 3.00 | 5.84 | 2.16 | 6.75 | 1.57 |
| Dark fill | #644ECE | 5.96 | 3.52 | 4.97 | 2.53 | 5.74 | 1.85 |
| Dark+ pair | #FFD700 | 1.40 | 14.97 | 1.17 | 10.77 | 1.35 | 7.86 |
| Light+ pair | #0431FA | 7.43 | 2.82 | 6.19 | 2.03 | 7.16 | 1.48 |
| JetBrains Dark declaration | #56A8F5 | 2.53 | 8.32 | 2.10 | 5.98 | 2.43 | 4.37 |
| Tokyo Night pair 3 | #9A7ECC | 3.37 | 6.23 | 2.81 | 4.48 | 3.25 | 3.27 |
| Dracula function | #50FA7B | 1.37 | 15.30 | 1.14 | 11.01 | 1.32 | 8.04 |

### App surfaces

| Color | HEX | Light page #F8F8FC | Dark page #22222D | White #FFFFFF | Dark editor #1B1B24 | Light rail #F0F0F7 | Dark rail #14141C |
|---|---|---:|---:|---:|---:|---:|---:|
| Iris | #906CFF | 3.43 | 4.33 | 3.64 | 4.70 | 3.21 | 5.04 |
| Orchid | #D05AAD | 3.45 | 4.31 | 3.65 | 4.68 | 3.22 | 5.01 |
| Lagoon | #00959C | 3.43 | 4.33 | 3.63 | 4.70 | 3.20 | 5.04 |
| Violet | #9D66FF | 3.43 | 4.33 | 3.63 | 4.70 | 3.20 | 5.04 |
| Periwinkle | #7278FA | 3.43 | 4.33 | 3.63 | 4.71 | 3.20 | 5.04 |
| Indigo | #635FFF | 4.30 | 3.45 | 4.55 | 3.75 | 4.01 | 4.02 |
| Ember | #DB6120 | 3.45 | 4.30 | 3.66 | 4.67 | 3.22 | 5.01 |
| Spectrum | #9D66FF → #7E73FF | 3.43 | 4.31 | 3.63 | 4.68 | 3.20 | 5.02 |
| Dusk | #A766F3 → #707CFF | 3.30 | 4.36 | 3.49 | 4.73 | 3.08 | 5.07 |
| Light accent | #5341BC | 6.96 | 2.14 | 7.37 | 2.32 | 6.50 | 2.49 |
| Dark accent | #BEB1FF | 1.81 | 8.18 | 1.92 | 8.89 | 1.69 | 9.53 |
| Light fill | #5843C2 | 6.61 | 2.25 | 7.01 | 2.44 | 6.18 | 2.61 |
| Dark fill | #644ECE | 5.63 | 2.64 | 5.96 | 2.87 | 5.25 | 3.07 |
| Dark+ pair | #FFD700 | 1.32 | 11.22 | 1.40 | 12.18 | 1.24 | 13.06 |
| Light+ pair | #0431FA | 7.02 | 2.12 | 7.43 | 2.30 | 6.55 | 2.46 |
| JetBrains Dark declaration | #56A8F5 | 2.38 | 6.23 | 2.53 | 6.77 | 2.23 | 7.25 |
| Tokyo Night pair 3 | #9A7ECC | 3.18 | 4.67 | 3.37 | 5.07 | 2.97 | 5.43 |
| Dracula function | #50FA7B | 1.30 | 11.46 | 1.37 | 12.45 | 1.21 | 13.35 |

### Secondary surfaces

| Color | HEX | White #FFFFFF | Dark floating #282834 | Light selection #E3DEFD | Dark selection #373154 |
|---|---|---:|---:|---:|---:|
| Iris | #906CFF | 3.64 | 4.00 | 2.79 | 3.34 |
| Orchid | #D05AAD | 3.65 | 3.98 | 2.81 | 3.32 |
| Lagoon | #00959C | 3.63 | 4.00 | 2.79 | 3.34 |
| Violet | #9D66FF | 3.63 | 4.00 | 2.79 | 3.34 |
| Periwinkle | #7278FA | 3.63 | 4.01 | 2.79 | 3.34 |
| Indigo | #635FFF | 4.55 | 3.19 | 3.50 | 2.67 |
| Ember | #DB6120 | 3.66 | 3.98 | 2.81 | 3.32 |
| Spectrum | #9D66FF → #7E73FF | 3.63 | 3.98 | 2.79 | 3.32 |
| Dusk | #A766F3 → #707CFF | 3.49 | 4.03 | 2.68 | 3.36 |
| Light accent | #5341BC | 7.37 | 1.97 | 5.66 | 1.65 |
| Dark accent | #BEB1FF | 1.92 | 7.57 | 1.48 | 6.31 |
| Light fill | #5843C2 | 7.01 | 2.08 | 5.38 | 1.73 |
| Dark fill | #644ECE | 5.96 | 2.44 | 4.58 | 2.04 |
| Dark+ pair | #FFD700 | 1.40 | 10.37 | 1.08 | 8.66 |
| Light+ pair | #0431FA | 7.43 | 1.96 | 5.71 | 1.63 |
| JetBrains Dark declaration | #56A8F5 | 2.53 | 5.76 | 1.94 | 4.81 |
| Tokyo Night pair 3 | #9A7ECC | 3.37 | 4.32 | 2.59 | 3.60 |
| Dracula function | #50FA7B | 1.37 | 10.60 | 1.05 | 8.85 |
