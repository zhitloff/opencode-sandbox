#Requires -Version 5.1
<#
.SYNOPSIS
Собирает OpenCode Sandbox для Windows и упаковывает в ZIP.

.DESCRIPTION
Сборка выполняется через release-профиль Cargo. В архив попадает папка
«OpenCode Sandbox» с исполняемым файлом «OpenCode Sandbox.exe»; рядом
создаётся файл контрольных сумм SHA256SUMS-windows-<арх>.txt.

.PARAMETER Target
Rust-таргет: x86_64-pc-windows-msvc (x64) или aarch64-pc-windows-msvc (arm64).

.PARAMETER OutDir
Каталог для готовых файлов. По умолчанию dist относительно корня проекта.

.PARAMETER Version
Версия сборки. По умолчанию берётся VERSION из окружения или из Cargo.toml.

.PARAMETER SkipBuild
Не запускать cargo build, использовать уже собранный бинарник.

.EXAMPLE
scripts\package-windows.ps1
#>
param(
    [string]$Target = "x86_64-pc-windows-msvc",
    [string]$OutDir = "dist",
    [string]$Version = "",
    [switch]$SkipBuild
)

$ErrorActionPreference = "Stop"

$Root = Split-Path -Parent $PSScriptRoot
$BinName = "opencode-sandbox"

function Resolve-FromRoot([string]$Path) {
    if ([System.IO.Path]::IsPathRooted($Path)) {
        return $Path
    }
    return Join-Path $Root $Path
}

function Get-VersionFromCargo {
    $inSection = $false
    foreach ($line in Get-Content -LiteralPath (Join-Path $Root "Cargo.toml")) {
        if ($line -match '^\[workspace\.package\]') {
            $inSection = $true
            continue
        }
        if ($line -match '^\[') {
            $inSection = $false
        }
        if ($inSection -and $line -match '^version\s*=\s*"([^"]+)"') {
            return $Matches[1]
        }
    }
    return $null
}

switch ($Target) {
    "x86_64-pc-windows-msvc" { $Arch = "x64" }
    "aarch64-pc-windows-msvc" { $Arch = "arm64" }
    default {
        Write-Error "Неподдерживаемый target: $Target (ожидается x86_64-pc-windows-msvc или aarch64-pc-windows-msvc)"
        exit 1
    }
}

if ([string]::IsNullOrWhiteSpace($Version)) {
    $Version = $env:VERSION
}
if ([string]::IsNullOrWhiteSpace($Version)) {
    $Version = Get-VersionFromCargo
}
if ([string]::IsNullOrWhiteSpace($Version)) {
    Write-Error "Не удалось определить версию из Cargo.toml"
    exit 1
}

$OutDirPath = Resolve-FromRoot $OutDir
New-Item -ItemType Directory -Path $OutDirPath -Force | Out-Null
$OutDirPath = (Resolve-Path -LiteralPath $OutDirPath).Path

Push-Location $Root
try {
    if (-not $SkipBuild) {
        Write-Host "==> Сборка $BinName $Version для $Target"
        & cargo build --release --locked --target $Target -p $BinName
        if ($LASTEXITCODE -ne 0) {
            throw "cargo build завершился с кодом $LASTEXITCODE"
        }
    }

    $Bin = Join-Path $Root "target\$Target\release\$BinName.exe"
    if (-not (Test-Path -LiteralPath $Bin -PathType Leaf)) {
        Write-Error "Не найден бинарник: $Bin"
        exit 1
    }

    $StageName = "OpenCode Sandbox"
    $Stage = Join-Path $OutDirPath $StageName
    if (Test-Path -LiteralPath $Stage) {
        Remove-Item -LiteralPath $Stage -Recurse -Force
    }
    New-Item -ItemType Directory -Path $Stage -Force | Out-Null

    $StageExe = Join-Path $Stage "$StageName.exe"
    Copy-Item -LiteralPath $Bin -Destination $StageExe

    $ZipName = "OpenCode-Sandbox-$Version-windows-$Arch.zip"
    $Zip = Join-Path $OutDirPath $ZipName
    if (Test-Path -LiteralPath $Zip) {
        Remove-Item -LiteralPath $Zip -Force
    }

    Write-Host "==> Упаковка $ZipName"
    Add-Type -AssemblyName System.IO.Compression
    Add-Type -AssemblyName System.IO.Compression.FileSystem
    $Archive = [System.IO.Compression.ZipFile]::Open(
        $Zip,
        [System.IO.Compression.ZipArchiveMode]::Create
    )
    try {
        # Имя записи задаём явно с прямым слешем: так архив одинаково
        # распаковывается в Проводнике Windows и в unzip на других системах.
        $Entry = $Archive.CreateEntry(
            "$StageName/$StageName.exe",
            [System.IO.Compression.CompressionLevel]::Optimal
        )
        $EntryStream = $Entry.Open()
        $FileStream = [System.IO.File]::OpenRead($StageExe)
        try {
            $FileStream.CopyTo($EntryStream)
        } finally {
            $FileStream.Dispose()
            $EntryStream.Dispose()
        }
    } finally {
        $Archive.Dispose()
    }
    Remove-Item -LiteralPath $Stage -Recurse -Force

    $SumsName = "SHA256SUMS-windows-$Arch.txt"
    $Sums = Join-Path $OutDirPath $SumsName
    $Hash = (Get-FileHash -LiteralPath $Zip -Algorithm SHA256).Hash.ToLowerInvariant()
    $SumsText = "$Hash  $ZipName`n"
    [System.IO.File]::WriteAllText($Sums, $SumsText, (New-Object System.Text.UTF8Encoding($false)))

    Write-Host "==> Архив: $Zip"
    Write-Host "==> Контрольные суммы: $Sums"
    Write-Host $SumsText.TrimEnd()
    Write-Host "Готово: $Version, Windows $Arch"
} finally {
    Pop-Location
}
