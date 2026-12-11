# SPDX-License-Identifier: GPL-3.0-or-later
# Copyright (C) 2026 Organizer contributors - written with Claude (Anthropic)
<#
.SYNOPSIS
  Organizer: installa in un colpo i programmi di programmi.json su un Windows 10/11 appena installato (winget).

.DESCRIPTION
  - Si chiede da solo i permessi di amministratore.
  - Se winget manca (Windows 10 appena installato), lo registra o lo scarica da Microsoft.
  - Per ogni programma: gia' presente = saltato, altrimenti installato in silenzio.
  - Rapporto finale a video e registro in log\organizer_<data>.log accanto allo script.

.PARAMETER Elenco
  File JSON dei programmi. Predefinito: programmi.json accanto allo script.
.PARAMETER Solo
  Installa solo questi id (es. -Solo 7zip.7zip,VideoLAN.VLC).
.PARAMETER Prova
  Mostra cosa farebbe, non installa niente (nemmeno winget). Non chiede l'amministratore.
.PARAMETER Pausa
  Aspetta un tasto alla fine (lo passa Installa.bat, per non chiudere la finestra).
#>
[CmdletBinding()]
param(
    [string]$Elenco = (Join-Path $PSScriptRoot 'programmi.json'),
    [string[]]$Solo,
    [switch]$Prova,
    [switch]$Pausa
)

$ErrorActionPreference = 'Stop'
$versione = '0.10.0'

# Comando esterno (winget) senza che il suo stderr diventi un errore che ferma lo script
# (con 'Stop' + 2>&1 PowerShell 5.1 trasforma ogni riga di stderr in eccezione).
# Ritorna le righe come testo; il codice d'uscita resta in $script:codiceNativo.
function Nativo([string]$exe, [string[]]$argomenti) {
    $vecchia = $ErrorActionPreference
    $ErrorActionPreference = 'Continue'
    try {
        $righe = @(& $exe @argomenti 2>&1 | ForEach-Object { "$_" })
        $script:codiceNativo = $LASTEXITCODE
    } finally { $ErrorActionPreference = $vecchia }
    return $righe
}

function Esci([int]$codice) {
    if ($Pausa) { Write-Host ''; Read-Host 'Premi Invio per chiudere' | Out-Null }
    exit $codice
}

# --- Amministratore (non serve in -Prova) -------------------------------------
$admin = ([Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()
         ).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)
