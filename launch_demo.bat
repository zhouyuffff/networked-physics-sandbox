@echo off
setlocal
cd /d "%~dp0"

if not exist "release\sandbox-server.exe" goto missing
if not exist "release\sandbox-client.exe" goto missing

echo Starting the authoritative server...
start "Physics Sandbox Server" /D "%CD%" "release\sandbox-server.exe" --listen 127.0.0.1:7600
ping 127.0.0.1 -n 3 >nul

echo Starting Alice and Bob...
start "Physics Sandbox Alice" /D "%CD%" "release\sandbox-client.exe" --name Alice --auto-connect
start "Physics Sandbox Bob" /D "%CD%" "release\sandbox-client.exe" --name Bob --auto-connect

echo.
echo Demo launched. Keep the server window open.
echo Both clients connect automatically. Keep all demo windows open.
echo Close this launcher window when finished.
exit /b 0

:missing
echo Release binaries were not found. Run this file from the complete project root.
echo Expected: release\sandbox-server.exe and release\sandbox-client.exe
pause
exit /b 1
