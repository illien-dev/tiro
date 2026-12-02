# The 186 cases on the CPU (8 cores of the second CCD, the full runtime), scored.
#   -Name  results name;  -Srv  extra server arguments;  -Keep  keep the instructions on disk
param([Parameter(Mandatory)] [string] $Name, [string] $Model = "{M}\gemma-4-E4B-it-Q4_K_M.gguf",
      [string] $Draft = "{M}\mtp-gemma-4-E4B-it.gguf", [string] $Srv = "", [switch] $Keep, [string] $Llama = "runtime\llama")
$kv = if ($Keep) { "$PWD\target\bench\kv-$Name" } else { "" }
if ($kv) { Remove-Item $kv -Recurse -Force -ea 0 }
$draft = if ($Draft) { "--spec-type draft-mtp -md $Draft" } else { "" }
.\target\bench\run.ps1 -Name $Name -Aff FFFF0000 -Llama $Llama -Keep $kv -Srv "-m $Model -c 8192 -np 1 --device none -t 8 $draft $Srv" 2>&1 |
    ForEach-Object { "$_" } | Select-String -Pattern '^load|^\{|rror'
New-Item -ItemType Directory -Force target\bench\results | Out-Null
Copy-Item target\bench\out\$Name.json target\bench\results\$Name.json -Force
python -I target\bench\score.py $Name
