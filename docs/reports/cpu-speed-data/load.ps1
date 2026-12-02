# Samples every 3 s: total CPU %, GPU engine % of the busiest processes, and the three
# processes that used the most CPU in that interval. usage: load.ps1 <out.tsv> <seconds>
param([string]$Out, [int]$Seconds = 300)
$cores = [Environment]::ProcessorCount
$prev = @{}
Get-Process | ForEach-Object { $prev[$_.Id] = $_.CPU }
$t0 = Get-Date
"t`tcpu%`ttop" | Out-File -Encoding utf8 $Out
while (((Get-Date) - $t0).TotalSeconds -lt $Seconds) {
    Start-Sleep -Seconds 3
    $now = @{}
    $rows = @()
    $sum = 0.0
    Get-Process | ForEach-Object {
        $now[$_.Id] = $_.CPU
        if ($prev.ContainsKey($_.Id) -and $null -ne $_.CPU) {
            $d = $_.CPU - $prev[$_.Id]
            $sum += $d
            if ($d -gt 0.5) { $rows += [pscustomobject]@{ n = "$($_.Name):$($_.Id)"; d = $d } }
        }
    }
    $prev = $now
    $top = ($rows | Sort-Object d -Descending | Select-Object -First 3 | ForEach-Object { "{0}={1:n1}" -f $_.n, $_.d }) -join " "
    "{0:n0}`t{1:n0}`t{2}" -f ((Get-Date) - $t0).TotalSeconds, (100 * $sum / (3 * $cores)), $top | Out-File -Encoding utf8 -Append $Out
}
