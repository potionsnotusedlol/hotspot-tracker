@echo off
chcp 65001 >nul
cd /d "%~dp0"

if not exist "target\release\hotspot-tgbot.exe" (
    echo Файл target\release\hotspot-tgbot.exe не найден. Сначала соберите проект ^(см. README.md^).
    pause
    exit /b 1
)

if "%BOT_TOKEN%"=="" (
    set /p BOT_TOKEN=Введите токен бота от @BotFather:
)

"target\release\hotspot-tgbot.exe"
pause
