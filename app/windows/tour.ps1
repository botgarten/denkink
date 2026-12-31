# Uses the app on a real Windows the way a person does, and looks at the screen whether it has worked. It takes what others get:
# the installer of a release, or the one that is given. With -Exe it is an app that has just been built, without installing.
#
#   powershell -ExecutionPolicy Bypass -File windows\tour.ps1 [-Version 0.2.0] [-Installer setup.exe] [-Exe denkink.exe] [-Out folder] [-Replace] [-Quick]
#
# It moves the pointer and types, so nobody can use the computer in the meantime. Drawings of the person here are not touched:
# the app gets folders of its own. If Denkink is installed here already, it needs -Replace, and is gone at the end.
# -Quick only looks whether a window shows what is drawn in it, where Windows has put it and elsewhere, in about a minute.
# In the folder there are then report.md, a picture of every step and what the app has said. It ends with 1 if something failed.
# For Windows PowerShell 5.1, which is on every Windows.
param(
    [string]$Version = "0.2.0",
    [string]$Installer,
    [string]$Exe,
    [string]$Out = "denkink-tour",
    [switch]$Replace,
    [switch]$Quick
)
$ErrorActionPreference = "Stop"
$ProgressPreference = "SilentlyContinue"
Set-StrictMode -Version 2
[Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12
Add-Type -AssemblyName System.Drawing, System.Windows.Forms, UIAutomationClient, UIAutomationTypes

Add-Type -ReferencedAssemblies System.Drawing -TypeDefinition @'
using System;
using System.Drawing;
using System.Drawing.Imaging;
using System.Runtime.InteropServices;
using System.Text;
using System.Threading;

public static class Hand {
    [StructLayout(LayoutKind.Sequential)] struct MOUSE { public int dx, dy; public uint data, flags, time; public IntPtr extra; }
    [StructLayout(LayoutKind.Sequential)] struct KEY { public ushort vk, scan; public uint flags, time; public IntPtr extra; }
    [StructLayout(LayoutKind.Explicit)] struct EITHER { [FieldOffset(0)] public MOUSE m; [FieldOffset(0)] public KEY k; }
    [StructLayout(LayoutKind.Sequential)] struct INPUT { public uint type; public EITHER e; }
    [StructLayout(LayoutKind.Sequential)] public struct RECT { public int left, top, right, bottom; }
    [StructLayout(LayoutKind.Sequential)] struct POINT { public int x, y; }
    [DllImport("user32.dll", SetLastError = true)] static extern uint SendInput(uint n, INPUT[] all, int size);
    [DllImport("user32.dll")] static extern bool SetCursorPos(int x, int y);
    [DllImport("user32.dll")] static extern bool SetProcessDpiAwarenessContext(IntPtr c);
    [DllImport("user32.dll")] static extern IntPtr SetThreadDpiAwarenessContext(IntPtr c);
    [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr w);
    [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
    [DllImport("user32.dll")] static extern int GetWindowText(IntPtr w, StringBuilder s, int n);
    [DllImport("user32.dll")] static extern bool SetWindowPos(IntPtr w, IntPtr after, int x, int y, int cx, int cy, uint flags);
    [DllImport("user32.dll")] static extern bool GetClientRect(IntPtr w, out RECT r);
    [DllImport("user32.dll")] static extern bool ClientToScreen(IntPtr w, ref POINT p);
    [DllImport("user32.dll")] static extern int GetSystemMetrics(int i);
    delegate bool Each(IntPtr w, IntPtr none);
    [DllImport("user32.dll")] static extern bool EnumWindows(Each f, IntPtr none);
    [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr w, out uint process);
    [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr w);
    [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr w, out RECT r);
    [DllImport("user32.dll")] static extern int GetClassName(IntPtr w, StringBuilder s, int n);
    /// All windows of a program that Windows counts as visible, with their places on the screen.
    public static string Windows(int process) {
        var all = new StringBuilder();
        EnumWindows((w, none) => {
            uint p; GetWindowThreadProcessId(w, out p);
            if (p != process || !IsWindowVisible(w)) return true;
            RECT r; GetWindowRect(w, out r); var name = new StringBuilder(200); GetClassName(w, name, 200);
            all.AppendFormat("[{0} at {1},{2} to {3},{4}] ", name, r.left, r.top, r.right, r.bottom);
            return true;
        }, IntPtr.Zero);
        return all.ToString();
    }
    [DllImport("user32.dll", SetLastError = true)] static extern IntPtr CreateSyntheticPointerDevice(uint type, uint most, uint feedback);
    [DllImport("user32.dll", SetLastError = true)] static extern bool InjectSyntheticPointerInput(IntPtr device, IntPtr all, uint n);
    [DllImport("user32.dll")] static extern void DestroySyntheticPointerDevice(IntPtr device);

    // Coordinates are pixels of the screen everywhere.
    public static void Exact() {
        SetProcessDpiAwarenessContext(new IntPtr(-4));
        SetThreadDpiAwarenessContext(new IntPtr(-4));
    }
    public static string Title(IntPtr w) { var s = new StringBuilder(300); GetWindowText(w, s, 300); return s.ToString(); }
    public static void Place(IntPtr w, int x, int y, int cx, int cy) { SetWindowPos(w, IntPtr.Zero, x, y, cx, cy, 0x0054); }
    /// Where the inside of a window is on the screen: left, top, width, height.
    public static int[] Inside(IntPtr w) {
        RECT r; GetClientRect(w, out r); var p = new POINT(); ClientToScreen(w, ref p);
        return new int[] { p.x, p.y, r.right, r.bottom };
    }
    public static int[] Screen() { return new int[] { GetSystemMetrics(0), GetSystemMetrics(1) }; }

    static void Send(INPUT i) {
        if (SendInput(1, new INPUT[] { i }, Marshal.SizeOf(typeof(INPUT))) != 1)
            throw new Exception("no input is accepted here: " + Marshal.GetLastWin32Error());
    }
    public static void Mouse(uint flags, int data) {
        var i = new INPUT(); i.type = 0; i.e.m.flags = flags; i.e.m.data = unchecked((uint)data); Send(i);
    }
    // A real move, so that the window hears of it.
    public static void At(int x, int y) {
        int w = GetSystemMetrics(78), h = GetSystemMetrics(79), l = GetSystemMetrics(76), t = GetSystemMetrics(77);
        var i = new INPUT(); i.type = 0; i.e.m.flags = 0xC001;
        i.e.m.dx = (int)Math.Round((x - l) * 65535.0 / (w - 1)); i.e.m.dy = (int)Math.Round((y - t) * 65535.0 / (h - 1));
        Send(i);
    }
    public static void Press(ushort vk, bool down) {
        var i = new INPUT(); i.type = 1; i.e.k.vk = vk; i.e.k.flags = down ? 0u : 2u; Send(i);
    }
    public static void Type(string s) {
        foreach (char c in s) {
            var i = new INPUT(); i.type = 1; i.e.k.scan = c; i.e.k.flags = 4; Send(i);
            i.e.k.flags = 6; Send(i); Thread.Sleep(30);
        }
    }
    /// Along a way of x, y, x, y.
    public static void Drag(int[] way, bool right, int rest) {
        At(way[0], way[1]); Thread.Sleep(60); Mouse(right ? 0x8u : 0x2u, 0); Thread.Sleep(30);
        for (int k = 2; k + 1 < way.Length; k += 2)
            for (int s = 1; s <= 12; s++) {
                At(way[k - 2] + (way[k] - way[k - 2]) * s / 12, way[k - 1] + (way[k + 1] - way[k - 1]) * s / 12);
                Thread.Sleep(8);
            }
        Thread.Sleep(rest); Mouse(right ? 0x10u : 0x4u, 0);
    }

    // Pens and fingers that Windows itself makes up. For the app they are like real ones.
    const int EACH = 152, INFO = 8;
    static void Put(IntPtr b, int n, uint type, uint id, uint flags, int x, int y, double pressure, int about) {
        IntPtr p = new IntPtr(b.ToInt64() + n * EACH);
        for (int k = 0; k < EACH; k++) Marshal.WriteByte(p, k, 0);
        Marshal.WriteInt32(p, 0, (int)type);
        Marshal.WriteInt32(p, INFO, (int)type); Marshal.WriteInt32(p, INFO + 4, (int)id); Marshal.WriteInt32(p, INFO + 12, (int)flags);
        Marshal.WriteInt32(p, INFO + 32, x); Marshal.WriteInt32(p, INFO + 36, y);
        if (type == 3) {
            Marshal.WriteInt32(p, INFO + 96, about); Marshal.WriteInt32(p, INFO + 100, 1);
            Marshal.WriteInt32(p, INFO + 104, (int)(pressure * 1024));
        } else {
            Marshal.WriteInt32(p, INFO + 100, 7);
            for (int k = 0; k < 2; k++) {
                int o = INFO + 104 + 16 * k;
                Marshal.WriteInt32(p, o, x - 2); Marshal.WriteInt32(p, o + 4, y - 2);
                Marshal.WriteInt32(p, o + 8, x + 2); Marshal.WriteInt32(p, o + 12, y + 2);
            }
            Marshal.WriteInt32(p, INFO + 136, 90); Marshal.WriteInt32(p, INFO + 140, 512);
        }
    }
    /// Several at once, each along a line x0, y0, x1, y1. type: 2 fingers, 3 a pen. above, down: what the pen says of itself in
    /// the air and on the screen. 2: it is turned around, 4: it erases.
    public static void Touch(uint type, int[][] lines, double from, double to, int above, int down) {
        uint n = (uint)lines.Length;
        IntPtr d = CreateSyntheticPointerDevice(type, n, 3);
        if (d == IntPtr.Zero) throw new Exception("Windows makes up no such device: " + Marshal.GetLastWin32Error());
        IntPtr b = Marshal.AllocHGlobal(EACH * (int)n);
        try {
            const int STEPS = 40;
            for (int s = type == 3 ? -1 : 0; s <= STEPS + 1; s++) {
                double part = Math.Max(0, Math.Min(1, s / (double)STEPS));
                // In reach, in touch, down, on its way, up.
                uint flags = s < 0 ? 0x20002u : s == 0 ? 0x10006u : s <= STEPS ? 0x20006u : 0x40000u;
                for (int k = 0; k < n; k++) {
                    int[] l = lines[k];
                    Put(b, k, type, (uint)k, flags, (int)(l[0] + (l[2] - l[0]) * part), (int)(l[1] + (l[3] - l[1]) * part),
                        s < 0 || s > STEPS ? 0 : from + (to - from) * part, s < 0 || s > STEPS ? above : down);
                }
                if (!InjectSyntheticPointerInput(d, b, n))
                    throw new Exception("step " + s + " is not accepted: " + Marshal.GetLastWin32Error());
                Thread.Sleep(12);
            }
        } finally { Marshal.FreeHGlobal(b); DestroySyntheticPointerDevice(d); }
    }

    public static Bitmap Shot(int x, int y, int w, int h) {
        var b = new Bitmap(w, h, PixelFormat.Format32bppArgb);
        using (var g = Graphics.FromImage(b)) g.CopyFromScreen(x, y, 0, 0, new Size(w, h));
        return b;
    }
    static byte[] Bytes(Bitmap b) {
        var d = b.LockBits(new Rectangle(0, 0, b.Width, b.Height), ImageLockMode.ReadOnly, PixelFormat.Format32bppArgb);
        var a = new byte[d.Stride * b.Height]; Marshal.Copy(d.Scan0, a, 0, a.Length); b.UnlockBits(d); return a;
    }
    /// How many pixels are not like the paper, which is what most of them are.
    public static int Ink(Bitmap b) {
        var a = Bytes(b); int n = 0, most = 0, paper = 0;
        var all = new System.Collections.Generic.Dictionary<int, int>();
        for (int i = 0; i < a.Length; i += 4) {
            int c = a[i] | a[i + 1] << 8 | a[i + 2] << 16, k;
            all.TryGetValue(c, out k); all[c] = ++k;
            if (k > most) { most = k; paper = c; }
        }
        for (int i = 0; i < a.Length; i += 4)
            if (Math.Abs(a[i] - (paper & 255)) + Math.Abs(a[i + 1] - (paper >> 8 & 255)) + Math.Abs(a[i + 2] - (paper >> 16)) > 60) n++;
        return n;
    }
    public static int Apart(Bitmap x, Bitmap y) {
        byte[] a = Bytes(x), b = Bytes(y); int n = 0;
        for (int i = 0; i < Math.Min(a.Length, b.Length); i += 4)
            if (Math.Abs(a[i] - b[i]) + Math.Abs(a[i + 1] - b[i + 1]) + Math.Abs(a[i + 2] - b[i + 2]) > 60) n++;
        return n;
    }
    /// How many are about of this color.
    public static int Like(Bitmap x, int red, int green, int blue) {
        var a = Bytes(x); int n = 0;
        for (int i = 0; i < a.Length; i += 4)
            if (Math.Abs(a[i] - blue) + Math.Abs(a[i + 1] - green) + Math.Abs(a[i + 2] - red) < 60) n++;
        return n;
    }
}
'@
[Hand]::Exact()
# Otherwise what is said to an agent begins with a mark that is no JSON.
[Console]::InputEncoding = New-Object Text.UTF8Encoding $false

$Out = [IO.Path]::GetFullPath((Join-Path (Get-Location) $Out))
New-Item -ItemType Directory -Force $Out | Out-Null
$log = New-Object Collections.ArrayList
$script:number = 0
$program = "$env:LOCALAPPDATA\Programs\Denkink\Denkink.exe"
$gone = "HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\Denkink"
if ($Exe) { $program = (Resolve-Path $Exe).Path }
elseif ((Test-Path $program) -and -not $Replace) {
    Write-Output "Denkink is installed here. With -Replace this takes its place, and removes it at the end. The drawings stay."
    exit 2
}
# Folders of its own for the app, but not for the installer.
$own = Join-Path $Out "own"
New-Item -ItemType Directory -Force "$own\Roaming", "$own\Local" | Out-Null

# ---- What the steps use

function Fail($why) { throw $why }

# One thing after the other. What fails does not keep the rest from being tried.
function Step($name, $what) {
    $script:number++
    $from = Get-Date
    $said = ""; $state = "passed"
    try { $said = (& $what | Out-String).Trim() -replace "\s+", " " }
    catch {
        $said = $_.Exception.Message
        $state = "failed"
        if ($said -like "SKIP*") { $state = "not tested"; $said = $said.Substring(4).Trim() }
    }
    $file = "{0:00}-{1}.png" -f $script:number, ($name -replace "[^A-Za-z0-9]+", "-")
    try {
        $s = [Hand]::Screen()
        $b = [Hand]::Shot(0, 0, $s[0], $s[1]); $b.Save("$Out\$file"); $b.Dispose()
    } catch { $file = "" }
    $row = [pscustomobject]@{ state = $state; name = $name; said = $said; file = $file; seconds = [int]((Get-Date) - $from).TotalSeconds }
    [void]$log.Add($row)
    Write-Output ("{0,-10} {1}: {2}" -f $state, $name, $said)
}

function Start-App([string]$arguments, [string]$to = "") {
    $i = New-Object Diagnostics.ProcessStartInfo $program, $arguments
    $i.UseShellExecute = $false
    # With a terminal it would write there, and not into its file.
    $i.RedirectStandardError = $true
    $i.EnvironmentVariables["APPDATA"] = "$own\Roaming"
    $i.EnvironmentVariables["LOCALAPPDATA"] = "$own\Local"
    if ($to) { $i.RedirectStandardOutput = $true; $i.RedirectStandardInput = ($to -eq "talk") }
    [Diagnostics.Process]::Start($i)
}

function Window-Of($p, $seconds = 60) {
    for ($i = 0; $i -lt $seconds * 4; $i++) {
        $p.Refresh()
        if ($p.HasExited) { Fail "it has ended by itself with $($p.ExitCode)" }
        if ($p.MainWindowHandle -ne [IntPtr]::Zero) { return $p.MainWindowHandle }
        Start-Sleep -Milliseconds 250
    }
    Fail "no window after $seconds s"
}

# Where the window is in which things are done now.
$script:w = [IntPtr]::Zero
$script:in = @(0, 0, 0, 0)
function Use-Window($handle) {
    $script:w = $handle
    [void][Hand]::SetForegroundWindow($handle)
    Start-Sleep -Milliseconds 400
    $script:in = [Hand]::Inside($handle)
}
function X($x) { [int]($script:in[0] + $x) }
function Y($y) { [int]($script:in[1] + $y) }
function Way([int[]]$way) {
    $to = @(); for ($i = 0; $i -lt $way.Count; $i += 2) { $to += (X $way[$i]); $to += (Y $way[$i + 1]) }
    return , [int[]]$to
}
function Line([int[]]$way, $rest = 30) { [Hand]::Drag((Way $way), $false, $rest); Start-Sleep -Milliseconds 350 }
function Click($x, $y) {
    [Hand]::At((X $x), (Y $y)); Start-Sleep -Milliseconds 80
    [Hand]::Mouse(2, 0); Start-Sleep -Milliseconds 40; [Hand]::Mouse(4, 0); Start-Sleep -Milliseconds 350
}
# "ctrl+shift+e", "w", "esc"
function Key([string[]]$keys) {
    $named = @{ ctrl = 0x11; shift = 0x10; esc = 0x1B; enter = 0x0D; back = 0x08; "+" = 0xBB; "-" = 0xBD; "?" = 0xBF; "[" = 0xDB; "]" = 0xDD }
    foreach ($k in $keys) {
        $all = @($k -split "\+" | ForEach-Object { if ($named.ContainsKey($_)) { $named[$_] } else { [int][char]$_.ToUpper() } })
        $all | ForEach-Object { [Hand]::Press($_, $true); Start-Sleep -Milliseconds 15 }
        [array]::Reverse($all)
        $all | ForEach-Object { [Hand]::Press($_, $false) }
        Start-Sleep -Milliseconds 300
    }
}
function Shot([int[]]$r) {
    # Not the pointer, and what moves has come to rest.
    [Hand]::At((X 8), (Y ($script:in[3] - 8))); Start-Sleep -Milliseconds 700
    [Hand]::Shot((X $r[0]), (Y $r[1]), $r[2], $r[3])
}
function Ink([int[]]$r) { [Hand]::Ink((Shot $r)) }
# Does something and says how much ink that has brought to a part of the window.
function Brings([int[]]$r, $what) { $before = Ink $r; & $what; (Ink $r) - $before }
function More($n, $least, $what) { if ($n -lt $least) { Fail "$what`: only $n pixels, expected at least $least" }; "$n pixels" }
# How much looks different afterwards.
function Changes([int[]]$r, $what) { $a = Shot $r; & $what; [Hand]::Apart($a, (Shot $r)) }

# By its name, as a program for blind people finds it.
function Button($name, $seconds = 20) {
    $by = New-Object Windows.Automation.PropertyCondition ([Windows.Automation.AutomationElement]::NameProperty), $name
    for ($i = 0; $i -lt $seconds * 2; $i++) {
        $root = [Windows.Automation.AutomationElement]::FromHandle($script:w)
        $found = $root.FindFirst([Windows.Automation.TreeScope]::Descendants, $by)
        if ($found) { return $found }
        Start-Sleep -Milliseconds 500
    }
    return $null
}
function Press-Button($name, $seconds = 20) {
    $b = Button $name $seconds
    if (-not $b) { Fail "there is no button '$name'" }
    $r = $b.Current.BoundingRectangle
    [Hand]::At([int]($r.X + $r.Width / 2), [int]($r.Y + $r.Height / 2)); Start-Sleep -Milliseconds 150
    [Hand]::Mouse(2, 0); Start-Sleep -Milliseconds 40; [Hand]::Mouse(4, 0); Start-Sleep -Milliseconds 500
}

# A dialog of Windows for a file: the name is what has the keyboard.
function Answer-Dialog($path) {
    $from = $script:w
    for ($i = 0; $i -lt 40; $i++) {
        Start-Sleep -Milliseconds 250
        if ([Hand]::GetForegroundWindow() -ne $from) { break }
    }
    if ([Hand]::GetForegroundWindow() -eq $from) { Fail "no dialog has come" }
    Start-Sleep 1
    Key "ctrl+a"; [Hand]::Type($path); Key "enter"
    for ($i = 0; $i -lt 40; $i++) { if (Test-Path $path) { break }; Start-Sleep -Milliseconds 250 }
    Start-Sleep 1
}

# ---- Installing

$os = Get-CimInstance Win32_OperatingSystem
$cards = @(Get-CimInstance Win32_VideoController | ForEach-Object { "$($_.Name) ($($_.DriverVersion))" }) -join ", "
$screen = [Hand]::Screen()
Write-Output "$($os.Caption) $($os.Version), $cards, $($screen[0]) x $($screen[1])"

if (-not $Installer -and -not $Exe) {
    $at = "https://github.com/botgarten/denkink/releases/download/v$Version"
    $name = "Denkink-$Version-windows-x86_64-setup.exe"
    $Installer = Join-Path $env:TEMP $name
    Invoke-WebRequest -UseBasicParsing "$at/$name" -OutFile $Installer
    $sums = (Invoke-WebRequest -UseBasicParsing "$at/SHA256SUMS").Content
    if ($sums -is [byte[]]) { $sums = [Text.Encoding]::UTF8.GetString($sums) }
    $sum = (Get-FileHash $Installer -Algorithm SHA256).Hash.ToLower()
    if ($sums -notmatch $sum) { throw "what was loaded is not what was released" }
}
if ($Installer) { $Installer = (Resolve-Path $Installer).Path }

Step "Install" {
    if ($Exe) { Fail "SKIP it was built here" }
    $p = Start-Process $Installer "/S" -PassThru -Wait
    if ($p.ExitCode -ne 0) { Fail "the installer ended with $($p.ExitCode)" }
    if (-not (Test-Path $program)) { Fail "there is no $program" }
    if (-not (Test-Path "$env:APPDATA\Microsoft\Windows\Start Menu\Programs\Denkink.lnk")) { Fail "it is not in the start menu" }
    $kind = (Get-Item "HKCU:\Software\Classes\.strokes").GetValue("")
    if ($kind -ne "Denkink.Drawing") { Fail "drawings do not belong to it" }
    "version $((Get-ItemProperty $gone).DisplayVersion)"
}

# ---- What is drawn is seen

$script:app = $null
# A line across the window, and how much of it is there.
function Across($part) {
    $wide = $script:in[2] - 300; $y = [int]($script:in[3] * $part)
    $n = Brings @(140, ($y - 20), ($wide + 20), 40) { Line 150, $y, (150 + $wide), $y }
    "$n of $($wide * 5)"
    if ($n -lt $wide * 3) { $script:lost = $true }
}
# Every start is another try: with what the library does by itself, and without parts of it.
$tries = @(@("", ""), @("RUNE_CPU_FIRST", "off"), @("RUNE_WHOLE_FRAMES", "1"))
if ($Quick) {
    for ($t = 0; $t -lt $tries.Count; $t++) {
        $key, $value = $tries[$t]
        Step "Lines are seen $(if ($key) { "with $key=$value" } else { "as it is" })" {
            if ($key) { [Environment]::SetEnvironmentVariable($key, $value) }
            $script:lost = $false
            try {
                $script:app = Start-App ""
                $h = Window-Of $script:app
                Start-Sleep 6; Use-Window $h
                $said = "opened at $($script:in -join ','): $(Across (0.2 + 0.05 * $t))"
                $s = [Hand]::Screen(); $b = [Hand]::Shot(0, 0, $s[0], $s[1]); $b.Save("$Out\opened-$t.png"); $b.Dispose()
                [Hand]::Place($h, 0, 0, [Math]::Min(1280, $screen[0]), [Math]::Min(800, $screen[1] - 40))
                Start-Sleep 1; Use-Window $h
                $said += "; moved to $($script:in -join ','): $(Across (0.5 + 0.05 * $t)); $([Hand]::Windows($script:app.Id))"
            } finally {
                if ($key) { [Environment]::SetEnvironmentVariable($key, $null) }
            }
            if ($script:lost) { Fail $said }
            $said
        }
        if ($t -lt $tries.Count - 1 -and $script:app -and -not $script:app.HasExited) {
            [void]$script:app.CloseMainWindow()
            if (-not $script:app.WaitForExit(15000)) { $script:app.Kill() }
        }
    }
}
if (-not $Quick) {

# ---- Drawing

$all = @(20, 60, 900, 480)
Step "Start" {
    $script:app = Start-App ""
    $h = Window-Of $script:app
    [Hand]::Place($h, 0, 0, [Math]::Min(1280, $screen[0]), [Math]::Min(800, $screen[1] - 40))
    Start-Sleep 5
    Use-Window $h
    "'$([Hand]::Title($h))', inside $($script:in[2]) x $($script:in[3])"
}
Step "Welcome is seen" {
    # Nothing is touched, so that it is seen whether the window needs that.
    $r = @((X 250), (Y 150), 500, 350)
    for ($i = 0; $i -lt 120; $i++) {
        $n = [Hand]::Ink([Hand]::Shot($r[0], $r[1], $r[2], $r[3]))
        $took = ((Get-Date) - $script:app.StartTime).TotalSeconds
        if ($n -ge 1500 -and [Hand]::Title($script:w) -ne "Denkink") { break }
        Start-Sleep -Milliseconds 250
    }
    if ($n -lt 1500) {
        [Hand]::At((X 300), (Y 300)); [Hand]::At((X 320), (Y 300)); Start-Sleep 3
        $later = [Hand]::Ink([Hand]::Shot($r[0], $r[1], $r[2], $r[3]))
        Fail ("not after {0:n0} s, title '{1}'; after the pointer has moved: {2} pixels" -f $took, [Hand]::Title($script:w), $later)
    }
    "{0:n1} s after the start" -f $took
}
Step "Pen with the mouse" {
    More (Brings @(60, 80, 300, 120) { Line 80, 100, 150, 180, 220, 100, 290, 180, 340, 100 }) 600 "the line"
}
Step "Seen while it is drawn" {
    $r = 60, 230, 300, 60
    $before = Ink $r
    [Hand]::At((X 80), (Y 260)); Start-Sleep -Milliseconds 100; [Hand]::Mouse(2, 0)
    for ($x = 80; $x -le 320; $x += 6) { [Hand]::At((X $x), (Y 260)); Start-Sleep -Milliseconds 10 }
    Start-Sleep -Milliseconds 200
    $during = [Hand]::Ink([Hand]::Shot((X 60), (Y 230), 300, 60))
    [Hand]::Mouse(4, 0)
    More ($during - $before) 300 "before the button is let go"
}
Step "Undo and redo" {
    $r = 60, 230, 300, 60
    $with = Ink $r; Key "u"; $without = Ink $r; Key "shift+u"; $again = Ink $r
    if ($without -gt $with / 4 -or [Math]::Abs($again - $with) -gt $with / 10) { Fail "$with, taken back $without, again $again" }
    "$with, taken back $without, again $again"
}
Step "Marker" { More (Brings @(380, 80, 220, 60) { Key "m"; Line 400, 110, 580, 110 }) 1000 "the marker" }
Step "Glowing pen" { More (Brings @(380, 150, 220, 60) { Key "s"; Line 400, 180, 580, 180 }) 400 "the light" }
Step "Color" {
    Key "b", "2"
    $n = Brings @(380, 220, 220, 60) { Line 400, 250, 580, 250 }
    Key "1"
    More $n 300 "the line"
}
Step "Eraser" {
    $n = -(Brings @(60, 80, 300, 120) { Key "e"; Line 90, 90, 330, 190, 90, 190, 330, 90; Key "b" })
    More $n 300 "what is gone"
}
Step "Neat shape after a rest" {
    More (Brings @(620, 80, 200, 140) { Line 640, 100, 780, 103, 777, 200, 642, 198, 640, 102 1200 }) 500 "the rectangle"
}
Step "Text" { More (Brings @(60, 300, 420, 70) { Key "w"; Click 80 330; [Hand]::Type("Hello, " + [char]0xE4 + [char]0xDF + " 123"); Key "esc", "b" }) 400 "the words" }
Step "Card" { More (Brings @(500, 300, 330, 180) { Key "w", "w"; Click 540 340; [Hand]::Type("A card with words"); Key "esc", "b" }) 500 "the card" }
Step "Arrow" { More (Brings @(60, 400, 400, 80) { Key "a"; Line 80, 440, 250, 470, 420, 430; Key "b" }) 300 "the arrow" }
Step "Wheel" {
    $n = Changes $all { [Hand]::At((X 400), (Y 300)); 1..4 | ForEach-Object { [Hand]::Mouse(0x800, 120); Start-Sleep -Milliseconds 80 } }
    More $n 3000 "the view"
}
Step "Move with the right button" {
    More (Changes $all { [Hand]::Drag((Way 400, 300, 520, 380), $true, 60) }) 3000 "the view"
}
Step "Show everything" { Key "f"; Start-Sleep 1; More (Ink $all) 3000 "the drawing" }
Step "Night and day" {
    $n = Changes $all { Key "n"; Start-Sleep 1 }
    Key "n"; Start-Sleep 1
    More $n 200000 "dark paper"
}
Step "Everything copied and pasted" {
    Key "f"; Start-Sleep 1
    [Windows.Forms.Clipboard]::Clear()
    Key "v", "ctrl+a", "ctrl+c"
    # The picture of it takes a moment.
    $kinds = ""
    for ($i = 0; $i -lt 20 -and -not $kinds; $i++) {
        Start-Sleep -Milliseconds 500
        $there = [Windows.Forms.Clipboard]::GetDataObject()
        if ($there) { $kinds = $there.GetFormats() -join ", " }
    }
    if (-not $kinds) { Fail "nothing is in the clipboard" }
    $n = Changes $all { [Hand]::At((X 500), (Y 420)); Key "ctrl+v" }
    Key "esc", "u", "b"
    "$(More $n 1000 'what was pasted'); $kinds"
}
function Paste-Red {
    [Hand]::At((X 450), (Y 300)); Key "ctrl+v"; Start-Sleep 2
    $n = [Hand]::Like((Shot $all), 220, 30, 40)
    Key "esc", "u", "b"
    More $n 2000 "the red picture"
}
$red = New-Object Drawing.Bitmap 200, 120
$g = [Drawing.Graphics]::FromImage($red); $g.Clear([Drawing.Color]::FromArgb(220, 30, 40)); $g.Dispose()
Step "Picture from the clipboard, as browsers put it there" {
    $m = New-Object IO.MemoryStream; $red.Save($m, [Drawing.Imaging.ImageFormat]::Png)
    $d = New-Object Windows.Forms.DataObject; $d.SetData("PNG", $false, $m)
    [Windows.Forms.Clipboard]::SetDataObject($d, $true)
    Paste-Red
}
Step "Picture from the clipboard, as the key Print Screen puts it there" {
    [Windows.Forms.Clipboard]::SetImage($red)
    Paste-Red
}
foreach ($p in @(@("Hotkeys", "shift+?"), @("Layers", "l"), @("Places", "k"), @("Paper", "p"), @("Search", "ctrl+f"), @("All drawings", "g"))) {
    $key = $p[1]
    Step "Panel $($p[0])" { $n = Changes @(20, 60, 900, ($script:in[3] - 135)) { Key $key; Start-Sleep 1 }; More $n 700 "it" }
    Key "esc"; Start-Sleep -Milliseconds 600
}

# ---- Pens and fingers

Step "New drawing" { Key "ctrl+n"; Start-Sleep 2; Key "b"; "'$([Hand]::Title($script:w))'" }
Step "Pen that says its pressure" {
    # The brush in use opens its settings, and there it is switched on.
    Click ($script:in[2] / 2 - 152) ($script:in[3] - 40); Start-Sleep 1
    Press-Button "Lines get thicker when you press, thinner when you hurry"
    Key "esc", "b"
    $light = Brings @(60, 80, 400, 60) { [Hand]::Touch(3, @(, (Way 80, 110, 440, 110)), 0.1, 0.1, 0, 0) }
    $hard = Brings @(60, 160, 400, 60) { [Hand]::Touch(3, @(, (Way 80, 190, 440, 190)), 0.95, 0.95, 0, 0) }
    if ($light -lt 100) { Fail "the light line is not there: $light pixels" }
    if ($hard -lt $light * 1.4) { Fail "pressed hard it is not thicker: $light and $hard pixels" }
    "light $light, hard $hard pixels"
}
Step "Other end of the pen" {
    # Not every pen says it in the same way, and Windows does not pass on everything that is made up.
    $said = @(); $good = 0
    foreach ($as in @(@(2, 4), @(2, 6), @(6, 6), @(2, 2))) {
        $n = Brings @(60, 160, 400, 60) { [Hand]::Touch(3, @(, (Way 200, 150, 260, 230)), 0.6, 0.6, $as[0], $as[1]) }
        $said += "$($as -join ' then ')`: $n"
        if ($n -lt -60) { $good++ }
        if ($n -ne 0) { Key "u" }
    }
    if (-not $good) { Fail "nothing was erased. $($said -join ', ')" }
    "pixels after each way to say it: $($said -join ', ')"
}
Step "Finger draws" {
    More (Brings @(60, 240, 400, 60) { [Hand]::Touch(2, @(, (Way 80, 270, 440, 270)), 0, 0, 0, 0) }) 300 "the line"
}
Step "Two fingers zoom" {
    More (Changes $all { [Hand]::Touch(2, @((Way 230, 200, 130, 200), (Way 290, 200, 390, 200)), 0, 0, 0, 0) }) 500 "the view"
}
Step "Touchpad" { Fail "SKIP it needs a driver that makes one up" }
Step "Camera" { Fail "SKIP none is here" }
Step "Microphone and loudspeaker" { Fail "SKIP none is here" }

# ---- Files

$picture = Join-Path $Out "export.png"
$drawing = Join-Path $Out "saved.strokes"
Remove-Item $picture, $drawing -ErrorAction SilentlyContinue
Step "Export a picture" {
    Key "f", "ctrl+shift+e"; Answer-Dialog $picture
    if (-not (Test-Path $picture)) { Fail "no file" }
    $b = [Drawing.Bitmap]::FromFile($picture); $s = "$($b.Width) x $($b.Height)"; $n = [Hand]::Ink($b); $b.Dispose()
    "$s, $(More $n 300 'ink in it')"
}
Step "Save as" {
    Use-Window $script:w
    Key "ctrl+shift+s"; Answer-Dialog $drawing
    if (-not (Test-Path $drawing)) { Fail "no file" }
    "$((Get-Item $drawing).Length) bytes"
}
Step "Close and start again" {
    Use-Window $script:w
    Key "f"; Start-Sleep 1
    $before = Ink $all
    [void]$script:app.CloseMainWindow()
    if (-not $script:app.WaitForExit(15000)) { Fail "it does not end" }
    $script:app = Start-App ""
    $h = Window-Of $script:app
    [Hand]::Place($h, 0, 0, [Math]::Min(1280, $screen[0]), [Math]::Min(800, $screen[1] - 40))
    Start-Sleep 5; Use-Window $h; Key "f"; Start-Sleep 1
    $after = Ink $all
    if ($after -lt $before * 0.7 -or $after -lt 300) { Fail "$before pixels before, $after now" }
    "$before pixels before, $after now"
}
Step "A file opens in the window that is there" {
    Key "ctrl+n"; Start-Sleep 2
    $empty = [Hand]::Title($script:w)
    $second = Start-App "`"$drawing`""
    if (-not $second.WaitForExit(15000)) { Fail "there is a second window" }
    Start-Sleep 3; Use-Window $script:w
    if ([Hand]::Title($script:w) -eq $empty) { Fail "still '$empty'" }
    "'$([Hand]::Title($script:w))', $(More (Ink $all) 300 'the drawing')"
}

# ---- Agents

Step "An agent comes to the table" {
    Key "ctrl+n"; Start-Sleep 2; Key "j"; Start-Sleep 2
    $a = Start-App "mcp --agent Scout" "talk"
    $say = { param($t) $a.StandardInput.WriteLine($t); $a.StandardInput.Flush() }
    $hear = {
        param($seconds) $t = $a.StandardOutput.ReadLineAsync()
        if (-not $t.Wait($seconds * 1000)) { Fail "the agent gets no answer" }; $t.Result
    }
    & $say '{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18"}}'
    $hello = & $hear 15
    if ($hello -notmatch '"serverInfo"') { Fail $hello }
    $before = Shot $all
    & $say '{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"card_add","arguments":{"title":"From an agent","text":"It works on Windows"}}}'
    if (Button "Let in" 15) { Press-Button "Let in" }
    $done = & $hear 60
    if ($done -match '"isError":true') { Fail $done }
    Start-Sleep 3
    $n = [Hand]::Apart($before, (Shot $all))
    $a.StandardInput.Close(); [void]$a.WaitForExit(5000)
    Key "j"
    More $n 800 "the card"
}
Step "Claude Code or opencode is found" {
    $found = @("claude", "opencode") | ForEach-Object { Get-Command $_ -ErrorAction SilentlyContinue } | ForEach-Object Source
    if (-not $found) { Fail "SKIP none is installed here" }
    "$found"
}

# ---- Together

Step "Two draw together" {
    $script:host1 = Start-App "--try --share --name Host" "hear"
    $t = $script:host1.StandardOutput.ReadLineAsync()
    $h = Window-Of $script:host1
    if (-not $t.Wait(90000)) { Fail "no invitation after 90 s" }
    $script:guest = Start-App "--try --name Guest --join $($t.Result)"
    $g = Window-Of $script:guest
    [Hand]::Place($h, 0, 0, 900, 640); [Hand]::Place($g, 60, 60, 900, 640); Start-Sleep 3
    Use-Window $h
    if (Button "Let in" 40) { Press-Button "Let in" }
    Start-Sleep 6
    $r = 60, 80, 400, 150
    Use-Window $g; $before = Ink $r
    Use-Window $h; Line 100, 110, 420, 200
    Start-Sleep 4
    Use-Window $g; $n = (Ink $r) - $before
    More $n 300 "what the other one has drawn"
}
foreach ($p in @("guest", "host1")) {
    $v = Get-Variable -Scope Script $p -ErrorAction SilentlyContinue
    if ($v -and $v.Value -and -not $v.Value.HasExited) { $v.Value.Kill() }
}

# ---- How fast, and what it has said

foreach ($run in "pan", "zoom", "append") {
    Step "A hundred thousand strokes, $run" {
        $csv = Join-Path $Out "$run.csv"; $txt = Join-Path $Out "$run.txt"
        $p = Start-Process $program "--try --strokes 100000 --run $run --frames 200 --log `"$csv`" --check" -PassThru `
            -RedirectStandardOutput $txt -RedirectStandardError "$txt.err"
        if (-not $p.WaitForExit(240000)) { $p.Kill(); Fail "no end after 240 s" }
        $said = "$(Get-Content $txt, "$txt.err" -ErrorAction SilentlyContinue | Select-String '^check|rror|panick')"
        if ($said -notmatch "(\d+) pixels drawn" -or [int]$Matches[1] -lt 1000) { Fail "nothing was drawn: $said" }
        $start = @(Import-Csv $csv | Select-Object -Skip 60 | Where-Object start_ms | ForEach-Object { [double]$_.start_ms })
        $steps = @(for ($i = 1; $i -lt $start.Count; $i++) { $start[$i] - $start[$i - 1] }) | Sort-Object
        "{0:n0} frames in a second; {1}" -f (1000 / $steps[[int]($steps.Count / 2)]), $said
    }
}
}
Step "Nothing went wrong in its messages" {
    if ($script:app -and -not $script:app.HasExited) {
        [void]$script:app.CloseMainWindow()
        if (-not $script:app.WaitForExit(15000)) { $script:app.Kill(); Fail "it does not end" }
    }
    $file = "$own\Local\Denkink\Denkink.log"
    if (-not (Test-Path $file)) { Fail "there is no $file" }
    Copy-Item $file "$Out\Denkink.log"
    $bad = @(Get-Content $file | Select-String "uncaptured|panick|rror|could not|failed")
    if ($bad.Count) { Fail "$($bad.Count) lines, such as: $($bad[0])" }
    "$(@(Get-Content $file).Count) lines"
}
Step "Remove" {
    if ($Exe) { Fail "SKIP it was built here" }
    Start-Process "$env:LOCALAPPDATA\Programs\Denkink\Uninstall.exe" "/S" -Wait
    for ($i = 0; $i -lt 40 -and (Test-Path $program); $i++) { Start-Sleep -Milliseconds 500 }
    if (Test-Path $program) { Fail "it is still there" }
    if (Test-Path $gone) { Fail "Windows still lists it" }
    if (-not (Get-ChildItem "$own\Roaming" -Recurse -Filter *.strokes)) { Fail "the drawings are gone, too" }
    "and the drawings are still there"
}

# ---- What came out

$passed = @($log | Where-Object state -eq "passed").Count
$failed = @($log | Where-Object state -eq "failed").Count
$left = @($log | Where-Object state -eq "not tested").Count
$text = @("# Denkink on Windows", "", "$($os.Caption) $($os.Version), $cards, $($screen[0]) x $($screen[1])", "",
    "**$passed passed, $failed failed, $left not tested**", "", "| | Step | What was seen | Picture |", "|---|---|---|---|")
$text += $log | ForEach-Object { "| $($_.state) | $($_.name) | $($_.said -replace '\|', '/') | $($_.file) |" }
[IO.File]::WriteAllLines("$Out\report.md", $text)
Write-Output "$passed passed, $failed failed, $left not tested. See $Out\report.md"
exit [int]($failed -gt 0)
