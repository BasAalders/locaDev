; locaDev installer hooks (tauri.conf.json: bundle.windows.nsis.installerHooks).

; The self-update keeps the version before it as locadev.previous.exe and may
; move a still-running one aside as locadev.old-<n>.exe. The uninstaller only
; knows the files it installed, so remove these too.
!macro NSIS_HOOK_POSTUNINSTALL
  Delete "$INSTDIR\locadev.previous.exe"
  Delete "$INSTDIR\locadev.old-*.exe"
  RMDir "$INSTDIR"
!macroend
