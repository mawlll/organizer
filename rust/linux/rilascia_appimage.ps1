<#
  Rilascio Linux SOLO con l'AppImage (un file per tutte le distribuzioni), con aggiornamento
  automatico firmato. Tutto in container Docker, niente sull'host.
    1. organizer_rust_linux:alma8 (glibc 2.28, la base piu' vecchia che si supporta: le librerie
       NON si tengono all'ultima versione, cosi' il file gira dalle distribuzioni del 2019 in poi)
       -> AppImage (+ il binario unico, che crea_binario.sh fa insieme)
    2. prova col montaggio vero (FUSE) su sistemi SENZA libfuse2: Ubuntu 24.04, Debian 12, Fedora,
       AlmaLinux 9, Arch. L'AppImage usa il runtime «type2» statico, che porta il suo FUSE.
    3. prova finestra vera (prova_rust.sh, AppImage con estrazione) su Debian 10, Ubuntu 20.04, AlmaLinux 8,
       openSUSE Leap 15.6, Fedora, Ubuntu 24.04, Arch
    4. firma Ed25519 dei due file (firma_rilascio.ps1: il programma installato si aggiorna da solo)
  Esce in rilascio\. Poi: sito (organizer-sito) e GitHub, SOLO su ordine dell'owner.
  Uso: powershell -NoProfile -File rust\linux\rilascia_appimage.ps1   (-SenzaProve  -SenzaFirma)
#>
param([switch]$SenzaProve, [switch]$SenzaFirma, [string]$Uscita = '')
$ErrorActionPreference = 'Stop'
$rust = Split-Path -Parent $PSScriptRoot
$radice = Split-Path -Parent $rust
$out = if ($Uscita) { $Uscita } else { Join-Path $radice 'rilascio' }   # -Uscita: cartella di prova, mai quella dei file pubblicati
New-Item -ItemType Directory -Force $out | Out-Null
$v = (Select-String -LiteralPath (Join-Path $rust 'Cargo.toml') -Pattern '^version = "(.+)"').Matches[0].Groups[1].Value
if (-not $v) { throw 'Versione non trovata in rust\Cargo.toml' }
Write-Host "Organizer ${v} - AppImage" -ForegroundColor Cyan
function Passo([string]$nome, [scriptblock]$blocco) {
    Write-Host "-- $nome" -ForegroundColor Yellow
    & $blocco
    if ($LASTEXITCODE -ne 0) { throw "$nome fallito (codice $LASTEXITCODE)" }
}
$src = "${radice}:/src:ro"; $dest = "${out}:/out"; $sola = "${out}:/out:ro"
$cache = @('-v', 'organizer_rust_cargo:/home/collaudo/.cargo/registry', '-v', 'organizer_rust_target:/target')
Passo 'immagine di compilazione' { docker build -q -t organizer_rust_linux:alma8 -f (Join-Path $PSScriptRoot 'Dockerfile.rust') $PSScriptRoot }
Passo 'AppImage' { docker run --rm -v $src -v $dest @cache organizer_rust_linux:alma8 sh /src/rust/linux/crea_binario.sh }
if (-not $SenzaProve) {
    # montaggio vero: serve /dev/fuse; nessuna libfuse2 nelle immagini (la prova lo controlla)
    foreach ($img in 'ubuntu:24.04', 'debian:12', 'fedora:latest', 'almalinux:9', 'archlinux:latest') {
        Passo "montata su $img" { docker run --rm --device /dev/fuse --cap-add SYS_ADMIN --security-opt apparmor=unconfined -v $src -v $sola $img sh /src/rust/linux/prova_appimage_fuse.sh $v }
    }
    $prove = @(@('debian:10', 'apt-vecchio'), @('ubuntu:20.04', 'apt'), @('almalinux:8', 'dnf'), @('opensuse/leap:15.6', 'zypper'),
               @('fedora:latest', 'dnf'), @('ubuntu:24.04', 'apt'), @('archlinux:latest', 'pacman'))
    foreach ($p in $prove) {
        Passo "finestra su $($p[0])" { docker run --rm -v $src -v $sola $p[0] sh /src/rust/linux/prova_rust.sh $v $p[1] }
    }
}
if (-not $SenzaFirma) {
    $cartella = Join-Path $radice 'rilascio_appimage_firme'
    Write-Host '-- firma' -ForegroundColor Yellow
    # si firma solo cio' che e' di questa versione: copia in una cartella a parte, poi si riporta la .firma
    Remove-Item -LiteralPath $cartella -Recurse -Force -ErrorAction SilentlyContinue
    New-Item -ItemType Directory $cartella | Out-Null
    foreach ($n in "Master-Organizer-$v-x86_64.AppImage", "Master-Organizer-$v-linux-x86_64") { Copy-Item -LiteralPath (Join-Path $out $n) $cartella }
    & (Join-Path $rust 'firma_rilascio.ps1') -Cartella $cartella
    Get-ChildItem -LiteralPath $cartella -Filter '*.firma' | Copy-Item -Destination $out -Force
    Remove-Item -LiteralPath $cartella -Recurse -Force
}
Get-ChildItem -LiteralPath $out -Filter "*$v*x86_64*" | ForEach-Object { '{0,-52} {1,8:N1} MB' -f $_.Name, ($_.Length / 1MB) }
