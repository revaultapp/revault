; Explorer right-click verbs and "Open with" entries, per user (SHCTX is HKCU
; for this currentUser installer). Labels are English-only for now.
; Not bundle.fileAssociations: Tauri's APP_ASSOCIATE takes over the .jpg default.
; The same keys, machine-wide, are in fragments/context-menu.wxs for the MSI.

!macro REVAULT_VERB ROOT LABEL ACTION
  WriteRegStr SHCTX "Software\Classes\${ROOT}" "" "${LABEL}"
  WriteRegStr SHCTX "Software\Classes\${ROOT}" "Icon" "$\"$INSTDIR\${MAINBINARYNAME}.exe$\",0"
  ; Player: up to 100 selected files (one process each), Document stops at 15.
  WriteRegStr SHCTX "Software\Classes\${ROOT}" "MultiSelectModel" "Player"
  WriteRegStr SHCTX "Software\Classes\${ROOT}\command" "" '"$INSTDIR\${MAINBINARYNAME}.exe" --action ${ACTION} "%1"'
!macroend

!macro NSIS_HOOK_POSTINSTALL
  !insertmacro REVAULT_VERB "SystemFileAssociations\image\shell\ReVault.Optimize" "Optimize with ReVault" optimize
  !insertmacro REVAULT_VERB "SystemFileAssociations\image\shell\ReVault.Privacy" "Remove metadata with ReVault" privacy
  !insertmacro REVAULT_VERB "SystemFileAssociations\video\shell\ReVault.Optimize" "Optimize with ReVault" optimize
  !insertmacro REVAULT_VERB "Directory\shell\ReVault.Dedupe" "Find duplicates with ReVault" dedupe
  WriteRegStr SHCTX "Software\Classes\ReVault.File\DefaultIcon" "" "$\"$INSTDIR\${MAINBINARYNAME}.exe$\",0"
  WriteRegStr SHCTX "Software\Classes\ReVault.File\shell\open\command" "" '"$INSTDIR\${MAINBINARYNAME}.exe" --action optimize "%1"'
  WriteRegStr SHCTX "Software\Classes\.jpg\OpenWithProgids" "ReVault.File" ""
  WriteRegStr SHCTX "Software\Classes\.jpeg\OpenWithProgids" "ReVault.File" ""
  WriteRegStr SHCTX "Software\Classes\.png\OpenWithProgids" "ReVault.File" ""
  WriteRegStr SHCTX "Software\Classes\.webp\OpenWithProgids" "ReVault.File" ""
  WriteRegStr SHCTX "Software\Classes\.heic\OpenWithProgids" "ReVault.File" ""
  WriteRegStr SHCTX "Software\Classes\.heif\OpenWithProgids" "ReVault.File" ""
  WriteRegStr SHCTX "Software\Classes\.avif\OpenWithProgids" "ReVault.File" ""
  WriteRegStr SHCTX "Software\Classes\.tif\OpenWithProgids" "ReVault.File" ""
  WriteRegStr SHCTX "Software\Classes\.tiff\OpenWithProgids" "ReVault.File" ""
  WriteRegStr SHCTX "Software\Classes\.bmp\OpenWithProgids" "ReVault.File" ""
  WriteRegStr SHCTX "Software\Classes\.jxl\OpenWithProgids" "ReVault.File" ""
  WriteRegStr SHCTX "Software\Classes\.mp4\OpenWithProgids" "ReVault.File" ""
  WriteRegStr SHCTX "Software\Classes\.mov\OpenWithProgids" "ReVault.File" ""
  WriteRegStr SHCTX "Software\Classes\.m4v\OpenWithProgids" "ReVault.File" ""
  WriteRegStr SHCTX "Software\Classes\.mkv\OpenWithProgids" "ReVault.File" ""
  WriteRegStr SHCTX "Software\Classes\.webm\OpenWithProgids" "ReVault.File" ""
  WriteRegStr SHCTX "Software\Classes\.avi\OpenWithProgids" "ReVault.File" ""
  WriteRegStr SHCTX "Software\Classes\.3gp\OpenWithProgids" "ReVault.File" ""
  WriteRegStr SHCTX "Software\Classes\.mts\OpenWithProgids" "ReVault.File" ""
  WriteRegStr SHCTX "Software\Classes\.m2ts\OpenWithProgids" "ReVault.File" ""
  WriteRegStr SHCTX "Software\Classes\.mpg\OpenWithProgids" "ReVault.File" ""
  WriteRegStr SHCTX "Software\Classes\.mpeg\OpenWithProgids" "ReVault.File" ""
  WriteRegStr SHCTX "Software\Classes\.wmv\OpenWithProgids" "ReVault.File" ""
  WriteRegStr SHCTX "Software\Classes\.dv\OpenWithProgids" "ReVault.File" ""
  System::Call "shell32::SHChangeNotify(i 0x08000000, i 0, p 0, p 0)"
