@echo off
rem Doppio clic: installa i programmi di programmi.json (chiede l'amministratore da solo).
powershell.exe -NoProfile -ExecutionPolicy Bypass -File "%~dp0organizer.ps1" -Pausa %*
