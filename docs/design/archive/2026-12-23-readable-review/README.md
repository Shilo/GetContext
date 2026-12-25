# Readable review: three prototypes and the app before

December 23, 2026 · [Decision and result](../../READABLE-REVIEW.md)

The owner found the app's visuals not intuitive or readable enough, the diff above all, and asked for a redesign that challenges GitHub, GitKraken, GitHub Desktop and other diff readers. Three models worked apart on the same brief and the same demo content. Open each page with `?theme=dark` or `?theme=light`.

| File | Angle |
|---|---|
| [opus.html](opus.html) ([dark](opus-dark.png), [light](opus-light.png)) | Reading code first. Real viewer output, measured contrast and tint steps. Its palette and syntax colors are the ones in the app. |
| [fable.html](fable.html) ([dark](fable-dark.png), [light](fable-light.png)) | The whole window. Its file list under the open folder, file cards and Reviewed checkbox are in the app. |
| [astra.html](astra.html) ([dark](astra-dark.png), [light](astra-light.png)) | Adversarial. Its sidebar replaced Recent work with the files. Rejected by its own strongest objection: other folders go out of sight. |
| [before-dark.png](before-dark.png), [before-light.png](before-light.png) | The app at 0.1.1. |

All three drew one bar at the top. They fit because they left out the window controls, sync and Open in. The running app needs more than a 1440 px window has, so it keeps two.

The owner approved [what was built from them](../../READABLE-REVIEW.md) on December 25, 2026.
