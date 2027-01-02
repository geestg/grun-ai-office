# Menjalankan langkah interaktif di Chrome headless lewat Chrome DevTools Protocol, untuk npm run e2e.
# Chrome dan port debug-nya hanya terikat ke 127.0.0.1 di mesin ini; port dipilih acak (--remote-debugging-port=0)
# dan profil sementara dihapus setelah selesai. Logika uji ada di scripts/e2e.mjs; skrip ini hanya mengeksekusi.
#
# Langkah (JSON array):
#   {"nav": url}                    buka halaman
#   {"waitFor": js, "timeout": ms}  tunggu sampai ekspresi bernilai benar
#   {"eval": js}                    nilai ekspresi (returnByValue)
#   {"clickAt": js}                 klik mouse kiri di {x,y} hasil ekspresi
#   {"moveTo": js}                  gerakkan mouse (hover) ke {x,y} hasil ekspresi
#   {"wheel": js}                   roda mouse di {x,y,by} hasil ekspresi (by = px ke bawah)
#   {"key": "Enter"|"Space"|"Escape"|"Tab"|"PageDown"|"ArrowLeft"|"ArrowRight"|"ArrowUp"|"ArrowDown"}
#   {"type": teks}                  sisipkan teks ke elemen yang sedang fokus
#   {"screenshot": path}         simpan PNG viewport (path Windows)
#   {"wait": ms}
#   {"media": "reduce"|"no-preference"}  prefers-reduced-motion
#   {"viewport": {"w": 1366, "h": 768}}  ukuran viewport (CSS px, skala 1)
param(
  [switch]$FailFast,
  [Parameter(Mandatory = $true)][string]$Steps,
  [Parameter(Mandatory = $true)][string]$Out,
  [string]$ProfileName = ("grun-visual-cdp-" + [guid]::NewGuid().ToString('N')),
  [string]$Chrome = "$env:ProgramFiles\Google\Chrome\Application\chrome.exe"
)
$ErrorActionPreference = 'Stop'
$profileDir = Join-Path $env:TEMP $ProfileName
New-Item -ItemType Directory -Path $profileDir | Out-Null
$chromeArgs = @('--headless=new', '--remote-debugging-port=0', "--user-data-dir=$profileDir", '--window-size=1440,900',
  '--use-angle=swiftshader', '--enable-unsafe-swiftshader', '--no-first-run', '--no-default-browser-check', 'about:blank')
$proc = Start-Process -FilePath $Chrome -ArgumentList $chromeArgs -PassThru
$ws = $null
$results = New-Object System.Collections.ArrayList
$script:nextId = 0
$utf8 = New-Object System.Text.UTF8Encoding($false)
$cancel = [Threading.CancellationToken]::None

