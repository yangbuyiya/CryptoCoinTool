@echo off
setlocal EnableExtensions DisableDelayedExpansion
pushd "%~dp0" || exit /b 1

rem Install the locked build tools, including Tauri and the trend bundler.
call npm.cmd ci --include=dev --prefer-offline --no-audit --no-fund
if errorlevel 1 goto :done

rem Tauri prints the full paths of the application EXE and the NSIS installer.
call npm.cmd run build -- --ci --target x86_64-pc-windows-msvc --bundles nsis -- --locked

:done
set "build_status=%errorlevel%"
popd
exit /b %build_status%
