@echo off
setlocal
cargo build --manifest-path "%~dp0tools\pulse-dex\Cargo.toml" --target-dir "%~dp0tools\pulse-dex\target" --locked --release || exit /b 1
set "PULSE_DEX_TOOL=%~dp0tools\pulse-dex\target\release\pulse-dex.exe"
cargo run --manifest-path "%~dp0Cargo.toml" --locked --release -p pulse-desktop -- %*
exit /b %errorlevel%
