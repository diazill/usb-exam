<#
.SYNOPSIS
  Mencatat pemakaian RAM dan CPU SEB dan USB Exam setiap beberapa detik ke file CSV.

.DESCRIPTION
  SEB membuat desktop terpisah dan mematikan Task Manager, jadi RAM-nya tidak
  bisa dilihat langsung saat ujian. Skrip ini berjalan di desktop biasa dan
  terus mencatat ke file, walaupun SEB sedang menutupi layar.

  Yang dihitung untuk tiap aplikasi: proses utamanya + SEMUA proses turunannya
  (CEF untuk SEB, msedgewebview2 untuk USB Exam). Angka "ram_mb" memakai
  "Working Set - Private", sama dengan kolom "Memory" di Task Manager.
  "cpu_persen" adalah rata-rata sejak catatan sebelumnya, 100 = semua inti CPU
  terpakai penuh. Kosong pada catatan pertama tiap aplikasi.

.EXAMPLE
  powershell -ExecutionPolicy Bypass -File ukur-ram.ps1
  powershell -ExecutionPolicy Bypass -File ukur-ram.ps1 -Detik 2
#>
param(
    [int]$Detik = 5,
    [string]$File = (Join-Path ([Environment]::GetFolderPath("Desktop")) ("ukur-ram-" + (Get-Date -Format "yyyyMMdd-HHmmss") + ".csv"))
)

$ErrorActionPreference = "SilentlyContinue"

# Proses akar untuk tiap aplikasi (nama file tanpa .exe, huruf kecil).
$Akar = @{
    "SEB"      = { param($n) $n -like "safeexambrowser*" }
    "USB Exam" = { param($n) $n -eq "usb-exam" }
}

function Get-Pohon {
    param($Semua, [int[]]$PidAkar)
    $hasil = New-Object System.Collections.Generic.HashSet[int]
    $antrian = New-Object System.Collections.Generic.Queue[int]
    foreach ($p in $PidAkar) { [void]$hasil.Add($p); $antrian.Enqueue($p) }
    while ($antrian.Count -gt 0) {
        $induk = $antrian.Dequeue()
        foreach ($anak in $Semua | Where-Object { $_.ParentProcessId -eq $induk }) {
            if ($hasil.Add([int]$anak.ProcessId)) { $antrian.Enqueue([int]$anak.ProcessId) }
        }
    }
    return $hasil
}

$Inti = [Environment]::ProcessorCount
$CpuLalu = @{}       # waktu CPU tiap proses pada catatan sebelumnya
$JamLalu = $null
$AplikasiLalu = @()
$Jam = [Diagnostics.Stopwatch]::StartNew()

"waktu,aplikasi,jumlah_proses,ram_mb,ram_bebas_sistem_mb,cpu_persen" | Out-File -FilePath $File -Encoding utf8
Write-Host "Mencatat ke: $File"
Write-Host "Tekan Ctrl+C untuk berhenti."
Write-Host ""

while ($true) {
    $waktu = Get-Date -Format "HH:mm:ss"
    $proses = Get-CimInstance Win32_Process | Select-Object ProcessId, ParentProcessId, Name, CreationDate, KernelModeTime, UserModeTime
    $jamIni = $Jam.Elapsed.TotalSeconds
    # Kunci memuat waktu mulai, karena nomor proses bisa dipakai ulang Windows.
    $cpuIni = @{}
    $kunci = @{}
    foreach ($p in $proses) {
        $k = "$($p.ProcessId)/$($p.CreationDate.Ticks)"
        $kunci[[int]$p.ProcessId] = $k
        $cpuIni[$k] = ([double]$p.KernelModeTime + [double]$p.UserModeTime) / 1e7
    }
    $perf = @{}
    foreach ($c in Get-CimInstance Win32_PerfFormattedData_PerfProc_Process) {
        $perf[[int]$c.IDProcess] = [double]$c.WorkingSetPrivate
    }
    $bebas = [math]::Round((Get-CimInstance Win32_OperatingSystem).FreePhysicalMemory / 1024)

    $baris = @()
    $aplikasiIni = @()
    foreach ($nama in $Akar.Keys) {
        $cocok = $Akar[$nama]
        $pidAkar = @($proses | Where-Object { & $cocok ($_.Name -replace '\.exe$', '').ToLower() } | ForEach-Object { [int]$_.ProcessId })
        if ($pidAkar.Count -eq 0) { continue }
        $pohon = Get-Pohon -Semua $proses -PidAkar $pidAkar
        $total = 0.0
        foreach ($p in $pohon) { if ($perf.ContainsKey($p)) { $total += $perf[$p] } }
        $mb = [math]::Round($total / 1MB, 1)
        $aplikasiIni += $nama
        $cpu = ""
        if ($AplikasiLalu -contains $nama) {
            $detikCpu = 0.0
            foreach ($p in $pohon) {
                $k = $kunci[$p]
                # Proses baru: seluruh waktu CPU-nya terpakai sejak catatan lalu.
                $detikCpu += $cpuIni[$k] - $(if ($CpuLalu.ContainsKey($k)) { $CpuLalu[$k] } else { 0 })
            }
            $cpu = [math]::Round(100 * $detikCpu / ($jamIni - $JamLalu) / $Inti, 1)
        }
        "$waktu,$nama,$($pohon.Count),$mb,$bebas,$cpu" | Out-File -FilePath $File -Append -Encoding utf8
        $baris += ("{0,-9} {1,2} proses  {2,7} MB  CPU {3,5} %" -f $nama, $pohon.Count, $mb, $cpu)
    }

    $CpuLalu = $cpuIni
    $JamLalu = $jamIni
    $AplikasiLalu = $aplikasiIni

    if ($baris.Count -eq 0) {
        Write-Host "$waktu  (SEB / USB Exam belum berjalan)  RAM bebas sistem: $bebas MB"
    } else {
        Write-Host ("$waktu  " + ($baris -join "   |   ") + "   |   RAM bebas: $bebas MB")
    }
    Start-Sleep -Seconds $Detik
}
