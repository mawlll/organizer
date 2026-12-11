@echo off
rem Organizer - strumenti file. Al primo avvio prepara .venv con le librerie.
cd /d "%~dp0"
if not exist ".venv\Scripts\pythonw.exe" (
    echo Primo avvio: preparo l'ambiente Python...
    py -3 -m venv .venv 2>nul || python -m venv .venv
    if not exist ".venv\Scripts\python.exe" (
        echo Serve Python 3.11 o piu' nuovo: winget install Python.Python.3.14
        pause
        exit /b 1
    )
    ".venv\Scripts\python.exe" -m pip install -q --disable-pip-version-check -r requirements.txt
)
start "" ".venv\Scripts\pythonw.exe" "%~dp0organizer_file.pyw"