!macroend

!macro NSIS_HOOK_PREUNINSTALL
  DeleteRegKey SHCTX "Software\Classes\SystemFileAssociations\image\shell\ReVault.Optimize"
  DeleteRegKey SHCTX "Software\Classes\SystemFileAssociations\image\shell\ReVault.Privacy"
  DeleteRegKey SHCTX "Software\Classes\SystemFileAssociations\video\shell\ReVault.Optimize"
  DeleteRegKey SHCTX "Software\Classes\Directory\shell\ReVault.Dedupe"
  DeleteRegKey SHCTX "Software\Classes\ReVault.File"
  DeleteRegValue SHCTX "Software\Classes\.jpg\OpenWithProgids" "ReVault.File"
  DeleteRegValue SHCTX "Software\Classes\.jpeg\OpenWithProgids" "ReVault.File"
  DeleteRegValue SHCTX "Software\Classes\.png\OpenWithProgids" "ReVault.File"
  DeleteRegValue SHCTX "Software\Classes\.webp\OpenWithProgids" "ReVault.File"
  DeleteRegValue SHCTX "Software\Classes\.heic\OpenWithProgids" "ReVault.File"
  DeleteRegValue SHCTX "Software\Classes\.heif\OpenWithProgids" "ReVault.File"
  DeleteRegValue SHCTX "Software\Classes\.avif\OpenWithProgids" "ReVault.File"
  DeleteRegValue SHCTX "Software\Classes\.tif\OpenWithProgids" "ReVault.File"
  DeleteRegValue SHCTX "Software\Classes\.tiff\OpenWithProgids" "ReVault.File"
  DeleteRegValue SHCTX "Software\Classes\.bmp\OpenWithProgids" "ReVault.File"
  DeleteRegValue SHCTX "Software\Classes\.jxl\OpenWithProgids" "ReVault.File"
  DeleteRegValue SHCTX "Software\Classes\.mp4\OpenWithProgids" "ReVault.File"
  DeleteRegValue SHCTX "Software\Classes\.mov\OpenWithProgids" "ReVault.File"
  DeleteRegValue SHCTX "Software\Classes\.m4v\OpenWithProgids" "ReVault.File"
  DeleteRegValue SHCTX "Software\Classes\.mkv\OpenWithProgids" "ReVault.File"
  DeleteRegValue SHCTX "Software\Classes\.webm\OpenWithProgids" "ReVault.File"
  DeleteRegValue SHCTX "Software\Classes\.avi\OpenWithProgids" "ReVault.File"
  DeleteRegValue SHCTX "Software\Classes\.3gp\OpenWithProgids" "ReVault.File"
  DeleteRegValue SHCTX "Software\Classes\.mts\OpenWithProgids" "ReVault.File"
  DeleteRegValue SHCTX "Software\Classes\.m2ts\OpenWithProgids" "ReVault.File"
  DeleteRegValue SHCTX "Software\Classes\.mpg\OpenWithProgids" "ReVault.File"
  DeleteRegValue SHCTX "Software\Classes\.mpeg\OpenWithProgids" "ReVault.File"
  DeleteRegValue SHCTX "Software\Classes\.wmv\OpenWithProgids" "ReVault.File"
  DeleteRegValue SHCTX "Software\Classes\.dv\OpenWithProgids" "ReVault.File"
  System::Call "shell32::SHChangeNotify(i 0x08000000, i 0, p 0, p 0)"
!macroend
