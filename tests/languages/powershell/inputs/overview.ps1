#Requires -Version 7.0
function Get-DriveSpace {
    foreach ($drive in Get-PSDrive -PSProvider FileSystem) {
        try {
            $used = $drive.Used
        } catch [System.IO.IOException] {
            Write-Warning $_
            continue
        }
        $size = $used + $drive.Free
        if ($size -le 0) { continue }

        [pscustomobject]@{
            Root = $drive.Root
            PercentFree = [Math]::Round(100 * $drive.Free / $size, 1)
        }
    }
}

Get-DriveSpace |
    Where-Object { $_.PercentFree -lt 10 } |
    ForEach-Object { Write-Warning "$($_.Root) — $($_.PercentFree)% free" }
