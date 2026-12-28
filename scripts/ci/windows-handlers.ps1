$ErrorActionPreference = 'Stop'
Add-Type -TypeDefinition @"
using System.Runtime.InteropServices;
using System.Text;
public static class Shlwapi {
  [DllImport("shlwapi.dll", CharSet = CharSet.Unicode)]
  public static extern int AssocQueryStringW(uint flags, int what, string type, string verb, StringBuilder value, ref uint length);
}
"@

function Show-Association($type) {
  "== $type"
  foreach ($key in "HKCU\Software\Microsoft\Windows\CurrentVersion\Explorer\FileExts\$type", "HKCU\Software\Classes\$type", "HKLM\Software\Classes\$type") {
    "-- $key"
    reg query $key /s 2>&1
  }
  foreach ($query in @{ command = 1; droptarget = 17; delegate = 18; appid = 21 }.GetEnumerator()) {
    $length = [uint32]1024
    $value = [System.Text.StringBuilder]::new(1024)
    $result = [Shlwapi]::AssocQueryStringW(0x400, $query.Value, $type, 'open', $value, [ref]$length)
    '-- {0}: 0x{1:X8} {2}' -f $query.Key, $result, $value
  }
}

function Set-Default($key, $value) {
  New-Item -Path "HKCU:\Software\Classes\$key" -Force | Set-Item -Value $value
}

$marker = Join-Path $env:RUNNER_TEMP 'nsh-smoke-opened.txt'
$handler = Join-Path $env:RUNNER_TEMP 'nsh-smoke-handler.cmd'
Set-Content -Path $handler -Value "@echo opened> `"$marker`""
Set-Default 'NshSmoke\shell\open\command' "`"$handler`" `"%1`""

foreach ($type in '.txt', '.png') {
  Show-Association $type
  # why: a per-user choice outranks HKCU\Software\Classes, so the handler below would not be used.
  reg delete "HKCU\Software\Microsoft\Windows\CurrentVersion\Explorer\FileExts\$type" /f 2>&1
  Set-Default $type 'NshSmoke'

  $probe = Join-Path $env:RUNNER_TEMP "nsh-smoke-probe$type"
  Set-Content -Path $probe -Value 'probe'
  Remove-Item -Path $marker -ErrorAction SilentlyContinue
  $refusal = ''
  try { Start-Process -FilePath $probe -Verb Open } catch { $refusal = "$_" }
  for ($look = 0; $look -lt 150 -and -not (Test-Path $marker); $look++) { Start-Sleep -Milliseconds 200 }
  if (-not (Test-Path $marker)) {
    Show-Association $type
    throw "Windows does not open $type with the smoke handler. $refusal"
  }
  "Windows opens $type with the smoke handler."
}
exit 0
