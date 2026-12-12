<#
  Prepara il sito finto per provare l'aggiornamento dentro un desktop di prova (desktop.ps1
  -ProvaAggiornamento): <Cartella>\aggiornamento\ con versione.json (versione 99.0.0 per Linux, file
  unico), download\ e prova.env. Si firma con la chiave DI PROVA (nel codice, nota a tutti): vale solo
  con ORGANIZER_VERSIONE_PROVA su 127.0.0.1, mai col sito vero. Il «programma nuovo» e' lo stesso
  binario Linux gia' compilato in <Cartella>: serve a provare scarico, firma, sostituzione e riavvio.
  Dentro il contenitore: icona «Organizer (prova aggiornamento)» -> compare l'avviso -> «Si'».
#>
param([Parameter(Mandatory)][string]$Cartella, [string]$Versione = '99.0.0')
$ErrorActionPreference = 'Stop'
$rust = Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
$bin = Get-ChildItem -LiteralPath $Cartella -Filter 'Master-Organizer-*-linux-x86_64' | Sort-Object LastWriteTime -Descending | Select-Object -First 1
if (-not $bin) { throw "nessun binario Linux in $Cartella: lancia prima desktop.ps1 senza -ProvaAggiornamento" }
$env:PATH = "$env:USERPROFILE\.cargo\bin;$env:PATH"
$env:CARGO_TARGET_DIR = Join-Path $rust 'target-xtask'
Push-Location $rust
try { cargo run -q -p xtask -- firma prova (Join-Path $Cartella 'aggiornamento') $Versione $bin.FullName; if ($LASTEXITCODE -ne 0) { throw 'xtask firma prova fallito' } }
finally { Pop-Location }
