<#
  Rilascio Linux di Organizer scritto in Rust, tutto in container Docker (niente sull'host):
  1. organizer_rust_linux:alma8 (glibc 2.28): binario unico e AppImage (crea_binario.sh)
  2. debian:12: pacchetto .deb (crea_deb.sh)
  3. archlinux:base-devel: pacchetto .pkg.tar.zst (crea_arch.sh)
  3b. fedora:latest: pacchetto .rpm per Fedora, RHEL/Alma/Rocky, openSUSE (crea_rpm.sh)
  4. prova su sistemi puliti (prova_rust.sh): pacchetti su Ubuntu 22.04, Debian 12, Ubuntu 24.04, Arch;
     AppImage su Debian 10, Ubuntu 20.04, AlmaLinux 8, openSUSE Leap 15.6, Fedora, Ubuntu 24.04, Arch.
     Ogni prova: --version, riga di comando, finestra vera sotto Xvfb.
  Esce in rilascio\. Lo script Python linux\build_linux.ps1 resta per il programma Python.
  Avvio: powershell -NoProfile -File rust\linux\rilascia_linux.ps1   (-SenzaProve per saltare il punto 4)
#>
param([switch]$SenzaProve, [string]$Uscita = '')
$ErrorActionPreference = 'Stop'
$rust = Split-Path -Parent $PSScriptRoot
$radice = Split-Path -Parent $rust
$out = if ($Uscita) { $Uscita } else { Join-Path $radice 'rilascio' }   # -Uscita: cartella di prova, mai quella dei file pubblicati
New-Item -ItemType Directory -Force $out | Out-Null
$v = (Select-String -LiteralPath (Join-Path $rust 'Cargo.toml') -Pattern '^version = "(.+)"').Matches[0].Groups[1].Value
if (-not $v) { throw 'Versione non trovata in rust\Cargo.toml' }
Write-Host "Organizer $v per Linux (Rust)" -ForegroundColor Cyan

function Passo([string]$nome, [scriptblock]$blocco) {
    Write-Host "-- $nome" -ForegroundColor Yellow
    & $blocco
    if ($LASTEXITCODE -ne 0) { throw "$nome fallito (codice $LASTEXITCODE)" }
}
$src = "${radice}:/src:ro"; $dest = "${out}:/out"; $sola = "${out}:/out:ro"
$cache = @('-v', 'organizer_rust_cargo:/home/collaudo/.cargo/registry', '-v', 'organizer_rust_target:/target')

Passo 'immagine di compilazione' { docker build -q -t organizer_rust_linux:alma8 -f (Join-Path $PSScriptRoot 'Dockerfile.rust') $PSScriptRoot }
Passo 'binario e AppImage' { docker run --rm -v $src -v $dest @cache organizer_rust_linux:alma8 sh /src/rust/linux/crea_binario.sh }
Passo 'pacchetto .deb' { docker run --rm -v $src -v $dest debian:12 sh /src/rust/linux/crea_deb.sh $v }
Passo 'pacchetto .rpm' { docker run --rm -v $src -v $dest fedora:latest sh /src/rust/linux/crea_rpm.sh $v }
Passo 'pacchetto Arch' { docker run --rm -v $src -v $dest archlinux:base-devel sh /src/rust/linux/crea_arch.sh $v }
if (-not $SenzaProve) {
    $prove = @(@('ubuntu:22.04', 'deb'), @('debian:12', 'deb'), @('ubuntu:24.04', 'deb'), @('archlinux:latest', 'arch'),
               @('fedora:latest', 'rpm'), @('almalinux:9', 'rpm'),
               @('debian:10', 'apt-vecchio'), @('ubuntu:20.04', 'apt'), @('almalinux:8', 'dnf'), @('opensuse/leap:15.6', 'zypper'),
               @('fedora:latest', 'dnf'), @('ubuntu:24.04', 'apt'), @('archlinux:latest', 'pacman'))
    foreach ($p in $prove) {
        Passo "prova $($p[0]) $($p[1])" { docker run --rm -v $src -v $sola $p[0] sh /src/rust/linux/prova_rust.sh $v $p[1] }
    }
}
Get-ChildItem -LiteralPath $out -Filter "*$v*" | Where-Object { $_.Name -notlike '*.exe*' -and $_.Name -notlike '*.sha256' } |
    ForEach-Object { '{0,-48} {1,8:N1} MB' -f $_.Name, ($_.Length / 1MB) }
