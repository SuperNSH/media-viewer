param([switch]$Check)
$ErrorActionPreference = 'Stop'
# why: Windows guards a user's choice, which a stock image has for txt and png and needs not have for md.
$type = '.md'
$progid = 'NshSmoke'
$marker = Join-Path $env:RUNNER_TEMP 'nsh-smoke-opened.txt'
$handler = Join-Path $env:RUNNER_TEMP 'nsh-smoke-handler.cmd'
$probe = Join-Path $env:RUNNER_TEMP "nsh-smoke-probe$type"

function Get-Opened {
  $lines = @(Get-Content -Path $marker -ErrorAction SilentlyContinue)
  $names = $lines | Where-Object { $_.Trim() } | ForEach-Object { Split-Path -Leaf $_.Trim().Trim('"') }
  (@($names) | Sort-Object) -join ','
}

function Wait-Opened($want) {
  for ($look = 0; $look -lt 150; $look++) {
    $opened = Get-Opened
    if ($opened -eq $want) { break }
    Start-Sleep -Milliseconds 200
  }
  $opened
}

if ($Check) {
  $want = (@((Split-Path -Leaf $probe), 'notes.md', 'notes.md', 'two.md', 'two.md') | Sort-Object) -join ','
  $opened = Wait-Opened $want
  if ($opened -ne $want) { throw "The smoke handler opened '$opened', not '$want'." }
  "The smoke handler opened $opened."
  exit 0
}

function Set-DefaultValue($path, $value) {
  $key = [Microsoft.Win32.Registry]::CurrentUser.CreateSubKey("Software\Classes\$path")
  $key.SetValue('', $value)
  $key.Close()
}

Set-Content -Path $handler -Value "@echo `"%~1`">>`"$marker`""
Set-DefaultValue $type $progid
Set-DefaultValue "$progid\shell\open\command" "`"$handler`" `"%1`""

Set-Content -Path $probe -Value 'probe'
Remove-Item -Path $marker -ErrorAction SilentlyContinue
Start-Process -FilePath $probe -Verb Open
$want = Split-Path -Leaf $probe
if ((Wait-Opened $want) -ne $want) {
  $ErrorActionPreference = 'Continue'
  reg query "HKCU\Software\Microsoft\Windows\CurrentVersion\Explorer\FileExts\$type" /s 2>&1 | ForEach-Object { "$_" }
  throw "Windows does not open $type with the smoke handler."
}
"Windows opens $type with the smoke handler."
exit 0
