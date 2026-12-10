; Stash keeps its data in folders named after the app, not after its bundle identifier,
; so the uninstaller's "delete application data" option is extended to them. Never while
; updating: a new setup uninstalls the old version first and the notes must stay.

!macro NSIS_HOOK_POSTUNINSTALL
  ; The notification identity Stash registers for its reminder toasts (notify_identity.rs).
  ; Not while updating: the new version writes it again at its first start anyway. A
  ; portable copy still running writes it again before its next toast.
  ${If} $UpdateMode <> 1
    DeleteRegKey HKCU "Software\Classes\AppUserModelId\com.stash.stickynotes"
  ${EndIf}
  ${If} $DeleteAppDataCheckboxState = 1
  ${AndIf} $UpdateMode <> 1
    SetShellVarContext current
    ; Notes, attachments and backups
    RmDir /r "$APPDATA\Stash"
    ; WebView data
    RmDir /r "$LOCALAPPDATA\Stash\EBWebView"
    ; The install folder itself, once it is empty
    RmDir "$LOCALAPPDATA\Stash"
  ${EndIf}
!macroend
