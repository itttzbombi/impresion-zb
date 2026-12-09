@echo off
setlocal
rem Primero, la pagina de codigos UTF-8 (65001), para que se lean bien las tildes de las lineas de abajo: este fichero
rem va en UTF-8 y con finales de linea CRLF. Al acabar se deja la que hubiera.
for /f "tokens=2 delims=:." %%a in ('chcp') do set "PAGINA=%%a"
chcp 65001 >nul

rem Construye «Instalar Impresión Z-B.exe»: compila Impresión Z-B con su instalador estándar, lo mete dentro del
rem instalador propio (carpeta instalador) y deja el resultado en la carpeta salida. Si falla un paso, para y dice cuál.
rem Ej.: doble clic en construir.bat → unos minutos después, salida\Instalar Impresión Z-B.exe, listo para repartir.

set "RAIZ=%~dp0"
set "PROGRAMA=%RAIZ%src-tauri"
set "NSIS=%RAIZ%src-tauri\target\release\bundle\nsis"
set "INSTALADOR=%RAIZ%instalador\src-tauri"
set "SALIDA=%RAIZ%salida"

rem La firma de las actualizaciones: el programa se actualiza solo y «cargo tauri build» firma cada versión con esta
rem clave, que no tiene contraseña. Ej.: junto a «Impresión Z-B_1.0.0_x64-setup.exe» deja su «.sig» para la versión de GitHub.
rem En cmd, «set "X="» borra la variable, y sin ella Tauri pediría la contraseña en pantalla y se quedaría esperando:
rem por eso cargo va con «< nul». Sin teclado, Tauri da la contraseña por vacía y sigue.
set "TAURI_SIGNING_PRIVATE_KEY=%USERPROFILE%\.tauri\impresion-zb.key"
set "TAURI_SIGNING_PRIVATE_KEY_PASSWORD="
set "PASO=0: no encuentro la clave para firmar las actualizaciones (%TAURI_SIGNING_PRIVATE_KEY%)"
if not exist "%TAURI_SIGNING_PRIVATE_KEY%" goto :fallo

echo.
echo [1/4] Compilando Impresión Z-B con su instalador estándar (cargo tauri build)...
set "PASO=1: compilar Impresión Z-B"
cd /d "%PROGRAMA%" || goto :fallo
cargo tauri build < nul || goto :fallo

echo.
echo [2/4] Metiendo el instalador estándar dentro del instalador propio...
set "PASO=2: no encuentro el instalador estándar en %NSIS%"
set "SETUP="
rem El más nuevo, por si quedan los de otras versiones. Su «.sig» se queda donde está: aquí no hace falta
for /f "delims=" %%f in ('dir /b /o-d "%NSIS%\*-setup.exe" 2^>nul') do if not defined SETUP set "SETUP=%%f"
if not defined SETUP goto :fallo
echo       %SETUP%
set "PASO=2: copiar %SETUP% en %INSTALADOR%\incrustado"
if not exist "%INSTALADOR%\incrustado" mkdir "%INSTALADOR%\incrustado" || goto :fallo
copy /y "%NSIS%\%SETUP%" "%INSTALADOR%\incrustado\impresion-zb-setup.exe" >nul || goto :fallo

echo.
echo [3/4] Compilando el instalador propio, solo el exe (cargo tauri build --no-bundle)...
set "PASO=3: compilar el instalador propio"
cd /d "%INSTALADOR%" || goto :fallo
cargo tauri build --no-bundle < nul || goto :fallo

echo.
echo [4/4] Dejando el resultado en la carpeta salida...
set "PASO=4: copiar el instalador en %SALIDA%"
if not exist "%SALIDA%" mkdir "%SALIDA%" || goto :fallo
copy /y "%INSTALADOR%\target\release\instalar-impresion-zb.exe" "%SALIDA%\Instalar Impresión Z-B.exe" >nul || goto :fallo

echo.
echo Listo: %SALIDA%\Instalar Impresión Z-B.exe
chcp %PAGINA% >nul
pause
exit /b 0

:fallo
echo.
echo ERROR en el paso %PASO%.
echo No se ha terminado de construir: mira los mensajes de arriba.
chcp %PAGINA% >nul
pause
exit /b 1
