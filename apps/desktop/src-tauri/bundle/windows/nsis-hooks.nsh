!macro NSIS_HOOK_POSTINSTALL
  DetailPrint "Installing Windows WinUSB boot drivers..."
  nsExec::ExecToLog '"$INSTDIR\drivers\install-usb-boot-drivers.cmd"'
!macroend
