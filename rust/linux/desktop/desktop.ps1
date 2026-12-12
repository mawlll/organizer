<#
  Desktop Linux di prova per Organizer, nel browser (noVNC). Un contenitore e una porta per
  distribuzione, cosi' possono stare accesi insieme:
    debian  -> organizer_desktop         http://127.0.0.1:6080/vnc.html
    arch    -> organizer_desktop_arch    http://127.0.0.1:6081/vnc.html
    ubuntu  -> organizer_desktop_ubuntu  http://127.0.0.1:6082/vnc.html
    fedora  -> organizer_desktop_fedora  http://127.0.0.1:6083/vnc.html   (famiglia .rpm)
  - compila il binario Linux del codice attuale (stesso contenitore del rilascio, organizer_rust_linux:alma8)
    in rust\target-desktop\ (solo in locale: niente rilascio, niente sito);
  - avvia la distribuzione con XFCE e Organizer sul desktop; la porta e' solo su 127.0.0.1;
  - con -ProvaAggiornamento prepara anche il sito finto per provare l'aggiornamento dentro il
    contenitore (vedi prova_aggiornamento.ps1): seconda icona «Organizer (prova aggiornamento)».
  Avvio:   powershell -NoProfile -File rust\linux\desktop\desktop.ps1 [-Distro debian|arch|ubuntu|fedora] [-Ricompila] [-ProvaAggiornamento]
  Fermare: powershell -NoProfile -File rust\linux\desktop\desktop.ps1 -Distro arch -Ferma
  Il contenitore e' usa e getta (--rm): ogni avvio riparte pulito.
#>
param([ValidateSet('debian', 'arch', 'ubuntu', 'fedora')][string]$Distro = 'debian', [switch]$Ricompila, [switch]$Ferma,
      [switch]$ProvaAggiornamento, [int]$Porta = 0)
$ErrorActionPreference = 'Stop'
$nome = @{ debian = 'organizer_desktop'; arch = 'organizer_desktop_arch'; ubuntu = 'organizer_desktop_ubuntu'; fedora = 'organizer_desktop_fedora' }[$Distro]
if ($Porta -eq 0) { $Porta = @{ debian = 6080; arch = 6081; ubuntu = 6082; fedora = 6083 }[$Distro] }
if ($Ferma) { docker rm -f $nome 2>$null | Out-Null; Write-Host "fermato $nome"; return }

$rust = Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
$radice = Split-Path -Parent $rust
$bin = Join-Path $rust 'target-desktop'
New-Item -ItemType Directory -Force $bin | Out-Null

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
$sito = Join-Path $bin 'aggiornamento'
if ($ProvaAggiornamento) {
    & (Join-Path $PSScriptRoot 'prova_aggiornamento.ps1') -Cartella $bin
    if ($LASTEXITCODE -ne 0) { throw 'preparazione della prova di aggiornamento fallita' }
} elseif (Test-Path -LiteralPath $sito) {
    Remove-Item -LiteralPath $sito -Recurse -Force   # senza la richiesta, niente sito finto
}
if ($Distro -eq 'arch') {
    Passo 'immagine archlinux' { docker build -q -t 'organizer_desktop:arch' -f (Join-Path $PSScriptRoot 'Dockerfile.arch') $PSScriptRoot }
} elseif ($Distro -eq 'fedora') {
    Passo 'immagine fedora' { docker build -q -t 'organizer_desktop:fedora' -f (Join-Path $PSScriptRoot 'Dockerfile.fedora') $PSScriptRoot }
} else {
    $base = @{ debian = 'debian:12'; ubuntu = 'ubuntu:24.04' }[$Distro]
    Passo "immagine $base" { docker build -q -t "organizer_desktop:$Distro" --build-arg "BASE=$base" $PSScriptRoot }
}
docker rm -f $nome 2>$null | Out-Null
Passo 'avvio' {
    docker run -d --rm --name $nome -p "127.0.0.1:${Porta}:6080" -v "${bin}:/opt/organizer:ro" `
        --shm-size 256m --memory 3g --pids-limit 512 --hostname "prova-$Distro" "organizer_desktop:$Distro" | Out-Null
}
Write-Host "pronto: http://127.0.0.1:$Porta/vnc.html?autoconnect=1&resize=remote" -ForegroundColor Green
Write-Host "Organizer e' sul desktop; terminale con sudo senza password (utente prova)."
