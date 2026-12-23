@echo off
rem Demo sandi BAASI: seret file .seb ke file ini.
rem Layar "Layar tidak dapat diperiksa (DEMO)" akan muncul walaupun laptop normal.
setlocal
if "%~1"=="" (
  echo Seret file config ujian (.seb) ke file demo-baasi.bat ini.
  pause
  exit /b 1
)
set "APP=%LOCALAPPDATA%\USB Exam\usb-exam.exe"
if not exist "%APP%" set "APP=%~dp0usb-exam.exe"
if not exist "%APP%" (
  echo USB Exam belum terpasang. Jalankan installer USB Exam dulu.
  pause
  exit /b 1
)
start "" "%APP%" --demo-baasi "%~1"
