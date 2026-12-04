@echo off
rem Updates the app to the latest version: downloads the changes and the libraries they need.
rem Double-click it. It works from wherever the project folder is.
setlocal
title Actualizare Inspectie Auto
cd /d "%~dp0"

echo ============================================
echo    Actualizare Inspectie Auto
echo ============================================
echo.

where git >nul 2>nul
if errorlevel 1 (
    echo [EROARE] Git nu este instalat pe acest calculator.
    goto fail
)
where bun >nul 2>nul
if errorlevel 1 (
    echo [EROARE] Bun nu este instalat pe acest calculator.
    goto fail
)

echo Se descarca ultimele modificari...
git pull --ff-only
if errorlevel 1 (
    echo.
    echo [EROARE] Modificarile nu au putut fi descarcate.
    echo Verificati conexiunea la internet si incercati din nou.
    echo Daca tot nu merge, contactati dezvoltatorul.
    goto fail
)

echo.
echo Se actualizeaza bibliotecile...
call bun install
if errorlevel 1 (
    echo.
    echo [EROARE] Bibliotecile nu au putut fi actualizate.
    goto fail
)

echo.
echo ============================================
echo  [OK] Aplicatia a fost actualizata.
echo ============================================
echo Daca aplicatia este deschisa, se actualizeaza singura in cateva momente.
echo Daca nu se schimba nimic, inchideti-o si porniti-o din nou.
goto end

:fail
echo.
echo Actualizarea NU s-a terminat. Aplicatia ramane la versiunea de dinainte.

:end
echo.
pause
endlocal