function Send-Cdp([string]$method, $params) {
  $script:nextId++
  $id = $script:nextId
  $json = (@{ id = $id; method = $method; params = $params } | ConvertTo-Json -Depth 30 -Compress)
  $bytes = $utf8.GetBytes($json)
  $ws.SendAsync((New-Object ArraySegment[byte] -ArgumentList @(, $bytes)), 'Text', $true, $cancel).Wait()
  $buffer = New-Object byte[] 65536
  while ($true) {
    $ms = New-Object IO.MemoryStream
    do {
      $r = $ws.ReceiveAsync((New-Object ArraySegment[byte] -ArgumentList @(, $buffer)), $cancel).Result
      $ms.Write($buffer, 0, $r.Count)
    } while (-not $r.EndOfMessage)
    $msg = $utf8.GetString($ms.ToArray()) | ConvertFrom-Json
    if ($msg.id -eq $id) {
      if ($msg.error) { throw "CDP $method gagal: $($msg.error.message)" }
      return $msg.result
    }
  }
}
# ConvertFrom-Json di PowerShell 5 mengembalikan array JSON sebagai satu objek; buka menjadi elemen-elemennya.
function Expand-Json([string]$text) {
  $parsed = ConvertFrom-Json $text
  foreach ($item in $parsed) { if ($item -is [array]) { foreach ($inner in $item) { $inner } } else { $item } }
}
function Eval-Js([string]$expr) {
  $r = Send-Cdp 'Runtime.evaluate' @{ expression = $expr; returnByValue = $true; awaitPromise = $true }
  if ($r.exceptionDetails) { throw "JS: $($r.exceptionDetails.exception.description)" }
  return $r.result.value
}
$keys = @{
  Enter  = @{ key = 'Enter'; code = 'Enter'; windowsVirtualKeyCode = 13; text = "`r" }
  Space  = @{ key = ' '; code = 'Space'; windowsVirtualKeyCode = 32; text = ' ' }
  Escape = @{ key = 'Escape'; code = 'Escape'; windowsVirtualKeyCode = 27 }
  Tab    = @{ key = 'Tab'; code = 'Tab'; windowsVirtualKeyCode = 9 }
  PageDown = @{ key = 'PageDown'; code = 'PageDown'; windowsVirtualKeyCode = 34 }
  ArrowLeft = @{ key = 'ArrowLeft'; code = 'ArrowLeft'; windowsVirtualKeyCode = 37 }
  ArrowRight = @{ key = 'ArrowRight'; code = 'ArrowRight'; windowsVirtualKeyCode = 39 }
  ArrowUp = @{ key = 'ArrowUp'; code = 'ArrowUp'; windowsVirtualKeyCode = 38 }
  ArrowDown = @{ key = 'ArrowDown'; code = 'ArrowDown'; windowsVirtualKeyCode = 40 }
}

