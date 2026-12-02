$sub = (Get-Content target\bench\subset.txt).Trim()
$base = "-m {M}\gemma-4-E4B-it-Q4_K_M.gguf -c 8192 -np 1 --device none --spec-type draft-mtp -md {M}\mtp-gemma-4-E4B-it.gguf"
$runs = [ordered]@{
    "t8"      = "$base -t 8"
    "t4-tb8"  = "$base -t 4 -tb 8"
    "nmax1"   = "$base -t 4 --spec-draft-n-max 1"
    "nmax2"   = "$base -t 4 --spec-draft-n-max 2"
    "nmax4"   = "$base -t 4 --spec-draft-n-max 4"
    "swafull" = "$base -t 4 --swa-full"
}
foreach ($name in $runs.Keys) {
    "=== $name"
    .\target\bench\run.ps1 -Name $name -Only $sub -Srv $runs[$name] | Select-Object -Last 1
}
