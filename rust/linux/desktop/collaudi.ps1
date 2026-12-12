<#
  Collaudi di Organizer (cargo test --workspace) su una distribuzione vera, in un contenitore:
    debian (Debian 12), ubuntu (Ubuntu 24.04), arch (Arch Linux), fedora (Fedora). Ognuna ha la sua immagine
    (organizer_collaudi:<distro>) e la sua cartella di compilazione (volume organizer_collaudi_target_<distro>).
  Il codice e' montato in sola lettura; niente porte, niente rete per i collaudi (ORGANIZER_SENZA_RETE).
  Uso:  powershell -NoProfile -File rust\linux\desktop\collaudi.ps1 -Distro arch [-Filtro disco]
#>
param([ValidateSet('debian', 'arch', 'ubuntu', 'fedora')][string]$Distro = 'debian', [string]$Filtro = '')
$ErrorActionPreference = 'Stop'
$rust = Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
$radice = Split-Path -Parent $rust
if ($Distro -eq 'arch') {
    docker build -q -t 'organizer_collaudi:arch' -f (Join-Path $PSScriptRoot 'Dockerfile.collaudi.arch') $PSScriptRoot
} elseif ($Distro -eq 'fedora') {
    docker build -q -t 'organizer_collaudi:fedora' -f (Join-Path $PSScriptRoot 'Dockerfile.collaudi.fedora') $PSScriptRoot
} else {
    $base = @{ debian = 'debian:12'; ubuntu = 'ubuntu:24.04' }[$Distro]
    docker build -q -t "organizer_collaudi:$Distro" --build-arg "BASE=$base" -f (Join-Path $PSScriptRoot 'Dockerfile.collaudi') $PSScriptRoot
}
if ($LASTEXITCODE -ne 0) { throw "immagine dei collaudi $Distro fallita" }
$comando = "cargo test -q --locked --workspace $(if ($Filtro) { "-- $Filtro" })"
docker run --rm -v "${radice}:/src:ro" `
    -v organizer_rust_cargo:/home/collaudo/.cargo/registry -v "organizer_collaudi_target_${Distro}:/target" `
    --memory 6g --pids-limit 1024 "organizer_collaudi:$Distro" sh -c $comando
exit $LASTEXITCODE
