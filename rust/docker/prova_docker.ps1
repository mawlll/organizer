<#
  Ambiente di prova del contenitore Organizer: avvia l'immagine su una porta libera (solo 127.0.0.1),
  controlla che si apra da browser e che si comporti come promette, poi la toglie.
  Controlli: pagina di noVNC e indirizzo senza nome (rimando), programma acceso come utente normale,
  porta solo su 127.0.0.1, filesystem in sola lettura con scrittura solo in /config e /dati, riparte
  se lo chiudi, stato «healthy», e con la password le connessioni senza password non entrano.
  Uso: powershell -NoProfile -File rust\docker\prova_docker.ps1 [-Immagine organizer:latest] [-Versione 0.15.0]
  Con -Tieni lascia acceso il contenitore e scrive l'indirizzo, per guardarlo a mano.
#>
param([string]$Immagine = 'organizer:latest', [string]$Versione = '', [switch]$Tieni)
$ErrorActionPreference = 'Continue'   # docker scrive avvisi su stderr: in PowerShell 5.1 fermerebbero tutto
$ko = 0
function Controlla([string]$cosa, [bool]$ok, [string]$dettaglio = '') {
    if ($ok) { Write-Host "OK  $cosa" -ForegroundColor Green } else { Write-Host "KO  $cosa $dettaglio" -ForegroundColor Red; $script:ko++ }
}
function Attendi([scriptblock]$cond, [int]$secondi = 40) {
    for ($i = 0; $i -lt $secondi; $i++) { if (& $cond) { return $true }; Start-Sleep 1 }
    return $false
}
function Pagina([string]$url) {
    try { return Invoke-WebRequest -UseBasicParsing -Uri $url -MaximumRedirection 0 -TimeoutSec 5 -ErrorAction Stop }
    catch { return $_.Exception.Response }
}
$porta = Get-Random -Minimum 16080 -Maximum 16980
$nome = "organizer_prova_$porta"
$cartella = Join-Path ([IO.Path]::GetTempPath()) $nome
New-Item -ItemType Directory $cartella | Out-Null
# uguale al compose del rilascio (sola lettura, niente privilegi) + cartelle montate in scrittura per l'utente 1000
docker run -d --name $nome -p "127.0.0.1:${porta}:6080" --read-only --tmpfs /tmp --tmpfs /home/organizer:uid=1000,gid=1000 `
    --cap-drop ALL --security-opt no-new-privileges:true --pids-limit 512 --memory 3g --shm-size 256m `
    -v "${cartella}:/dati" -v "${nome}_config:/config" $Immagine | Out-Null
if ($LASTEXITCODE -ne 0) { throw 'avvio del contenitore fallito' }
try {
    $vivo = Attendi { (docker inspect -f '{{.State.Health.Status}}' $nome) -eq 'healthy' } 60
    Controlla 'contenitore healthy' $vivo (docker logs $nome 2>&1 | Select-Object -Last 5 | Out-String)
    $p = Pagina "http://127.0.0.1:$porta/vnc.html"
    Controlla 'noVNC risponde 200 su /vnc.html' ($p.StatusCode -eq 200)
    $i = Pagina "http://127.0.0.1:$porta/"
    Controlla 'indirizzo senza nome apre il programma (index con rimando a vnc.html)' ($i.StatusCode -eq 200 -and $i.Content -match 'vnc\.html\?autoconnect=1')
    Controlla 'utente normale (non root)' ((docker exec $nome id -u) -eq '1000')
    Controlla 'organizer acceso' ((docker exec $nome pgrep -x organizer) -match '^\d+')
    if ($Versione) {
        $ver = docker exec $nome /opt/organizer/organizer --version
        Controlla "versione $Versione" ($ver -eq "organizer $Versione") $ver
    }
    $pubblicata = docker port $nome 6080/tcp
    Controlla 'porta solo su 127.0.0.1' (($pubblicata | Where-Object { $_ -notmatch '^127\.0\.0\.1:' }).Count -eq 0) ($pubblicata | Out-String)
    docker exec $nome sh -c 'echo x > /config/p && echo x > /dati/p && ! (echo x > /opt/organizer/p) 2>/dev/null && ! (echo x > /etc/p) 2>/dev/null' | Out-Null
    Controlla 'scrive solo in /config e /dati (resto in sola lettura)' ($LASTEXITCODE -eq 0)
    Controlla 'VNC non esce dal contenitore (solo localhost:5900)' ((docker exec $nome sh -c "grep -q '0100007F:170C' /proc/net/tcp && echo si") -eq 'si')
    # chiuso, riparte
    $prima = docker exec $nome pgrep -x organizer
    docker exec $nome pkill -x organizer | Out-Null
    $riparte = Attendi { $d = docker exec $nome pgrep -x organizer 2>$null; $d -and $d -ne $prima } 15
    Controlla 'chiuso, riparte da solo' $riparte
    # il programma disegna davvero: dopo qualche secondo c'e' ancora, senza errori di grafica
    Start-Sleep 4
    $log = docker logs $nome 2>&1 | Out-String
    Controlla 'nessun errore di grafica o panic' ($log -notmatch 'Organizer: grafica|panicked')
    # senza variabile: password a caso, scritta nel log, mai -nopw
    $r0 = docker exec $nome sh -c "ps -eo args | grep '[x]11vnc'"
    Controlla 'predefinito: password a caso (rfbauth), scritta nel log' (($r0 -match 'rfbauth') -and ($r0 -notmatch 'nopw') -and ($log -match 'password = [a-z0-9]{8}'))
    # con «nessuna»: senza password, per scelta
    $n3 = "${nome}_np"
    docker run -d --name $n3 -e ORGANIZER_VNC_PASSWORD=nessuna --tmpfs /tmp --tmpfs /home/organizer:uid=1000,gid=1000 --read-only $Immagine | Out-Null
    Start-Sleep 6
    Controlla 'con «nessuna»: x11vnc senza password' ((docker exec $n3 sh -c "ps -eo args | grep '[x]11vnc'") -match 'nopw')
    docker rm -f $n3 | Out-Null
    # con la password
    $n2 = "${nome}_pw"
    docker run -d --name $n2 -e ORGANIZER_VNC_PASSWORD=prova-1234 --tmpfs /tmp --tmpfs /home/organizer:uid=1000,gid=1000 --read-only $Immagine | Out-Null
    Start-Sleep 6
    $righe = docker exec $n2 sh -c "ps -eo args | grep '[x]11vnc'"
    Controlla 'con password: x11vnc usa il file della password, non -nopw' (($righe -match 'rfbauth') -and ($righe -notmatch 'nopw'))
    Controlla 'con password: la variabile non resta nell''ambiente del programma' ((docker exec $n2 sh -c 'cat /proc/$(pgrep -x organizer)/environ | tr "\0" "\n" | grep -c VNC_PASSWORD') -eq '0')
    docker rm -f $n2 | Out-Null
    if ($Tieni) { Write-Host "acceso: http://127.0.0.1:$porta/  (docker rm -f $nome per toglierlo)" -ForegroundColor Cyan; $nome = $null }
} finally {
    if ($nome) { docker rm -f $nome 2>$null | Out-Null; docker volume rm "${nome}_config" 2>$null | Out-Null }
    Remove-Item -LiteralPath $cartella -Recurse -Force -ErrorAction SilentlyContinue
}
if ($ko -gt 0) { Write-Host "$ko controlli falliti" -ForegroundColor Red; exit 1 }
Write-Host 'tutto verde' -ForegroundColor Green
