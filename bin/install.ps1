# Instala Executor en Windows para el usuario actual, sin permisos de
# administrador: el ejecutable va a %LOCALAPPDATA%\Programs\Executor y queda un
# acceso directo en el menú Inicio. Desde ahí, Executor se actualiza solo.
#
#   bin\install.ps1            compila este repositorio (hace falta Rust y las
#                              herramientas de compilación de Visual Studio)
#   bin\install.ps1 -Release   descarga el ejecutable de la última release
#   bin\install.ps1 -Desinstalar
#
# Si Windows no deja correr guiones, ábrelo así:
#   powershell -ExecutionPolicy Bypass -File bin\install.ps1 -Release
param(
    [switch]$Release,
    [switch]$Desinstalar
)

$ErrorActionPreference = 'Stop'
$repositorio = 'Camilo404/executor'
$carpeta = Join-Path $env:LOCALAPPDATA 'Programs\Executor'
$exe = Join-Path $carpeta 'executor.exe'
$acceso = Join-Path ([Environment]::GetFolderPath('Programs')) 'Executor.lnk'

if ($Desinstalar) {
    Remove-Item $acceso -Force -ErrorAction SilentlyContinue
    Remove-Item $carpeta -Recurse -Force -ErrorAction SilentlyContinue
    Write-Host 'Executor desinstalado. La configuración sigue en' (Join-Path $env:APPDATA 'executor')
    exit 0
}

if ($Release) {
    $ultima = Invoke-RestMethod "https://api.github.com/repos/$repositorio/releases/latest"
    $archivo = $ultima.assets | Where-Object { $_.name -like '*-x86_64-windows.exe' } | Select-Object -First 1
    if (-not $archivo) {
        throw "La release $($ultima.tag_name) no trae ejecutable para Windows."
    }
    $origen = Join-Path ([IO.Path]::GetTempPath()) $archivo.name
    Write-Host "Descargando $($archivo.name)…"
    Invoke-WebRequest $archivo.browser_download_url -OutFile $origen -UseBasicParsing
    if ($archivo.digest) {
        $esperado = ($archivo.digest -replace '^sha256:', '').ToUpper()
        $calculado = (Get-FileHash $origen -Algorithm SHA256).Hash
        if ($calculado -ne $esperado) {
            Remove-Item $origen -Force
            throw 'El ejecutable descargado no coincide con el publicado (SHA-256): no se instala.'
        }
    }
    $version = $ultima.tag_name.TrimStart('v')
} else {
    $raiz = Split-Path -Parent $PSScriptRoot
    Push-Location $raiz
    try {
        # La versión, como en el PKGBUILD: la última etiqueta `v…` y, si hay
        # commits después, cuántos y cuál (`0.2.3.r2.gabc1234`).
        $ErrorActionPreference = 'Continue'
        $etiqueta = git describe --tags --abbrev=0 --match 'v[0-9]*' 2>$null
        if ($LASTEXITCODE -eq 0 -and $etiqueta) {
            $version = $etiqueta.Substring(1)
            $despues = git rev-list --count "$etiqueta..HEAD"
        } else {
            $version = (Select-String -Path Cargo.toml -Pattern '^version = "(.*)"' |
                Select-Object -First 1).Matches[0].Groups[1].Value
            $despues = git rev-list --count HEAD
        }
        if ($despues -and $despues -ne '0') {
            $version = "$version.r$despues.g$(git rev-parse --short HEAD)"
        }
        $ErrorActionPreference = 'Stop'

        $env:EXECUTOR_VERSION = $version
        cargo build --release --locked
        if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
        $origen = Join-Path $raiz 'target\release\executor.exe'
    } finally {
        Pop-Location
    }
}

New-Item -ItemType Directory -Force $carpeta | Out-Null
# Si Executor está abierto, su ejecutable no se puede sobrescribir, pero sí
# renombrar: el viejo se borra la próxima vez que se abra.
if (Test-Path $exe) {
    $viejo = Join-Path $carpeta 'executor.old.exe'
    Remove-Item $viejo -Force -ErrorAction SilentlyContinue
    Move-Item $exe $viejo -Force
}
Copy-Item $origen $exe

$shell = New-Object -ComObject WScript.Shell
$enlace = $shell.CreateShortcut($acceso)
$enlace.TargetPath = $exe
$enlace.WorkingDirectory = $env:USERPROFILE
$enlace.Description = 'Desktop launcher for development projects'
$enlace.Save()

Write-Host "Executor $version instalado en $exe"
Write-Host 'Ábrelo desde el menú Inicio.'
