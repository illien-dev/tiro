# Which paste chord each terminal takes: a shell is started in the terminal, a command that
# appends a tag to a file is put on the clipboard, the chord and Enter are sent, and the file
# says which chords pasted. Also prints the window's class and program, as Tiro reads them.
param([string]$Only = '')
Add-Type -AssemblyName System.Windows.Forms
Add-Type @'
using System; using System.Text; using System.Runtime.InteropServices;
public static class T {
  [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
  [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
  [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr h, int c);
  [DllImport("user32.dll")] public static extern int GetClassName(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
  [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr h, uint m, IntPtr w, IntPtr l);
  [DllImport("user32.dll")] public static extern void keybd_event(byte vk, byte scan, uint flags, UIntPtr extra);
  public static void Key(byte vk, bool up) { keybd_event(vk, 0, up ? 2u : 0u, UIntPtr.Zero); }
}
'@
$dir = Split-Path $MyInvocation.MyCommand.Path
$out = Join-Path $dir 'terms-out.txt'
function Chord([string]$keys) {
    $vk = @{ ctrl = 0x11; shift = 0x10; v = 0x56; insert = 0x2D; enter = 0x0D }
    $codes = $keys.Split('+') | ForEach-Object { [byte]$vk[$_] }
    foreach ($c in $codes) { [T]::Key($c, $false) }
    [array]::Reverse($codes)
    foreach ($c in $codes) { [T]::Key($c, $true) }
}
function Front($h) {
    for ($i = 0; $i -lt 5; $i++) {
        if ([T]::GetForegroundWindow() -eq $h) { return $true }
        [T]::Key(0x12, $false); [T]::Key(0x12, $true)
        [void][T]::ShowWindow($h, 9); [void][T]::SetForegroundWindow($h)
        Start-Sleep -Milliseconds 150
    }
    [T]::GetForegroundWindow() -eq $h
}
foreach ($pair in $Only.Split(',')) {
    $name, $id = $pair.Split('=')
    Remove-Item $out -ErrorAction SilentlyContinue
    $h = (Get-Process -Id $id).MainWindowHandle
    if (-not (Front $h)) { "$name`: not in front"; continue }
    $sb = New-Object System.Text.StringBuilder 128
    [void][T]::GetClassName($h, $sb, 128)
    $procId = 0; [void][T]::GetWindowThreadProcessId($h, [ref]$procId)
    $exe = (Get-Process -Id $procId).ProcessName
    $took = @()
    foreach ($keys in 'ctrl+v', 'ctrl+shift+v', 'shift+insert') {
        [void](Front $h)
        if ([T]::GetForegroundWindow() -ne $h) { $took += "$keys=?"; continue }
        $tag = $keys.Replace('+', '_')
        [System.Windows.Forms.Clipboard]::SetText("echo $tag>>terms-out.txt")
        Chord $keys
        Start-Sleep -Milliseconds 400
        Chord 'enter'
        Start-Sleep -Milliseconds 600
        # Whatever the chord left on the line when it did not paste.
        Chord 'enter'
        Start-Sleep -Milliseconds 300
    }
    $got = if (Test-Path $out) { (Get-Content $out | ForEach-Object { $_.Trim() }) -join ', ' } else { 'none' }
    "$name`: class=$($sb.ToString()) exe=$exe pasted=[$got]"
    [void][T]::PostMessage($h, 0x10, [IntPtr]::Zero, [IntPtr]::Zero)
    Start-Sleep -Milliseconds 800
}
