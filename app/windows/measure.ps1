# How fast the app is on this computer, and whether it rests: windows/measure.ps1 target/release/denkink.exe
# Writes the times of all frames into target/measured.
param([string]$Exe)
New-Item -ItemType Directory -Force target/measured | Out-Null
$graphics = (Get-CimInstance Win32_VideoController | ForEach-Object Name) -join ", "
Write-Output "$([Environment]::OSVersion.VersionString), $graphics"

function Middle($all, $part) { $s = @($all | Sort-Object); if ($s.Count) { $s[[int][Math]::Floor(($s.Count - 1) * $part)] } }

function Run($name, $arguments, $seconds) {
    $log = "target/measured/$name.csv"
    $out = "target/measured/$name.txt"
    $p = Start-Process $Exe -PassThru -RedirectStandardOutput $out -RedirectStandardError "$out.err" `
        -ArgumentList (@("--try") + $arguments + @("--log", $log, "--check"))
    if (-not $p.WaitForExit($seconds * 1000)) { $p.Kill(); Write-Output "${name}: no end after $seconds s" }
    Get-Content $out, "$out.err" -ErrorAction SilentlyContinue | Select-String "^check|rror|panick" | ForEach-Object Line
    if (-not (Test-Path $log)) { Write-Output "${name}: nothing was measured"; return }
    $rows = @(Import-Csv $log | Select-Object -Skip 60)
    $cpu = @($rows | Where-Object cpu_ms | ForEach-Object { [double]$_.cpu_ms })
    $total = @($rows | Where-Object total_ms | ForEach-Object { [double]$_.total_ms })
    $start = @($rows | Where-Object start_ms | ForEach-Object { [double]$_.start_ms })
    $steps = @(for ($i = 1; $i -lt $start.Count; $i++) { $start[$i] - $start[$i - 1] })
    Write-Output ("{0}: {1} frames, processor {2:n2} ms, slowest of a hundred {3:n2}, next frame after {4:n1}, finished after {5:n1}" -f `
        $name, $rows.Count, (Middle $cpu 0.5), (Middle $cpu 0.99), (Middle $steps 0.5), (Middle $total 0.5))
}

Run "handwriting" @("--replay", "traces/handwriting.csv") 120
foreach ($s in "pan", "zoom", "append") { Run $s @("--strokes", "100000", "--run", $s, "--frames", "200") 240 }

$p = Start-Process $Exe -PassThru -ArgumentList "--try", "--strokes", "20000"
Start-Sleep 40
$p.Refresh(); $before = $p.TotalProcessorTime
Start-Sleep 10
$p.Refresh()
if ($p.HasExited) { Write-Output "resting: it has ended by itself"; exit 1 }
Write-Output ("resting: {0:n0} ms of the processor in 10 s, {1:n0} MB" -f ($p.TotalProcessorTime - $before).TotalMilliseconds, ($p.WorkingSet64 / 1MB))
$p.Kill()
