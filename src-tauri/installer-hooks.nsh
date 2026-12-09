!macro NSIS_HOOK_POSTINSTALL
  WriteRegStr SHCTX "Software\Classes\${BUNDLEID}" "" "URL:Tick records"
  WriteRegStr SHCTX "Software\Classes\${BUNDLEID}" "URL Protocol" ""
  WriteRegStr SHCTX "Software\Classes\${BUNDLEID}\shell\open\command" "" '"$INSTDIR\${MAINBINARYNAME}.exe" "%1"'
!macroend

!macro NSIS_HOOK_POSTUNINSTALL
  ReadRegStr $0 SHCTX "Software\Classes\${BUNDLEID}\shell\open\command" ""
  StrCmp $0 '"$INSTDIR\${MAINBINARYNAME}.exe" "%1"' 0 +2
  DeleteRegKey SHCTX "Software\Classes\${BUNDLEID}"
!macroend
