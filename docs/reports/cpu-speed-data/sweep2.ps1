# Speculation on llama.cpp b12904, CPU, the laptop stand-in: the MTP head alone, with n-gram
# copies of the prompt ahead of it, and its draft length.
$sub = (Get-Content target\bench\subset.txt).Trim()
$kv = "$PWD\target\bench\kv-new"
$m = "-m {M}\gemma-4-E4B-it-Q4_K_M.gguf -c 8192 -np 1 --device none -t 8 -md {M}\mtp-gemma-4-E4B-it.gguf"
$runs = [ordered]@{
    "s-mtp"        = "$m --spec-type draft-mtp"
    "s-simple"     = "$m --spec-type ngram-simple,draft-mtp"
    "s-simple-4-16" = "$m --spec-type ngram-simple,draft-mtp --spec-ngram-simple-size-n 4 --spec-ngram-simple-size-m 16"
    "s-simple-3-8" = "$m --spec-type ngram-simple,draft-mtp --spec-ngram-simple-size-n 3 --spec-ngram-simple-size-m 8"
    "s-mapk"       = "$m --spec-type ngram-map-k,draft-mtp"
    "s-mod"        = "$m --spec-type ngram-mod,draft-mtp"
    "s-mtp-n2"     = "$m --spec-type draft-mtp --spec-draft-n-max 2"
    "s-mtp-n4"     = "$m --spec-type draft-mtp --spec-draft-n-max 4"
}
foreach ($name in $runs.Keys) {
    "=== $name"
    .\target\bench\run.ps1 -Name $name -Llama target\bench\llama-new-avx2 -Only $sub -Keep $kv -Srv $runs[$name] 2>&1 |
        ForEach-Object { "$_" } | Select-String -Pattern '^\{|rror' | ForEach-Object {
            if ($_.Line.StartsWith('{')) { $s = $_.Line | ConvertFrom-Json; "wall {0} med {1} gen {2} tok {3:n1} t/s prompt {4:n1} t/s" -f $s.wall_ms, ($s.median_ms -join '/'), $s.gen_n, $s.gen_tok_s, $s.prompt_tok_s } else { $_.Line }
        }
    Select-String -Path target\bench\out\$name.log -Pattern 'draft acceptance|#acc|accept' | Select-Object -Last 2 | ForEach-Object { "   " + $_.Line.Substring([Math]::Min(40, $_.Line.Length)) }
}
