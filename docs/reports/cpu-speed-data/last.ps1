# The checks left, one after another on a quiet machine.
$sub = (Get-Content target\bench\subset.txt).Trim()
$kv = "$PWD\target\bench\kv-new"
$e4b = "-m {M}\gemma-4-E4B-it-Q4_K_M.gguf -c 8192 -np 1 --device none --spec-type draft-mtp -md {M}\mtp-gemma-4-E4B-it.gguf"
function Line($name) {
    $s = (Get-Content target\bench\out\$name.json -Raw | ConvertFrom-Json).summary
    "{0,-14} wall {1,6} med {2,-16} prompt {3,5:n0} gen {4,5:n1} t/s rss {5} private {6}" -f $name, $s.wall_ms, ($s.median_ms -join '/'), $s.prompt_tok_s, $s.gen_tok_s, $s.rss_mb, $s.private_mb
}
function Polish($name, $aff, $srv) {
    foreach ($i in 1, 2) { .\target\bench\run.ps1 -Name $name -Aff $aff -Llama target\bench\llama-new-avx2 -Only $sub -Keep $kv -Srv $srv 2>&1 | Out-Null }
    Line $name
}
"=== E4B Q4_K_M against Q4_0, four cores"
python -I target\bench\matrix.py cpu gemma4-e4b gemma4-e4b-q4_0
"=== Phi-4-mini"
python -I target\bench\matrix.py gpu phi4-mini
python -I target\bench\matrix.py cpu phi4-mini
"=== Voxtral"
python -I target\bench\matrix_asr.py gpu voxtral-mini-3b voxtral-realtime-4b
python -I target\bench\matrix_asr.py cpu voxtral-mini-3b voxtral-realtime-4b
"=== memory: the cache of idle slots off, and half the context (four cores, -t 8)"
Polish "mem-base" FF0000 "$e4b -t 8"
Polish "mem-cram0" FF0000 "$e4b -t 8 --cache-ram 0"
Polish "mem-c4096" FF0000 "$e4b -t 8 --cache-ram 0 -c 4096"
"=== sixteen cores, 32 threads: 16 against 32"
Polish "c16-t16" FFFFFFFF "$e4b -t 16"
Polish "c16-t32" FFFFFFFF "$e4b -t 32"
foreach ($t in 16, 32) {
    "--- final pass, $t threads"
    .\target\bench\asr.ps1 -Name "c16-t$t" -Aff FFFFFFFF -Threads $t -Runtime target\bench\transcribe-052-avx2 -Extra "--runs 2 --final-only --final target\bench\models\parakeet-ultra-Q5_K_M.gguf" 2>&1 |
        ForEach-Object { "$_" } | Select-String '^e[ns]:' | ForEach-Object { $_.Line.Substring(0, [Math]::Min(110, $_.Line.Length)) }
}
