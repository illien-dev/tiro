# Measures how a terminal and the TUI inside it take a paste, the way Tiro sends one:
# the clipboard is set, the window brought to the front, the paste chord sent.
param(
    [int]$ProcId,                 # the terminal's process
    [int[]]$Sizes = @(),          # one paste per size, in characters
    [int]$PauseMs = 150,          # between pastes
    [string]$Keys = 'ctrl+shift+v',
    [string]$Shot = '',           # a PNG of the window, taken at the end
    [string]$Send = '',           # keys sent first: 'ctrl+c', 'enter', 'esc'
    [int]$Lines = 0,              # line breaks spread in each paste
    [int]$EnterAfterMs = -1,      # Enter this long after the last paste
    [int]$SettleMs = 900,
    [string]$Type = '',           # characters typed before the pastes
    [string[]]$Texts = @()        # literal pastes, in place of -Sizes
)
Add-Type -AssemblyName System.Drawing, System.Windows.Forms
Add-Type @'
using System; using System.Runtime.InteropServices;
public static class W {
  [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
  [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
  [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr h, int c);
  [DllImport("user32.dll")] public static extern void keybd_event(byte vk, byte scan, uint flags, UIntPtr extra);
  [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
  public struct RECT { public int L, T, R, B; }
  [StructLayout(LayoutKind.Sequential)] public struct KI { public ushort vk, scan; public uint flags, time; public IntPtr extra; }
  [StructLayout(LayoutKind.Explicit, Size = 40)] public struct INPUT { [FieldOffset(0)] public uint type; [FieldOffset(8)] public KI ki; }
  [DllImport("user32.dll")] public static extern uint SendInput(uint n, INPUT[] i, int size);
  public static void Char(char c) {
    var i = new INPUT[2];
    i[0].type = 1; i[0].ki.scan = c; i[0].ki.flags = 4;
    i[1].type = 1; i[1].ki.scan = c; i[1].ki.flags = 6;
    SendInput(2, i, 40);
  }
  public static void Key(byte vk, bool up) { keybd_event(vk, 0, up ? 2u : 0u, UIntPtr.Zero); }
}
'@
[void][W]::SetProcessDPIAware()
$h = (Get-Process -Id $ProcId).MainWindowHandle
function Front {
    for ($i = 0; $i -lt 5; $i++) {
        if ([W]::GetForegroundWindow() -eq $h) { return $true }
        # A process in the background may not take the foreground: an Alt press lifts that.
        [W]::Key(0x12, $false); [W]::Key(0x12, $true)
        [void][W]::ShowWindow($h, 9); [void][W]::SetForegroundWindow($h)
        Start-Sleep -Milliseconds 120
    }
    [W]::GetForegroundWindow() -eq $h
}
function Chord([string]$keys) {
    $vk = @{ ctrl = 0x11; shift = 0x10; alt = 0x12; v = 0x56; c = 0x43; insert = 0x2D; enter = 0x0D; esc = 0x1B; u = 0x55 }
    $codes = $keys.Split('+') | ForEach-Object { [byte]$vk[$_] }
    foreach ($c in $codes) { [W]::Key($c, $false) }
    [array]::Reverse($codes)
    foreach ($c in $codes) { [W]::Key($c, $true) }
}
function Text([int]$n, [int]$from, [int]$lines) {
    $sb = New-Object System.Text.StringBuilder
    $i = $from
    while ($sb.Length -lt $n) { [void]$sb.Append(('p{0:d4} ' -f $i)); $i++ }
    $t = $sb.ToString().Substring(0, $n)
    for ($l = 1; $l -le $lines; $l++) {
        $at = [int]($n * $l / ($lines + 1))
        $t = $t.Remove($at, 1).Insert($at, "`n")
    }
    $t
}
if (-not (Front)) { 'NOT FRONT'; exit 1 }
if ($Send) { foreach ($k in $Send.Split(',')) { Chord $k; Start-Sleep -Milliseconds 250 } }
foreach ($c in $Type.ToCharArray()) { [W]::Char($c); Start-Sleep -Milliseconds 40 }
if ($Type) { Start-Sleep -Milliseconds 300 }
$word = 0
for ($s = 0; $s -lt $Texts.Count; $s++) {
    [System.Windows.Forms.Clipboard]::SetText($Texts[$s])
    if ([W]::GetForegroundWindow() -ne $h) { 'LOST FRONT'; exit 1 }
    Chord $Keys
    if ($s -lt $Texts.Count - 1) { Start-Sleep -Milliseconds $PauseMs }
}
for ($s = 0; $s -lt $Sizes.Count; $s++) {
    $t = Text $Sizes[$s] $word $Lines
    $word += [int][math]::Ceiling($Sizes[$s] / 6)
    [System.Windows.Forms.Clipboard]::SetText($t)
    if ([W]::GetForegroundWindow() -ne $h) { 'LOST FRONT'; exit 1 }
    Chord $Keys
    if ($s -lt $Sizes.Count - 1) { Start-Sleep -Milliseconds $PauseMs }
}
if ($EnterAfterMs -ge 0) { Start-Sleep -Milliseconds $EnterAfterMs; Chord 'enter' }
Start-Sleep -Milliseconds $SettleMs
if ($Shot) {
    $r = New-Object W+RECT
    [void][W]::GetWindowRect($h, [ref]$r)
    $bmp = New-Object System.Drawing.Bitmap ($r.R - $r.L), ($r.B - $r.T)
    $g = [System.Drawing.Graphics]::FromImage($bmp)
    $g.CopyFromScreen($r.L, $r.T, 0, 0, $bmp.Size)
    $bmp.Save($Shot); $g.Dispose(); $bmp.Dispose()
}
'OK'
