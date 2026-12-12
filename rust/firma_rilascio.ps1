<#
  Firma i file di un rilascio per l'aggiornamento dal programma (versione/aggiorna.rs).
  Da lanciare QUANDO TUTTI i file della versione sono in rilascio\ (Windows, Linux, i due dmg che
  vengono dalla CI Mac) e PRIMA di generare il sito: il sito legge i <file>.firma e li mette in
  versione.json. Un file senza firma = quel tipo di installazione non si aggiorna da solo (si apre la pagina).
  Serve la chiave privata: %USERPROFILE%\.organizer-firma\aggiornamenti.pk8 (o ORGANIZER_CHIAVE_FIRMA).
  Uso: powershell -NoProfile -File rust\firma_rilascio.ps1 [-Cartella rilascio]
#>
param([string]$Cartella = '')
$ErrorActionPreference = 'Stop'
$rust = $PSScriptRoot
$radice = Split-Path -Parent $rust
if (-not $Cartella) { $Cartella = Join-Path $radice 'rilascio' }
$v = (Select-String -LiteralPath (Join-Path $rust 'Cargo.toml') -Pattern '^version = "(.+)"').Matches[0].Groups[1].Value
if (-not $v) { throw 'Versione non trovata in rust\Cargo.toml' }
Write-Host "Firmo i file della $v in $Cartella" -ForegroundColor Cyan
$env:PATH = "$env:USERPROFILE\.cargo\bin;$env:PATH"
$env:CARGO_TARGET_DIR = Join-Path $rust 'target-xtask'
Push-Location $rust
try {
    cargo run -q -p xtask -- firma file $Cartella $v
    if ($LASTEXITCODE -ne 0) { throw 'firma fallita' }
} finally { Pop-Location }
# l'elenco atteso: se ne manca uno il rilascio e' incompleto (lo dice, non ferma: un tipo senza file non si aggiorna da solo)
$attesi = @("Master-Organizer-$v-setup.exe", "Master-Organizer-$v-portable.exe", "Master-Organizer-$v-x86_64.AppImage",
    "Master-Organizer-$v-linux-x86_64", "organizer_${v}_amd64.deb", "organizer-$v-1-x86_64.pkg.tar.zst",
    "organizer-$v-1.x86_64.rpm", "Master-Organizer-$v-macos-arm64.dmg", "Master-Organizer-$v-macos-x86_64.dmg")
foreach ($n in $attesi) {
    if (-not (Test-Path -LiteralPath (Join-Path $Cartella "$n.firma"))) { Write-Host "MANCA la firma di $n" -ForegroundColor Yellow }
}
