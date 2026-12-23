; Included by electron-builder's NSIS script (`nsis.include` in
; electron-builder.yml), ahead of its own includes, in both the installer and
; the uninstaller.
;
; Where the app goes: %LOCALAPPDATA%\Programs\Floti\desktop, beside floti's
; own Programs\Floti\bin (customInit), unless an earlier install of Floti
; was put elsewhere or /D names a folder. The uninstall entry this installer
; writes is under the key electron-builder derives from dev.floti.desktop.
;
; After the app's files are in place (customInstall), the installer runs
; `floti install-self` from the floti.exe it just put at
; `$INSTDIR\resources\floti.exe`. That copies floti.exe, and the Node runtime
; beside it, to %LOCALAPPDATA%\Programs\Floti\bin, where the install script
; puts floti, renaming aside a floti.exe or node.exe there that is running
; rather than replacing it; puts that folder on the user's PATH (their `Path`
; value, kept an expandable string); and runs `floti setup` from there, which
; on Windows registers nothing and starts no host (the app starts the host
; when it needs one, with no console) and deletes the logon task "Floti host"
; an earlier floti registered. The desktop runs every floti it needs from
; there. What it prints goes to the details log; a failure does not fail the
; install, and the desktop tries the same step again when it starts
; (`src/main/host/local-floti.ts`).
;
; So an install ends no session. The host and its session keeper run from
; %LOCALAPPDATA%\Programs\Floti\bin, outside the install folder, which
; electron-builder's check below and the old version's uninstaller both
; leave alone (they stop every process run from inside $INSTDIR). The host
; keeps running from the copy renamed aside until the new Floti reaches it:
; a host older than Floti is restarted onto the new floti by Floti itself,
; with no question (`connectUpdatingLocalHost` in
; `src/main/host/launcher.ts`), and the keeper hands its sessions over.
;
; Except while that step has not yet worked: until then the desktop runs its
; host from `$INSTDIR\resources\floti.exe`, and the old version's
; uninstaller, which runs before any of this version's files are written,
; force-stops every process under $INSTDIR, its host and session keeper
; included, whatever this installer does. So when that floti.exe is in use (it
; cannot be opened for writing while any process runs it), the installer asks
; the host first (FLOTI_STOP_INSTALLED_HOST): `floti update-stop <client
; folder> --ask`, with the desktop's client folder.
;
; - one or more sessions: it prints the question, which says how many end and
;   that the desktop offers them back; OK stops the host for an update
;   (`--stop`, which returns once it has exited) and goes on, and Cancel quits
;   the installer with every session still running;
; - none (status 7): the host is stopped the same way, with no question;
; - anything else - no host answering, a client folder the desktop never
;   paired, a host it cannot talk to - asks nothing and leaves the host to the
;   check below.
;
; The floti.exe that asks is the one this installer carries, not the one in
; use: electron-builder packs it at `resources\floti.exe` (`dist-host\floti.exe`,
; an extraResource), and the installer writes it to its own temporary folder
; ($PLUGINSDIR), which it removes when it ends.
;
; Then the check that the app is not running (FLOTI_CHECK_APP_RUNNING), which
; asks the user to close Floti if it is still running; a silent install (/S)
; answers OK. It is electron-builder's check with one difference: it finds the
; app only by its path, a process whose program is inside $INSTDIR, and never
; by its image name. Floti.exe and the host's floti.exe differ only by case,
; and electron-builder's fallback for a computer without PowerShell
; (`tasklist` and `taskkill /IM Floti.exe`) would match the host, its keeper
; and its bridges, and end every session. Without PowerShell it looks whether
; the app's program can be opened for writing, which a running program
; cannot, and asks the user to close the app rather than ending anything.
;
; An update runs this installer with electron-builder's --updated in place of
; /S (`update_in_view` in the host's platform/installs/windows.rs). Its small
; window (FLOTI_SHOW_WINDOW) then says which step it is at, and stays until the
; new Floti's window is on screen (flotiOpenUpdated). Everything
; after the window has come is answered as a silent run answers it: the user
; has chosen the update already. The installer opens the app itself, and quits
; before electron-builder's own step would hide the window and open it.
;
; The client folder is `host-client` in the desktop's data folder,
; %LOCALAPPDATA%\Floti\desktop (`clientFolder` in src/main/host/launcher.ts).
; It and the floti.exe carried are defines, which a script including this one
; may set first to point them elsewhere.
;
; What the install adds outside $INSTDIR, which this uninstaller leaves and
; `floti uninstall` removes (docs/PACKAGING.md lists it):
; %LOCALAPPDATA%\Programs\Floti\bin and the entry for it in the user's Path;
; it also deletes the logon task "Floti host" an earlier floti registered,
; when it finds one. `floti uninstall` runs this uninstaller itself, silently
; and in place (`/S _?=$INSTDIR`).

!include "LogicLib.nsh"

!ifndef BUILD_UNINSTALLER
  ; "true" in an update that shows its window.
  Var flotiUpdating
  ; The text in the installer's window.
  Var flotiStatus
!endif

; The folder under the per-user Programs folder the app is installed in
; (`INSTALL_FOLDER` in the host's platform/installs/windows.rs).
!define FLOTI_INSTALL_FOLDER "Floti\desktop"

!macro customInit
  ; Beside floti's own folder, unless this app was installed elsewhere before
  ; (electron-builder has read that from its registry key) or /D says where.
  ReadRegStr $0 HKCU "${INSTALL_REGISTRY_KEY}" InstallLocation
  !insertmacro GetDParameter $1
  ${If} $0 == ""
  ${AndIf} $1 == ""
    StrCpy $INSTDIR "$LOCALAPPDATA\Programs\${FLOTI_INSTALL_FOLDER}"
  ${EndIf}
!macroend

!macro customCheckAppRunning
  !ifndef BUILD_UNINSTALLER
    !insertmacro FLOTI_SHOW_WINDOW
    !insertmacro FLOTI_STOP_INSTALLED_HOST
  !endif
  !insertmacro IS_POWERSHELL_AVAILABLE
  !insertmacro FLOTI_CHECK_APP_RUNNING
!macroend

; The installer's window, unless it runs silently: small, dark and with no title
; bar, with Floti's icon, the step being done and the installer's own progress
; bar. The pieces are those of electron-builder's one-click window and of the
; NSIS page behind it, whose text and colours the installer can set; what else
; they hold is hidden. The colours are the default theme's (docs/DESIGN.md).
!define FLOTI_GROUND 12131F
!define FLOTI_TEXT 9397AB
; Colours as Windows takes them: blue, green, red.
!define FLOTI_BAR 0xEDE9E9
!define FLOTI_BAR_GROUND 0x442D2B

!ifndef BUILD_UNINSTALLER
  ManifestDPIAware true

  ; The window is not seen before FLOTI_SHOW_WINDOW has made it.
  !define MUI_CUSTOMFUNCTION_GUIINIT flotiHideWindow
  Function flotiHideWindow
    ; GWL_EXSTYLE: WS_EX_APPWINDOW, WS_EX_LAYERED
    System::Call 'user32::SetWindowLongW(p $HWNDPARENT, i -20, i 0xC0000)'
    System::Call 'user32::SetLayeredWindowAttributes(p $HWNDPARENT, i 0, i 0, i 2)'
  FunctionEnd
!endif

; Sets _RETURN to VALUE scaled from 96 dots an inch to the $9 of the screen.
!macro FLOTI_SCALED _RETURN VALUE
  IntOp ${_RETURN} ${VALUE} * $9
  IntOp ${_RETURN} ${_RETURN} / 96
!macroend

; Puts the control HANDLE at X, Y, W by H, and shows it.
!macro FLOTI_PLACE HANDLE X Y W H
  !insertmacro FLOTI_SCALED $5 ${X}
  !insertmacro FLOTI_SCALED $6 ${Y}
  !insertmacro FLOTI_SCALED $7 ${W}
  !insertmacro FLOTI_SCALED $8 ${H}
  ; SWP_NOACTIVATE, SWP_FRAMECHANGED, SWP_SHOWWINDOW
  System::Call 'user32::SetWindowPos(p ${HANDLE}, p 0, i r5, i r6, i r7, i r8, i 0x70)'
!macroend

; Puts the window HANDLE over the others, without the keyboard.
!macro FLOTI_RAISE HANDLE
  ; HWND_TOPMOST, then HWND_NOTOPMOST, with SWP_ASYNCWINDOWPOS, SWP_NOACTIVATE,
  ; SWP_NOMOVE and SWP_NOSIZE
  System::Call 'user32::SetWindowPos(p ${HANDLE}, p -1, i 0, i 0, i 0, i 0, i 0x4013)'
  System::Call 'user32::SetWindowPos(p ${HANDLE}, p -2, i 0, i 0, i 0, i 0, i 0x4013)'
!macroend

; Makes the window, which electron-builder has just shown, and has the rest of
; an update run silently behind it.
!macro FLOTI_SHOW_WINDOW
  ${IfNot} ${Silent}
    System::Call 'user32::GetDpiForSystem() i .r9'
    ${If} $9 < 96 ; also a Windows without it
      StrCpy $9 96
    ${EndIf}

    ; The NSIS page, then electron-builder's over it.
    FindWindow $0 "#32770" "" $HWNDPARENT
    FindWindow $1 "#32770" "" $HWNDPARENT $0
    ShowWindow $1 ${SW_HIDE}
    ; What the window and the page hold beside the icon, the text and the bar.
    ${ForEach} $2 1 3 + 1
      GetDlgItem $3 $HWNDPARENT $2
      ShowWindow $3 ${SW_HIDE}
    ${Next}
    GetDlgItem $3 $HWNDPARENT 1028
    ShowWindow $3 ${SW_HIDE}
    GetDlgItem $3 $HWNDPARENT 1256
    ShowWindow $3 ${SW_HIDE}
    GetDlgItem $3 $0 1027
    ShowWindow $3 ${SW_HIDE}

    SetCtlColors $HWNDPARENT "" ${FLOTI_GROUND}
    SetCtlColors $0 "" ${FLOTI_GROUND}
    ; GWL_STYLE: WS_POPUP, WS_VISIBLE, WS_CLIPSIBLINGS, WS_CLIPCHILDREN
    System::Call 'user32::SetWindowLongW(p $HWNDPARENT, i -16, i 0x96000000)'
    ; DWMWA_WINDOW_CORNER_PREFERENCE: DWMWCP_ROUND, where Windows has it
    System::Call 'dwmapi::DwmSetWindowAttribute(p $HWNDPARENT, i 33, *i 2, i 4)'
    SendMessage $HWNDPARENT ${WM_SETTEXT} 0 "STR:Floti"
    System::Call 'user32::GetSystemMetrics(i 0) i .r5'
    System::Call 'user32::GetSystemMetrics(i 1) i .r6'
    !insertmacro FLOTI_SCALED $7 300
    !insertmacro FLOTI_SCALED $8 260
    IntOp $5 $5 - $7
    IntOp $5 $5 / 2
    IntOp $6 $6 - $8
    IntOp $6 $6 / 2
    System::Call 'user32::SetWindowPos(p $HWNDPARENT, p 0, i r5, i r6, i r7, i r8, i 0x30)'

    GetDlgItem $2 $HWNDPARENT 1039
    SetCtlColors $2 "" ${FLOTI_GROUND}
    !insertmacro FLOTI_SCALED $4 80
    ; IMAGE_ICON, LR_LOADFROMFILE
    System::Call 'user32::LoadImageW(p 0, w "$PLUGINSDIR\installerHeaderico.ico", i 1, i r4, i r4, i 0x10) p .r3'
    SendMessage $2 ${STM_SETIMAGE} 1 $3
    !insertmacro FLOTI_PLACE $2 110 52 80 80

    !insertmacro FLOTI_PLACE $0 0 150 300 100
    GetDlgItem $flotiStatus $0 1006
    ; WS_CHILD, WS_VISIBLE, SS_CENTER, SS_NOPREFIX
    System::Call 'user32::SetWindowLongW(p $flotiStatus, i -16, i 0x50000081)'
    SetCtlColors $flotiStatus ${FLOTI_TEXT} ${FLOTI_GROUND}
    CreateFont $3 "Segoe UI" 10 400
    SendMessage $flotiStatus ${WM_SETFONT} $3 1
    !insertmacro FLOTI_PLACE $flotiStatus 0 0 300 24

    GetDlgItem $2 $0 1004
    ; The colours are the control's own only without the user's visual style.
    System::Call 'uxtheme::SetWindowTheme(p r2, w " ", w " ")'
    System::Call 'user32::SetWindowLongW(p r2, i -20, i 0)'
    SendMessage $2 ${PBM_SETBARCOLOR} 0 ${FLOTI_BAR}
    SendMessage $2 ${PBM_SETBKCOLOR} 0 ${FLOTI_BAR_GROUND}
    !insertmacro FLOTI_PLACE $2 60 42 180 4

    ${If} ${isUpdated}
      StrCpy $flotiUpdating "true"
      SetSilent silent
      SendMessage $flotiStatus ${WM_SETTEXT} 0 "STR:Installing update${U+2026}"
    ${Else}
      SendMessage $flotiStatus ${WM_SETTEXT} 0 "STR:Installing${U+2026}"
    ${EndIf}

    ; RDW_INVALIDATE, RDW_ERASE, RDW_ALLCHILDREN, RDW_UPDATENOW
    System::Call 'user32::RedrawWindow(p $HWNDPARENT, p 0, p 0, i 0x185)'
    System::Call 'user32::SetLayeredWindowAttributes(p $HWNDPARENT, i 0, i 255, i 2)'
    !insertmacro FLOTI_RAISE $HWNDPARENT
  ${EndIf}
!macroend

; How long an update's window waits for the new Floti's, in looks of 200 ms.
!define FLOTI_WINDOW_LOOKS 100

; electron-builder puts this after its own variables and includes, which the
; function uses.
!macro customHeader
  !ifndef BUILD_UNINSTALLER
    ; Opens the updated app, waits for its window, puts that in front and ends
    ; the installer, whose own window goes with it. An app that shows no window
    ; in time is left to come up by itself. NSIS moves the bar with each step of
    ; a section, back and forth in a loop, and leaves it alone in a function.
    Function flotiOpenUpdated
      SendMessage $flotiStatus ${WM_SETTEXT} 0 "STR:Starting${U+2026}"
      FindWindow $0 "#32770" "" $HWNDPARENT
      GetDlgItem $0 $0 1004
      SendMessage $0 ${PBM_SETPOS} 30000 0 ; all of it, as NSIS counts
      ${StdUtils.ExecShellAsUser} $0 "$launchLink" "open" ""
      ${ForEach} $R0 1 ${FLOTI_WINDOW_LOOKS} + 1
        !insertmacro FLOTI_APP_WINDOW $R1
        ${If} $R1 != 0
          !insertmacro FLOTI_RAISE $R1
          ; Windows gives it the keyboard, or not while the user types elsewhere.
          System::Call 'user32::SetForegroundWindow(p R1)'
          ${Break}
        ${EndIf}
        Sleep 200
      ${Next}
      SetErrorLevel 0
      Quit
    FunctionEnd
  !endif
!macroend

; Sets _RETURN to a visible window of the app in $INSTDIR, else 0: by the path
; of the program each window belongs to.
!macro FLOTI_APP_WINDOW _RETURN
  StrCpy ${_RETURN} 0
  ${Do}
    FindWindow ${_RETURN} "" "" 0 ${_RETURN}
    ${IfThen} ${_RETURN} == 0 ${|} ${Break} ${|}
    System::Call 'user32::IsWindowVisible(p ${_RETURN}) i .R2'
    ${IfThen} $R2 == 0 ${|} ${Continue} ${|}
    System::Call 'user32::GetWindowThreadProcessId(p ${_RETURN}, *i .R3)'
    ; PROCESS_QUERY_LIMITED_INFORMATION
    System::Call 'kernel32::OpenProcess(i 0x1000, i 0, i R3) p .R4'
    ${IfThen} $R4 == 0 ${|} ${Continue} ${|}
    StrCpy $R5 ""
    System::Call 'kernel32::QueryFullProcessImageNameW(p R4, i 0, w .R5, *i ${NSIS_MAX_STRLEN})'
    System::Call 'kernel32::CloseHandle(p R4)'
    ${IfThen} $R5 == "$INSTDIR\${APP_EXECUTABLE_FILENAME}" ${|} ${Break} ${|}
  ${Loop}
!macroend

; Sets _RETURN to 0 when the app runs from $INSTDIR, else 1: by the path of
; each process through PowerShell, else by whether the app's program can be
; opened for writing. Never by image name (see the top of this file).
!macro FLOTI_APP_RUNNING _RETURN
  ${If} $IsPowerShellAvailable == 0
    nsExec::Exec `"$PowerShellPath" -C "if ((Get-CimInstance -ClassName Win32_Process | ? {$$_.Path -and $$_.Path.StartsWith('$INSTDIR\', 'CurrentCultureIgnoreCase')}).Count -gt 0) { exit 0 } else { exit 1 }"`
    Pop ${_RETURN}
  ${Else}
    StrCpy ${_RETURN} 1
    ${If} ${FileExists} "$INSTDIR\${APP_EXECUTABLE_FILENAME}"
      ClearErrors
      FileOpen $R9 "$INSTDIR\${APP_EXECUTABLE_FILENAME}" a
      ${If} ${Errors}
        StrCpy ${_RETURN} 0
      ${Else}
        FileClose $R9
      ${EndIf}
    ${EndIf}
  ${EndIf}
!macroend

; Ends every process whose program is inside $INSTDIR, by path, through
; PowerShell; FORCE is "-Force" or "". Without PowerShell it ends nothing.
!macro FLOTI_STOP_APP FORCE
  ${If} $IsPowerShellAvailable == 0
    nsExec::Exec `"$PowerShellPath" -C "Get-CimInstance -ClassName Win32_Process | ? {$$_.Path -and $$_.Path.StartsWith('$INSTDIR\', 'CurrentCultureIgnoreCase')} | % { Stop-Process -Id $$_.ProcessId ${FORCE} }"`
    Pop $R8
  ${EndIf}
!macroend

; electron-builder's _CHECK_APP_RUNNING, finding the app by path alone: asks
; to close the app (a silent run answers OK), ends it by path, and asks to
; retry or cancel while it is still running.
!macro FLOTI_CHECK_APP_RUNNING
  ; electron-builder declares $CmdPath for its own check, which this replaces;
  ; reading it keeps makensis, run with warnings as errors, from refusing an
  ; unused variable.
  StrCpy $R7 $CmdPath
  !insertmacro FLOTI_APP_RUNNING $R0
  ${If} $R0 == 0
    ${If} ${Cmd} `MessageBox MB_OKCANCEL|MB_ICONEXCLAMATION "$(appRunning)" /SD IDOK IDCANCEL`
      Quit
    ${EndIf}
    DetailPrint "$(appClosing)"
    StrCpy $R1 0
    ${Do}
      ${If} $R1 < 2
        !insertmacro FLOTI_STOP_APP ""
      ${Else}
        !insertmacro FLOTI_STOP_APP "-Force"
      ${EndIf}
      Sleep 1000
      !insertmacro FLOTI_APP_RUNNING $R0
      ${IfThen} $R0 != 0 ${|} ${Break} ${|}
      IntOp $R1 $R1 + 1
      ${If} $R1 > 4
        ${If} ${Cmd} `MessageBox MB_RETRYCANCEL|MB_ICONEXCLAMATION "$(appCannotBeClosed)" /SD IDCANCEL IDCANCEL`
          Quit
        ${EndIf}
        StrCpy $R1 0
      ${EndIf}
    ${Loop}
  ${EndIf}
!macroend

!macro customInstall
  DetailPrint "Putting floti in %LOCALAPPDATA%\Programs\Floti\bin and setting up the host."
  nsExec::ExecToLog `"$INSTDIR\resources\floti.exe" install-self`
  Pop $0 ; the exit status, or "error" when it could not run
  ${If} $flotiUpdating == "true"
    Call flotiOpenUpdated
  ${EndIf}
!macroend

!ifndef FLOTI_UPDATE_STOP_EXE
  !define FLOTI_UPDATE_STOP_EXE "${PROJECT_DIR}\dist-host\floti.exe"
!endif
!ifndef FLOTI_CLIENT_FOLDER
  !define FLOTI_CLIENT_FOLDER "$LOCALAPPDATA\Floti\desktop\host-client"
!endif

; Asks a host still running from inside $INSTDIR to stop before the install's
; files are removed.
!macro FLOTI_STOP_INSTALLED_HOST
  ${If} ${FileExists} "$INSTDIR\resources\floti.exe"
    ClearErrors
    FileOpen $3 "$INSTDIR\resources\floti.exe" a
    ${If} ${Errors}
      ; In use: a host, keeper or bridge of this install runs from inside it.
      !insertmacro FLOTI_UPDATE_STOP
    ${Else}
      FileClose $3
    ${EndIf}
  ${EndIf}
!macroend

!macro FLOTI_UPDATE_STOP
  InitPluginsDir
  File "/oname=$PLUGINSDIR\floti-update-stop.exe" "${FLOTI_UPDATE_STOP_EXE}"
  nsExec::ExecToStack `"$PLUGINSDIR\floti-update-stop.exe" update-stop "${FLOTI_CLIENT_FOLDER}" --ask`
  Pop $0 ; the exit status, or "error" when it could not run
  Pop $1 ; the question, when there is one
  StrCpy $2 ""
  ${If} $0 == 7
    StrCpy $2 "stop"
  ${ElseIf} $0 == 0
    ${If} ${Cmd} `MessageBox MB_OKCANCEL|MB_ICONEXCLAMATION "$1" /SD IDOK IDCANCEL`
      Quit
    ${EndIf}
    StrCpy $2 "stop"
  ${EndIf}
  ${If} $2 == "stop"
    DetailPrint "Stopping the local host on this PC."
    nsExec::Exec `"$PLUGINSDIR\floti-update-stop.exe" update-stop "${FLOTI_CLIENT_FOLDER}" --stop`
    Pop $0
  ${EndIf}
  Delete "$PLUGINSDIR\floti-update-stop.exe"
!macroend
