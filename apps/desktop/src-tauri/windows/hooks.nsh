; Installer hooks. The engine (piko-daemon.exe) keeps running after the app window closes, so
; it has to be stopped before its file can be replaced or removed.

!macro PIKO_STOP_ENGINE
  ; Ask it to quit cleanly first, then make sure it is gone.
  IfFileExists "$INSTDIR\piko.exe" 0 +2
    nsExec::Exec '"$INSTDIR\piko.exe" quit'
  nsExec::Exec 'taskkill /F /IM piko-daemon.exe'
!macroend

!macro NSIS_HOOK_PREINSTALL
  !insertmacro PIKO_STOP_ENGINE
!macroend

!macro NSIS_HOOK_PREUNINSTALL
  !insertmacro PIKO_STOP_ENGINE
  ; Remove the start-with-Windows entry the engine may have registered.
  DeleteRegValue HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "PikoWallpaper"
!macroend
