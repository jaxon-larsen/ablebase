# Compares page counts for each DOCX in Word and LibreOffice, and for a PDF of the same name.
# Usage: scripts/check-docx-pages.ps1 <export-dir>...
# Needs Windows with Word, LibreOffice and Poppler's pdfinfo. Exits 1 on a mismatch or timeout.
param(
  [Parameter(Mandatory, Position = 0, ValueFromRemainingArguments)][string[]]$Dirs,
  [int]$TimeoutSeconds = 120
)

$soffice = "$env:ProgramFiles\LibreOffice\program\soffice.com"
if (-not (Test-Path $soffice)) { Write-Host "LibreOffice not found at $soffice"; exit 1 }
if (-not (Get-Command pdfinfo -ErrorAction SilentlyContinue)) { Write-Host 'pdfinfo not found on PATH'; exit 1 }

# Word can hang when automated, so it runs in a job that can be abandoned.
$wordJob = {
  param($files)
  $word = New-Object -ComObject Word.Application
  $word.DisplayAlerts = 0
  try {
    foreach ($file in $files) {
      $doc = $word.Documents.Open($file, $false, $true, $false)
      $doc.Repaginate()
      "$file|$($doc.ComputeStatistics(2))"
      $doc.Close(0)
    }
  } finally { $word.Quit([ref]0) }
}

function Get-AutomatedWord {
  Get-CimInstance Win32_Process -Filter "Name='WINWORD.EXE'" |
    Where-Object { $_.CommandLine -match '/Automation' } | ForEach-Object { $_.ProcessId }
}

function Get-PdfPages($path) {
  if (-not (Test-Path -LiteralPath $path)) { return '-' }
  $line = pdfinfo $path 2>$null | Select-String '^Pages:\s+(\d+)'
  if ($line) { $line.Matches[0].Groups[1].Value } else { '?' }
}

$failed = $false
foreach ($dir in $Dirs) {
  $files = [string[]]@(Get-ChildItem -LiteralPath $dir -Filter *.docx | ForEach-Object { $_.FullName })
  if (-not $files) { Write-Host "No DOCX files in $dir"; $failed = $true; continue }

  $temp = Join-Path ([IO.Path]::GetTempPath()) "ablebase-pages-$([guid]::NewGuid())"
  New-Item -ItemType Directory $temp | Out-Null
  $running = @(Get-AutomatedWord)
  $job = Start-Job $wordJob -ArgumentList (, $files)
  try {
    $userProfile = ([Uri]"$temp\profile").AbsoluteUri
    & $soffice --headless "-env:UserInstallation=$userProfile" --convert-to pdf --outdir $temp $files 2>$null | Out-Null

    if (-not (Wait-Job $job -Timeout $TimeoutSeconds)) {
      Write-Host "Word timed out in $dir"
      $failed = $true
      Get-AutomatedWord | Where-Object { $running -notcontains $_ } |
        ForEach-Object { Stop-Process -Id $_ -Force }
      Stop-Job $job
    }
    $wordPages = @{}
    Receive-Job $job | ForEach-Object { $file, $count = $_ -split '\|'; $wordPages[$file] = $count }

    foreach ($file in $files) {
      $name = [IO.Path]::GetFileNameWithoutExtension($file)
      $pdf = Get-PdfPages ([IO.Path]::ChangeExtension($file, 'pdf'))
      $word = if ($wordPages[$file]) { $wordPages[$file] } else { '?' }
      $libre = Get-PdfPages (Join-Path $temp "$name.pdf")
      # A missing exported PDF is fine, but both word processors must report a count.
      $same = $word -match '^\d+$' -and $word -eq $libre -and ($pdf -eq '-' -or $pdf -eq $word)
      if (-not $same) { $failed = $true }
      '{0,-8} {1,-30} pdf {2}  word {3}  libreoffice {4}' -f $(if ($same) { 'ok' } else { 'MISMATCH' }), $name, $pdf, $word, $libre
    }
  } finally {
    Remove-Job $job -Force
    Remove-Item -LiteralPath $temp -Recurse -Force -ErrorAction SilentlyContinue
  }
}
if ($failed) { exit 1 }
exit 0
