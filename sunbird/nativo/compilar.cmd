@echo off
rem Compila o modulo nativo e grava o hash dele no plugin. Precisa do Rust (https://rustup.rs) com as ferramentas do Visual Studio.
cd /d "%~dp0"
rustc --edition 2021 --crate-type cdylib -O -C panic=abort -C target-feature=+crt-static -C strip=symbols -C link-arg=/Brepro --remap-path-prefix "%CD%=." vdoshare_nativo.rs -o ..\vdoshare_nativo.dll || exit /b 1
del /q ..\vdoshare_nativo.dll.lib ..\vdoshare_nativo.dll.exp ..\vdoshare_nativo.lib ..\vdoshare_nativo.exp ..\vdoshare_nativo.pdb 2>nul
powershell -NoProfile -ExecutionPolicy Bypass -File gravar-hash.ps1
