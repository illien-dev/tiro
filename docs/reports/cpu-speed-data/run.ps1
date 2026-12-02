# Runs improve_bench pinned to a set of logical processors, as a laptop stand-in.
#   -Name   results file under target\bench\out
#   -Aff    affinity mask in hex (FF0000 = 4 cores / 8 threads of the second CCD)
#   -Llama  the llama.cpp folder (llama-avx2 = no AVX-512 backends, no Vulkan)
#   -Only   case ids, in the order they run; empty = all
#   -Srv    llama-server arguments
param(
    [Parameter(Mandatory)] [string] $Name,
    [string] $Aff = "FF0000",
    [string] $Llama = "target\bench\llama-avx2",
    [string] $Only = "",
    [string] $Keep = "",
    [Parameter(Mandatory)] [string] $Srv
)
$models = "$env:LOCALAPPDATA\Tiro\models"
$Srv = $Srv.Replace('{M}', $models)
$filter = if ($Only) { "--only $Only" } else { "" }
if ($Keep) { New-Item -ItemType Directory -Force $Keep | Out-Null; $filter += " --keep $Keep"; $Srv += " --slot-save-path $Keep/" }
$line = "start /b /wait /affinity $Aff target\release\examples\improve_bench.exe $Llama\llama-server.exe target\bench\cases.json target\bench\out\$Name.json $filter -- $Srv"
cmd /c $line
