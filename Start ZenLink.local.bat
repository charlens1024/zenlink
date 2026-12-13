@echo off
rem Machine-only build settings for this checkout (not part of the repository).
rem MSVC Build Tools cannot be installed here (UAC blocked), so use the GNU target
rem with MSYS2 MinGW-w64 binutils/linker instead.

set "PATH=C:\msys64\mingw64\bin;%USERPROFILE%\.cargo\bin;%PATH%"
set "RUSTUP_TOOLCHAIN=stable-x86_64-pc-windows-gnu"
set "RUSTC_STAGE=1"
set "RUSTFLAGS=-C linker=C:\msys64\mingw64\bin\gcc.exe -C link-self-contained=no"

if not exist "%~dp0target\tmp" mkdir "%~dp0target\tmp"
set "TMP=%~dp0target\tmp"
set "TEMP=%~dp0target\tmp"