if (-not $Prova -and -not $admin) {
    Write-Host 'Servono i permessi di amministratore: li chiedo...' -ForegroundColor Yellow
    $argomenti = @('-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', "`"$PSCommandPath`"",
                   '-Elenco', "`"$Elenco`"", '-Pausa')
    if ($Solo) { $argomenti += @('-Solo', ($Solo -join ',')) }
    try {
        $figlio = Start-Process -FilePath 'powershell.exe' -ArgumentList $argomenti -Verb RunAs -PassThru -Wait
    } catch {
        Write-Host 'Permessi negati: niente installato.' -ForegroundColor Red
        Esci 1
    }
    exit $figlio.ExitCode                 # il codice vero della copia da amministratore
}

# --- Registro --------------------------------------------------------------------
$cartellaLog = Join-Path $PSScriptRoot 'log'
if (-not $Prova) { New-Item -ItemType Directory -Force -Path $cartellaLog | Out-Null }
$fileLog = Join-Path $cartellaLog ('organizer_{0}.log' -f (Get-Date -Format 'yyyy-MM-dd_HHmmss'))
function Scrivi([string]$testo, [string]$colore = 'Gray') {
    Write-Host $testo -ForegroundColor $colore
    if (-not $Prova) { Add-Content -LiteralPath $fileLog -Value ("{0}  {1}" -f (Get-Date -Format 'HH:mm:ss'), $testo) -Encoding UTF8 }
}

Scrivi "Organizer $versione$(if ($Prova) { '  [PROVA: nessuna installazione]' })" 'Cyan'

# --- Windows supportato ----------------------------------------------------------
$build = [Environment]::OSVersion.Version.Build
if ($build -lt 17763) {
    Scrivi "Windows troppo vecchio (build $build): winget vuole Windows 10 1809 o piu' nuovo." 'Red'
    Esci 1
}
Scrivi ("Windows build {0} ({1})" -f $build, $(if ($build -ge 22000) { 'Windows 11' } else { 'Windows 10' }))

# --- Elenco ----------------------------------------------------------------------
if (-not (Test-Path -LiteralPath $Elenco)) { Scrivi "Elenco non trovato: $Elenco" 'Red'; Esci 1 }
try {
    $dati = Get-Content -LiteralPath $Elenco -Raw -Encoding UTF8 | ConvertFrom-Json
} catch {
    Scrivi "Elenco non leggibile (JSON sbagliato): $($_.Exception.Message)" 'Red'; Esci 1
}
if (-not $dati -or -not ($dati.PSObject.Properties.Name -contains 'programmi')) {
    Scrivi "Elenco senza la voce ""programmi"": $Elenco" 'Red'; Esci 1
}
$programmi = @($dati.programmi | Where-Object { $_ -and $_.id })
$sconosciuti = @()
if ($Solo) {
    $soloId = @($Solo | ForEach-Object { $_ -split ',' } | ForEach-Object { $_.Trim() } | Where-Object { $_ })
    $sconosciuti = @($soloId | Where-Object { $_ -notin @($programmi | ForEach-Object { $_.id }) })
    foreach ($s in $sconosciuti) { Scrivi "Non nell'elenco: $s" 'Red' }
    $programmi = @($programmi | Where-Object { $soloId -contains $_.id })
    if ($programmi.Count -eq 0) { Scrivi 'Nessuno degli id di -Solo e'' nell''elenco.' 'Red'; Esci 2 }
}
if ($programmi.Count -eq 0) { Scrivi 'Nessun programma da installare: elenco vuoto.' 'Yellow'; Esci 0 }
Scrivi "Programmi nell'elenco: $($programmi.Count)"

# --- winget ----------------------------------------------------------------------
function Trova-Winget {
    $c = Get-Command winget.exe -ErrorAction SilentlyContinue
    if ($c) { return $c.Source }
    $p = Join-Path $env:LOCALAPPDATA 'Microsoft\WindowsApps\winget.exe'
    if (Test-Path -LiteralPath $p) { return $p }
    return $null
}

function Prepara-Winget {
    $w = Trova-Winget
    if ($w) { return $w }
    Scrivi 'winget assente: provo a registrare App Installer...' 'Yellow'
    try { Add-AppxPackage -RegisterByFamilyName -MainPackage 'Microsoft.DesktopAppInstaller_8wekyb3d8bbwe' } catch { }
    Start-Sleep -Seconds 3
    $w = Trova-Winget
    if ($w) { return $w }

    Scrivi 'Scarico winget e le sue dipendenze da Microsoft...' 'Yellow'
    $tmp = Join-Path $env:TEMP ('organizer_winget_' + [guid]::NewGuid().ToString('N'))
    New-Item -ItemType Directory -Force -Path $tmp | Out-Null
    [Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12
    $file = [ordered]@{
        'vclibs.appx'    = 'https://aka.ms/Microsoft.VCLibs.x64.14.00.Desktop.appx'
        'uixaml.appx'    = 'https://github.com/microsoft/microsoft-ui-xaml/releases/download/v2.8.6/Microsoft.UI.Xaml.2.8.x64.appx'
        'winget.msixbundle' = 'https://aka.ms/getwinget'
    }
    $vecchioProgresso = $ProgressPreference; $ProgressPreference = 'SilentlyContinue'
    try {
        foreach ($k in $file.Keys) { Invoke-WebRequest -Uri $file[$k] -OutFile (Join-Path $tmp $k) -UseBasicParsing }
        foreach ($k in @('vclibs.appx', 'uixaml.appx')) {
            try { Add-AppxPackage -Path (Join-Path $tmp $k) } catch { }  # gia' presente = errore innocuo
        }
        Add-AppxPackage -Path (Join-Path $tmp 'winget.msixbundle')
    } catch {
        Scrivi "Installazione di winget fallita: $($_.Exception.Message)" 'Red'
        Scrivi 'Rimedio: Microsoft Store, aggiornare "Programma di installazione app", poi rilanciare.' 'Yellow'
        return $null
    } finally {
        $ProgressPreference = $vecchioProgresso
        Remove-Item -LiteralPath $tmp -Recurse -Force -ErrorAction SilentlyContinue
    }
    Start-Sleep -Seconds 3
    return (Trova-Winget)
}

if ($Prova) {
    $winget = Trova-Winget
    if (-not $winget) { Scrivi 'winget assente: in esecuzione vera verrebbe installato.' 'Yellow' }
} else {
    $winget = Prepara-Winget
    if (-not $winget) { Esci 1 }
    Nativo $winget @('source', 'update', '--disable-interactivity') | Out-Null
}
if ($winget) { Scrivi ("winget {0}" -f ((Nativo $winget @('--version')) -join '')) }

# --- Installazione ---------------------------------------------------------------
# Codici di uscita di winget utili (int32)
$GIA_INSTALLATO = -1978335189   # 0x8A15002B nessun aggiornamento applicabile
$NON_TROVATO    = -1978335212   # 0x8A150014 nessun pacchetto con questo id
$RIAVVIO        = @(-1978334967, -1978334966)  # 0x8A150109/10A riavvio richiesto

$esiti = New-Object System.Collections.Generic.List[object]
foreach ($s in $sconosciuti) { $esiti.Add([pscustomobject]@{ Programma = $s; Id = $s; Esito = "ID NON NELL'ELENCO" }) }
$n = 0
foreach ($p in $programmi) {
    $n++
    $nome = if ($p.nome) { $p.nome } else { $p.id }
    $fonte = if ($p.fonte) { $p.fonte } else { 'winget' }
    $testa = "[{0}/{1}] {2} ({3})" -f $n, $programmi.Count, $nome, $p.id

    $comuni = @('--id', $p.id, '--exact', '--source', $fonte, '--accept-source-agreements', '--disable-interactivity')
    $argInstalla = @('install') + $comuni + @('--silent', '--accept-package-agreements')
    if ($p.ambito) { $argInstalla += @('--scope', $p.ambito) }
    if ($p.argomenti) { $argInstalla += @('--override', $p.argomenti) }

    if ($Prova) {
        Scrivi "$testa  -> winget $($argInstalla -join ' ')"
        $esiti.Add([pscustomobject]@{ Programma = $nome; Id = $p.id; Esito = 'prova' })
        continue
    }

    Nativo $winget (@('list') + $comuni) | Out-Null
    if ($script:codiceNativo -eq 0) {
        Scrivi "$testa  gia' installato" 'DarkGray'
        $esiti.Add([pscustomobject]@{ Programma = $nome; Id = $p.id; Esito = "gia' presente" })
        continue
    }

    Scrivi "$testa  installo..." 'White'
    $uscita = Nativo $winget $argInstalla
    $codice = $script:codiceNativo
    $uscita | Where-Object { $_ -match '\S' -and $_ -notmatch '^\s*[-\\|/]\s*$' -and $_ -notmatch '[▀-▟]' } |
        ForEach-Object { if (-not $Prova) { Add-Content -LiteralPath $fileLog -Value "          $_" -Encoding UTF8 } }

    $esito = switch ($codice) {
        0               { 'installato' }
        $GIA_INSTALLATO { "gia' presente" }
        $NON_TROVATO    { 'ID NON TROVATO' }
        { $RIAVVIO -contains $_ } { 'installato (riavvio)' }
        default         { 'ERRORE 0x{0:X8}' -f $codice }
    }
    $colore = if ($esito -like 'installato*' -or $esito -like 'gia*') { 'Green' } else { 'Red' }
    Scrivi "          $esito" $colore
    $esiti.Add([pscustomobject]@{ Programma = $nome; Id = $p.id; Esito = $esito })
}

# --- Rapporto --------------------------------------------------------------------
Write-Host ''
$esiti | Format-Table -AutoSize | Out-String -Width 200 | ForEach-Object { Write-Host $_ }
$falliti = @($esiti | Where-Object { $_.Esito -like 'ERRORE*' -or $_.Esito -like 'ID NON*' })
$riavvio = @($esiti | Where-Object { $_.Esito -like '*riavvio*' })
if (-not $Prova) {
    $esiti | Format-Table -AutoSize | Out-String -Width 200 | Add-Content -LiteralPath $fileLog -Encoding UTF8
    Scrivi "Registro: $fileLog"
}
if ($riavvio.Count) { Scrivi 'Serve un riavvio per completare alcune installazioni.' 'Yellow' }
if ($falliti.Count) {
    Scrivi "Falliti: $($falliti.Count). Rilanciare: gia' installati saltati, si riprova solo il resto." 'Red'
    Esci 2
}
Scrivi 'Finito: tutto a posto.' 'Green'
Esci 0
