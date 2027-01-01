; Hooks for the NSIS installer tauri generates (bundle.windows.nsis.installerHooks
; in tauri.conf.json). Each macro runs at the point its name says.

; The app's own setup window (src/setup/), in place of the pages below. It runs before
; the first page, asks for the folders, and runs this installer again with /S to do
; the work. Exit code 0 means it dealt with everything, closing it included. Any other
; code, or no window at all, and the standard pages go on as if it was never here.
;
; Updates from inside the app (/P) and silent installs (/S) never get here, so they
; work as they always did.
;
; The path is from the folder of the script tauri generates, target/release/nsis/x64.
; The same file is installed later, and NSIS keeps one copy of it.
!define MUI_CUSTOMFUNCTION_GUIINIT ShowSetupWindow
Function ShowSetupWindow
  ClearErrors
  ${GetOptions} $CMDLINE "/P" $0
  ${IfNot} ${Errors}
    Return
  ${EndIf}
  InitPluginsDir
  File "/oname=$PLUGINSDIR\Setup.exe" "..\..\notrover-smart-clipboard-app-rust.exe"
  ClearErrors
  ExecWait '"$PLUGINSDIR\Setup.exe" --setup-window "$EXEPATH"' $0
  ${IfNot} ${Errors}
  ${AndIf} $0 == "0"
    Quit
  ${EndIf}
  ClearErrors
FunctionEnd

; "Delete the application data" in the uninstaller deletes the standard folder. The
; app deletes its files from the folders the user chose, while it is still here and
; once it is closed.
!macro NSIS_HOOK_PREUNINSTALL
  ${If} $DeleteAppDataCheckboxState = 1
  ${AndIf} $UpdateMode <> 1
    !insertmacro CheckIfAppIsRunning "$INSTDIR\${MAINBINARYNAME}.exe" "${PRODUCTNAME}"
    ExecWait '"$INSTDIR\${MAINBINARYNAME}.exe" --remove-data'
  ${EndIf}
!macroend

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
