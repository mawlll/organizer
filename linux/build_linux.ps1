<#
  Versione Linux di Organizer, tutto in container Docker (niente sull'host):
  1. compilatore Ubuntu 22.04: collaudi x2, binario unico, pacchetto .deb
  2. archlinux:base-devel: pacchetto .pkg.tar.zst
  3. AlmaLinux 8 (glibc 2.28): AppImage, che parte anche sulle distribuzioni meno recenti
  4. prova su sistemi puliti: pacchetti su Ubuntu 22.04, Debian 12, Ubuntu 24.04, Arch; AppImage su
     Debian 10, Ubuntu 20.04, AlmaLinux 8, openSUSE Leap 15.6, Fedora, Ubuntu 24.04, Arch
  Esce in rilascio\. Avvio: powershell -File linux\build_linux.ps1   (-SenzaProve per saltare il punto 4)
#>
param([switch]$SenzaProve)
$ErrorActionPreference = 'Stop'
$radice = Split-Path -Parent $PSScriptRoot
$out = Join-Path $radice 'rilascio'
New-Item -ItemType Directory -Force $out | Out-Null
$v = (Select-String -LiteralPath (Join-Path $radice 'strumenti\organizer_file.pyw') -Pattern '^VERSIONE = "(.+)"').Matches[0].Groups[1].Value
Write-Host "Organizer $v per Linux" -ForegroundColor Cyan

function Passo([string]$nome, [scriptblock]$blocco) {
    Write-Host "-- $nome" -ForegroundColor Yellow
    & $blocco
    if ($LASTEXITCODE -ne 0) { throw "$nome fallito (codice $LASTEXITCODE)" }
}
$src = "${radice}:/src:ro"; $dest = "${out}:/out"

Passo 'immagine di compilazione' { docker build -q -t organizer_build_linux:22.04 -f (Join-Path $PSScriptRoot 'Dockerfile.build') (Join-Path $radice 'strumenti') }
Passo 'binario e .deb' { docker run --rm -v $src -v $dest organizer_build_linux:22.04 sh /src/linux/crea_pacchetti.sh }
Passo 'pacchetto Arch' { docker run --rm -v $src -v $dest archlinux:base-devel sh /src/linux/crea_arch.sh $v }
Passo 'immagine per AppImage' { docker build -q -t organizer_build_appimage:alma8 -f (Join-Path $PSScriptRoot 'Dockerfile.appimage') (Join-Path $radice 'strumenti') }
Passo 'AppImage' { docker run --rm -v $src -v $dest organizer_build_appimage:alma8 sh /src/linux/crea_appimage.sh }
if (-not $SenzaProve) {
    foreach ($p in @(@('ubuntu:22.04', 'deb'), @('debian:12', 'deb'), @('ubuntu:24.04', 'deb'), @('archlinux:latest', 'arch'))) {
        Passo "prova $($p[0])" { docker run --rm -v $src -v "${out}:/out:ro" $p[0] sh /src/linux/prova_linux.sh $v $p[1] }
    }
    foreach ($p in @(@('debian:10', 'apt-vecchio'), @('ubuntu:20.04', 'apt'), @('almalinux:8', 'dnf'), @('opensuse/leap:15.6', 'zypper'),
                     @('fedora:latest', 'dnf'), @('ubuntu:24.04', 'apt'), @('archlinux:latest', 'pacman'))) {
        Passo "prova AppImage $($p[0])" { docker run --rm -v $src -v "${out}:/out:ro" $p[0] sh /src/linux/prova_appimage.sh $v $p[1] }
    }
}
Get-ChildItem -LiteralPath $out -Filter "*$v*" | Where-Object { $_.Name -notlike '*.exe*' } |
    ForEach-Object { '{0,-48} {1,8:N1} MB' -f $_.Name, ($_.Length / 1MB) }
