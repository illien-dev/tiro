# Runs asr_bench pinned to a set of logical processors, as a laptop stand-in.
param(
    [Parameter(Mandatory)] [string] $Name,
    [string] $Aff = "FF0000",
    [string] $Runtime = "target\bench\transcribe-avx2",
    [int] $Threads = 8,
    [string] $Extra = "",
    [string] $Audio = "target\bench\audio",
    [string] $Exe = "target\release\examples\asr_bench.exe"
)
$models = "$env:LOCALAPPDATA\Tiro\models"
cmd /c "start /b /wait /affinity $Aff $Exe $Runtime $models $Audio --threads $Threads --out target\bench\out\asr-$Name.json $Extra"
