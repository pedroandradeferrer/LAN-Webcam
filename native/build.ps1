$ErrorActionPreference='Stop'
Set-Location "$PSScriptRoot/.."
$env:PYINSTALLER_CONFIG_DIR="$PWD\.tools\pyi-cache"
& .tools/desktop/Scripts/python -m PyInstaller --noconfirm --log-level WARN --windowed --onedir --name 'LAN Webcam 0.4.4' --distpath . --workpath .tools/pyi --specpath .tools --add-data "$PWD/native/assets:assets" --icon "$PWD/native/assets/icon.ico" --collect-binaries mediapipe --collect-submodules av --exclude-module matplotlib.tests --exclude-module scipy --exclude-module tkinter --exclude-module PySide6.QtWebEngineCore --exclude-module PySide6.QtWebEngineWidgets native/desktop.py
if ($LASTEXITCODE -ne 0) {exit $LASTEXITCODE}
# The receiver uses PyAV for video, Qt Widgets for raster display and no Qt Quick.
$root=Join-Path $PWD 'LAN Webcam 0.4.4/_internal'
Get-ChildItem -LiteralPath $root -File -Recurse | Where-Object {
    $_.Name -match '^opencv_videoio_ffmpeg[0-9_]+\.dll$' -or
    $_.Name -in @('opengl32sw.dll','dxcompiler.dll','dxil.dll')
} | ForEach-Object {
    Write-Output "Omit $($_.Name) $($_.Length)"
    Remove-Item -LiteralPath $_.FullName
}
