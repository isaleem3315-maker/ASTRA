@echo off
where cargo >nul 2>nul || (echo Install Rust first: https://rustup.rs & pause & exit /b 1)
cargo build --release && copy /y target\release\astra.exe Astra.exe && echo DONE: Astra.exe
pause
