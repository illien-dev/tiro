# Brings the window of -ProcId to the front, pastes -File into it with Tiro's own code
# (the example `paste`), and takes its picture. -Only names the program the window must be of.
param([int]$ProcId, [string]$File, [string]$Shot, [string]$Only, [switch]$Enter, [string]$Send = '', [int]$SettleMs = 1500)
$here = Split-Path $MyInvocation.MyCommand.Path
$exe = Join-Path (Split-Path (Split-Path $here)) 'target\debug\examples\paste.exe'
if (-not (Get-Process -Id $ProcId -ErrorAction SilentlyContinue)) { 'window gone'; exit 1 }
if ((& "$here\paste.ps1" -ProcId $ProcId -Send $Send -SettleMs 200) -ne 'OK') { 'not in front'; exit 1 }
if ($Enter) { & $exe $File --only $Only --enter } else { & $exe $File --only $Only }
if (Get-Process -Id $ProcId -ErrorAction SilentlyContinue) { & "$here\paste.ps1" -ProcId $ProcId -SettleMs $SettleMs -Shot $Shot | Out-Null }
