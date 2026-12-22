; The uninstaller closes a running app, but its WebView2 processes live a
; moment longer and keep files in the data folder open. Tauri's template tries
; to delete that folder only once.
!macro NSIS_HOOK_POSTUNINSTALL
  ${If} $DeleteAppDataCheckboxState = 1
  ${AndIf} $UpdateMode <> 1
    ${For} $R0 1 50
      ${IfNot} ${FileExists} "$LOCALAPPDATA\${BUNDLEID}\*.*"
        ${ExitFor}
      ${EndIf}
      Sleep 100
      RmDir /r "$LOCALAPPDATA\${BUNDLEID}"
    ${Next}
  ${EndIf}
!macroend
