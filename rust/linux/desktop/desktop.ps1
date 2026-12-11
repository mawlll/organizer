<#
  Desktop Linux di prova per Organizer, nel browser: http://127.0.0.1:6080/vnc.html
  - compila il binario Linux del codice attuale (stesso contenitore del rilascio, organizer_rust_linux:alma8)
    in rust\target-desktop\ (solo in locale: niente rilascio, niente sito);
  - avvia Debian 12 o Ubuntu 24.04 con XFCE e Organizer sul desktop; la porta e' solo su 127.0.0.1.
  Avvio:  powershell -NoProfile -File rust\linux\desktop\desktop.ps1 [-Distro debian|ubuntu] [-Ricompila]
  Fermare: powershell -NoProfile -File rust\linux\desktop\desktop.ps1 -Ferma
  Il contenitore e' usa e getta (--rm): ogni avvio riparte pulito.
#>
param([ValidateSet('debian', 'ubuntu')][string]$Distro = 'debian', [switch]$Ricompila, [switch]$Ferma, [int]$Porta = 6080)
$ErrorActionPreference = 'Stop'
$nome = 'organizer_desktop'
if ($Ferma) { docker rm -f $nome 2>$null | Out-Null; Write-Host 'fermato'; return }

$rust = Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
$radice = Split-Path -Parent $rust
$bin = Join-Path $rust 'target-desktop'
New-Item -ItemType Directory -Force $bin | Out-Null
$base = @{ debian = 'debian:12'; ubuntu = 'ubuntu:24.04' }[$Distro]

function Passo([string]$titolo, [scriptblock]$blocco) {
    Write-Host "-- $titolo" -ForegroundColor Yellow
    & $blocco
    if ($LASTEXITCODE -ne 0) { throw "$titolo fallito (codice $LASTEXITCODE)" }
}

if ($Ricompila -or -not (Get-ChildItem -LiteralPath $bin -Filter 'Master-Organizer-*-linux-x86_64' -ErrorAction SilentlyContinue)) {
    Passo 'immagine di compilazione' { docker build -q -t organizer_rust_linux:alma8 -f (Join-Path (Split-Path -Parent $PSScriptRoot) 'Dockerfile.rust') (Split-Path -Parent $PSScriptRoot) }
    Passo 'binario Linux del codice attuale' {
        docker run --rm -v "${radice}:/src:ro" -v "${bin}:/out" `
            -v organizer_rust_cargo:/home/collaudo/.cargo/registry -v organizer_rust_target:/target `
            organizer_rust_linux:alma8 sh /src/rust/linux/crea_binario.sh
    }
}
Passo "immagine $base" { docker build -q -t "organizer_desktop:$Distro" --build-arg "BASE=$base" $PSScriptRoot }
docker rm -f $nome 2>$null | Out-Null
Passo 'avvio' {
    docker run -d --rm --name $nome -p "127.0.0.1:${Porta}:6080" -v "${bin}:/opt/organizer:ro" `
        --shm-size 256m --memory 3g --pids-limit 512 --hostname "prova-$Distro" "organizer_desktop:$Distro" | Out-Null
}
Write-Host "pronto: http://127.0.0.1:$Porta/vnc.html?autoconnect=1&resize=remote" -ForegroundColor Green
Write-Host "Organizer e' sul desktop; terminale con sudo senza password (utente prova)."
