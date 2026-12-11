@echo off
setlocal
cd /d "%~dp0"
where node >nul 2>&1
if errorlevel 1 (
  echo Node.js belum tersedia. Pasang Node.js 22.12 atau lebih baru.
  pause
  exit /b 1
)
where cargo >nul 2>&1
if errorlevel 1 (
  echo Cargo belum tersedia. Pasang Rust dan buka ulang terminal.
  pause
  exit /b 1
)
if not exist .env copy .env.example .env >nul
if not exist node_modules (
  call npm ci
  if errorlevel 1 goto gagal
)
call npm run build
if errorlevel 1 goto gagal
echo Buka http://127.0.0.1:3001 atau port yang diatur di .env.
echo Untuk inferensi Rust, atur GRUN_RUST_OPENAI_API_KEY di luar Git. Tutup dengan Ctrl+C.
call npm start
if errorlevel 1 goto gagal
exit /b 0
:gagal
echo Proses gagal. Periksa pesan di atas dan README.md.
pause
exit /b 1
