@echo off
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0sigil-rust.ps1" %*
