$ErrorActionPreference = "Stop"
$ProgressPreference = "SilentlyContinue"

$env:PATH = "C:\Program Files (x86)\Microsoft Visual Studio\18\BuildTools\VC\Tools\MSVC\14.51.36231\bin\Hostx64\x64;C:\Users\Alejandro\.cargo\bin;$env:PATH"
$env:LIB = "C:\Program Files (x86)\Microsoft Visual Studio\18\BuildTools\VC\Tools\MSVC\14.51.36231\lib\x64;C:\Program Files (x86)\Windows Kits\10\Lib\10.0.26100.0\um\x64;C:\Program Files (x86)\Windows Kits\10\Lib\10.0.26100.0\ucrt\x64"

Write-Host "1/3 Compilando binario release..."
cargo build --release
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

$stage = "dist\RustCarePro"
if (Test-Path $stage) { Remove-Item $stage -Recurse -Force }
New-Item -ItemType Directory -Path $stage -Force | Out-Null
Copy-Item "target\release\rustcare-gui.exe" "$stage\RustCarePro.exe"
Copy-Item "rules" "$stage\rules" -Recurse

$zipPath = "dist\RustCarePro-Portable-x64.zip"
if (Test-Path $zipPath) { Remove-Item $zipPath -Force }
Add-Type -AssemblyName System.IO.Compression.FileSystem
[System.IO.Compression.ZipFile]::CreateFromDirectory((Resolve-Path $stage).Path, (Join-Path (Get-Location).Path $zipPath))

Write-Host "2/3 Paquete portable generado en: $zipPath"

$iscc = "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe"
if (Test-Path $iscc) {
    Write-Host "3/3 Inno Setup detectado, generando instalador..."
    & $iscc "packaging\rustcare.iss"
} else {
    Write-Host "3/3 Inno Setup no instalado (opcional). Usa packaging\rustcare.iss si deseas compilar el instalador Setup.exe."
}
