# Integrated Windows toolbar

The app uses one 48-pixel top bar for checkout identity, Sync, Open in, Commands, and the three window buttons. Empty space between the checkout and actions drags the window. The window buttons occupy the far-right edge and are outside the review-control count. **Settings → Use Windows title bar** restores the system frame and saves the preference.

The verification below used the previous 44-pixel bar. Recheck the caption and drag region in WebView2 after the [December 12 layout change](PARALLEL-REVIEW.md).

WebView2 verified keyboard minimize and maximize, mouse restore and close, the drag-region double-click action, a narrow window, and the persisted Windows title bar option. The test checked the actual Windows caption inset and minimized state. [Dark screenshot](screenshots/integrated-toolbar/changes-dark.png) · [Light screenshot with colorblind diff colors](screenshots/integrated-toolbar/changes-light-colorblind.png)

| Reference | Pattern we used |
|---|---|
| VS Code | The custom title bar uses a themed control overlay and leaves room for window buttons. Keep the same contrast across the title bar and app. [VS Code window creation](https://github.com/microsoft/vscode/blob/main/src/vs/platform/windows/electron-main/windows.ts#L238) |
| GitHub Desktop | The Windows window is frameless and the rendered buttons invoke native operations through IPC. Keep minimize, maximize or restore, and close grouped at the far right. [Window creation](https://github.com/desktop/desktop/blob/development/app/src/main-process/app-window.ts#L71) · [Caption buttons](https://github.com/desktop/desktop/blob/development/app/src/ui/window/window-controls.tsx) |
| T3 Code | The window uses a short Electron overlay with theme-aware icons. Keep the main bar compact and separate window controls from application controls. [T3 window source](https://github.com/pingdotgg/t3code/blob/main/apps/desktop/src/window/DesktopWindow.ts) |

Tauri supplies drag-region and caption-action APIs on Windows. The integrated buttons are accessible HTML controls that act on the current window. Microsoft’s Snap Layout hover integration requires native hit testing. Use the Windows title bar setting for the system-drawn caption controls. Future native integration should validate DPI-aware caption insets and drag hit targets with Tao and WebView2. [Tauri window customization](https://v2.tauri.app/learn/window-customization/) · [Microsoft title bars](https://learn.microsoft.com/en-us/windows/apps/develop/title-bar) · [Windows Snap Layout guidance](https://learn.microsoft.com/en-us/windows/apps/desktop/modernize/ui/apply-snap-layout-menu)
