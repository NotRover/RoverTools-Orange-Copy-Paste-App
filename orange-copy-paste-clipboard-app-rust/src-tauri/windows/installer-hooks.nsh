; Hooks for the NSIS installer tauri generates (bundle.windows.nsis.installerHooks
; in tauri.conf.json). Each macro runs at the point its name says.

; The Microsoft Edge WebView2 Runtime. Tauri's own step for it is off
; (webviewInstallMode "skip"): it installs without asking, and its download
; plugin cannot fetch an https link, so a PC without WebView2 got a failed install.
; Instead the installed app does the check itself: it asks before downloading
; Microsoft's installer, checks Microsoft signed it, and shows Microsoft's download
; page if there is no internet or the install fails. Exits at once when WebView2
; is already there. See src/runtime/webview_runtime.rs.
;
; Skipped on updates, which only run where the app already opened, and on silent
; installs, where nobody is there to answer; the app asks at its first launch.
!macro NSIS_HOOK_POSTINSTALL
  ${If} $UpdateMode <> 1
  ${AndIfNot} ${Silent}
    DetailPrint "Checking for the Microsoft Edge WebView2 Runtime..."
    ExecWait '"$INSTDIR\${MAINBINARYNAME}.exe" --ensure-webview2'
  ${EndIf}
!macroend
