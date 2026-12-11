<#
  Installatore di Organizer per Windows, compilato in un container (Inno Setup sotto Wine):
  niente da installare sul PC.
  1. programma «a cartella» (strumenti\build.py con ORGANIZER_FORME=file,cartella lo lascia in
     rilascio\cartella\Organizer); se manca, questo script lo dice e si ferma
  2. Inno Setup lo chiude in rilascio\Organizer-<versione>-setup.exe, con la sua impronta SHA-256
  Avvio: powershell -File windows\crea_installatore.ps1
#>
$ErrorActionPreference = 'Stop'
$radice = Split-Path -Parent $PSScriptRoot
$out = Join-Path $radice 'rilascio'
$sorgente = Join-Path $out 'cartella\Organizer'
$v = (Select-String -LiteralPath (Join-Path $radice 'strumenti\organizer_file.pyw') -Pattern '^VERSIONE = "(.+)"').Matches[0].Groups[1].Value
if (-not (Test-Path -LiteralPath (Join-Path $sorgente 'Organizer.exe'))) {
    throw "Manca $sorgente\Organizer.exe: prima `$env:ORGANIZER_FORME='file,cartella'; python strumenti\build.py"
}
# immagine fissata all'impronta: lo stesso compilatore a ogni rilascio
$inno = 'amake/innosetup@sha256:26a5d82c288fb243aacb5919e528fe3a35a11ec510cbcd79131b32d2c28a2d19'
$nome = "Organizer-$v-setup.exe"
Write-Host "Installatore di Organizer $v" -ForegroundColor Cyan
# progetto in sola lettura, esce solo l'installatore; Z: e' la radice del container per Wine
docker run --rm -v "${radice}:/work:ro" -v "${out}:/uscita" $inno "/DV=$v" '/DSorgente=Z:\work\rilascio\cartella\Organizer' '/DUscita=Z:\uscita' 'windows/installatore.iss'
if ($LASTEXITCODE -ne 0) { throw "Inno Setup fallito (codice $LASTEXITCODE)" }
$file = Join-Path $out $nome
if (-not (Test-Path -LiteralPath $file)) { throw "Inno Setup non ha scritto $nome" }
$sha = (Get-FileHash -LiteralPath $file -Algorithm SHA256).Hash.ToLower()
[System.IO.File]::WriteAllText("$file.sha256", "$sha  $nome`n", (New-Object System.Text.ASCIIEncoding))
'{0}  {1:N1} MB  {2}' -f $nome, ((Get-Item -LiteralPath $file).Length / 1MB), $sha
