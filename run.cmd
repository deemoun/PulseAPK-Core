@echo off
setlocal
cargo run --manifest-path "%~dp0Cargo.toml" --locked --release -p pulse-desktop -- %*
exit /b %errorlevel%
