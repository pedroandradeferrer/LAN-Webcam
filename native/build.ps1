$ErrorActionPreference='Stop'
Set-Location "$PSScriptRoot/.."
$env:PYINSTALLER_CONFIG_DIR="$PWD\.tools\pyi-cache"
& .tools/desktop/Scripts/python -m PyInstaller --noconfirm --log-level WARN --windowed --onedir --name 'LAN Webcam 0.4.1' --distpath . --workpath .tools/pyi --specpath .tools --add-data "$PWD/native/assets:assets" --icon "$PWD/native/assets/icon.ico" --collect-binaries mediapipe --collect-submodules av --exclude-module matplotlib.tests --exclude-module scipy --exclude-module tkinter --exclude-module PySide6.QtWebEngineCore --exclude-module PySide6.QtWebEngineWidgets native/desktop.py
exit $LASTEXITCODE