try {
  $portFile = Join-Path $profileDir 'DevToolsActivePort'
  for ($i = 0; $i -lt 100 -and -not (Test-Path $portFile); $i++) { Start-Sleep -Milliseconds 100 }
  $port = (Get-Content $portFile -TotalCount 1).Trim()
  $page = $null
  for ($i = 0; $i -lt 50 -and -not $page; $i++) {
    # PowerShell 5 mengembalikan array JSON sebagai satu objek; iterasi eksplisit.
    foreach ($target in (Expand-Json (Invoke-WebRequest -UseBasicParsing "http://127.0.0.1:$port/json/list").Content)) {
      if ($target.type -eq 'page') { $page = $target; break }
    }
    if (-not $page) { Start-Sleep -Milliseconds 100 }
  }
  $ws = New-Object System.Net.WebSockets.ClientWebSocket
  $ws.ConnectAsync([uri]$page.webSocketDebuggerUrl, $cancel).Wait()
  Send-Cdp 'Page.enable' @{} | Out-Null
  # Jendela headless tidak punya fokus OS; tanpa ini klik mouse tidak memfokuskan input.
  Send-Cdp 'Page.bringToFront' @{} | Out-Null
  Send-Cdp 'Emulation.setFocusEmulationEnabled' @{ enabled = $true } | Out-Null

  $list = Expand-Json (Get-Content -Raw -Encoding UTF8 $Steps)
  $n = 0
  foreach ($s in $list) {
    $n++
    $entry = [ordered]@{ step = $n }
    try {
      if ($s.nav) { Send-Cdp 'Page.navigate' @{ url = $s.nav } | Out-Null; $entry.kind = 'nav' }
      elseif ($s.waitFor) {
        $limit = if ($s.timeout) { [int]$s.timeout } else { 15000 }
        $watch = [Diagnostics.Stopwatch]::StartNew(); $ok = $false
        while ($watch.ElapsedMilliseconds -lt $limit) {
          try { if (Eval-Js $s.waitFor) { $ok = $true; break } } catch { }
          Start-Sleep -Milliseconds 150
        }
        $entry.kind = 'waitFor'; $entry.value = $ok
      }
      elseif ($s.eval) { $entry.kind = 'eval'; $entry.value = Eval-Js $s.eval }
      elseif ($s.clickAt) {
        $p = Eval-Js $s.clickAt
        if ($null -eq $p) { throw 'Titik klik tidak ditemukan' }
        Send-Cdp 'Input.dispatchMouseEvent' @{ type = 'mouseMoved'; x = $p.x; y = $p.y } | Out-Null
        Send-Cdp 'Input.dispatchMouseEvent' @{ type = 'mousePressed'; x = $p.x; y = $p.y; button = 'left'; buttons = 1; clickCount = 1 } | Out-Null
        Send-Cdp 'Input.dispatchMouseEvent' @{ type = 'mouseReleased'; x = $p.x; y = $p.y; button = 'left'; buttons = 0; clickCount = 1 } | Out-Null
        $entry.kind = 'click'; $entry.value = $p
      }
      elseif ($s.moveTo) {
        $p = Eval-Js $s.moveTo
        if ($null -eq $p) { throw 'Titik hover tidak ditemukan' }
        Send-Cdp 'Input.dispatchMouseEvent' @{ type = 'mouseMoved'; x = $p.x; y = $p.y } | Out-Null
        $entry.kind = 'move'; $entry.value = $p
      }
      elseif ($s.wheel) {
        $p = Eval-Js $s.wheel
        if ($null -eq $p) { throw 'Titik roda tidak ditemukan' }
        Send-Cdp 'Input.dispatchMouseEvent' @{ type = 'mouseWheel'; x = $p.x; y = $p.y; deltaX = 0; deltaY = $p.by } | Out-Null
        $entry.kind = 'wheel'; $entry.value = $p
      }
      elseif ($s.key) {
        $k = $keys[$s.key]
        if (-not $k) { throw "Tombol tidak dikenal: $($s.key)" }
        $down = @{ type = 'keyDown' } + $k
        Send-Cdp 'Input.dispatchKeyEvent' $down | Out-Null
        $up = @{ type = 'keyUp' } + $k; $up.Remove('text')
        Send-Cdp 'Input.dispatchKeyEvent' $up | Out-Null
        $entry.kind = 'key'; $entry.value = $s.key
      }
      elseif ($null -ne $s.type) { Send-Cdp 'Input.insertText' @{ text = [string]$s.type } | Out-Null; $entry.kind = 'type' }
      elseif ($s.screenshot) {
        $shot = Send-Cdp 'Page.captureScreenshot' @{ format = 'png' }
        [IO.File]::WriteAllBytes($s.screenshot, [Convert]::FromBase64String($shot.data)); $entry.kind = 'screenshot'
      }
      elseif ($s.viewport) {
        Send-Cdp 'Emulation.setDeviceMetricsOverride' @{ width = [int]$s.viewport.w; height = [int]$s.viewport.h; deviceScaleFactor = 1; mobile = $false } | Out-Null
        $entry.kind = 'viewport'; $entry.value = $s.viewport
      }
      elseif ($s.media) {
        Send-Cdp 'Emulation.setEmulatedMedia' @{ features = @(@{ name = 'prefers-reduced-motion'; value = $s.media }) } | Out-Null; $entry.kind = 'media'
      }
      elseif ($s.wait) { Start-Sleep -Milliseconds ([int]$s.wait); $entry.kind = 'wait' }
      else { throw 'Langkah tidak dikenal' }
    } catch { $entry.error = $_.Exception.Message }
    [void]$results.Add($entry)
    # Langkah sesudah syarat yang tidak terpenuhi tidak berarti lagi dan hanya menunggu batas waktunya.
    if ($FailFast -and ($entry.error -or ($s.waitFor -and -not $entry.value))) { break }
  }
} catch {
  [void]$results.Add([ordered]@{ step = 0; error = "Runner: $($_.Exception.Message)" })
} finally {
  if ($ws) { try { $ws.Dispose() } catch { } }
  if ($proc -and -not $proc.HasExited) { Stop-Process -Id $proc.Id -Force }
  # Proses anak Chrome melepas berkas profil beberapa saat setelah induknya berhenti.
  for ($i = 0; $i -lt 40 -and (Test-Path $profileDir); $i++) {
    Start-Sleep -Milliseconds 250
    Remove-Item -Recurse -Force $profileDir -ErrorAction SilentlyContinue
  }
  [IO.File]::WriteAllText($Out, (ConvertTo-Json -InputObject @($results) -Depth 10), $utf8)
}
