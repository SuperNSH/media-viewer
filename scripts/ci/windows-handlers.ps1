param([string[]]$Types = @('.txt', '.png'))
$ErrorActionPreference = 'Stop'
Add-Type -TypeDefinition @"
using System.Collections.Generic;
using System.Runtime.InteropServices;
using System.Text;

[ComImport, Guid("F04061AC-1659-4A3F-A954-775AA57FC083"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
public interface IAssocHandler {
  [PreserveSig] int GetName([MarshalAs(UnmanagedType.LPWStr)] out string name);
}

[ComImport, Guid("973810AE-9599-4B88-9E4D-6EE98C9552DA"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
public interface IEnumAssocHandlers {
  [PreserveSig] int Next(uint count, out IAssocHandler handler, out uint fetched);
}

public static class Shell {
  [DllImport("shlwapi.dll", CharSet = CharSet.Unicode)]
  public static extern int AssocQueryStringW(uint flags, int what, string type, string verb, StringBuilder value, ref uint length);

  [DllImport("shell32.dll", CharSet = CharSet.Unicode)]
  static extern int SHAssocEnumHandlers(string type, int filter, out IEnumAssocHandlers handlers);

  public static string[] Handlers(string type, int filter) {
    var names = new List<string>();
    IEnumAssocHandlers handlers;
    if (SHAssocEnumHandlers(type, filter, out handlers) >= 0) {
      IAssocHandler handler;
      uint fetched;
      while (handlers.Next(1, out handler, out fetched) == 0 && fetched == 1) {
        string name;
        handler.GetName(out name);
        names.Add(name);
      }
    }
    return names.ToArray();
  }
}
"@

$classes = [Microsoft.Win32.Registry]::ClassesRoot
$user = [Microsoft.Win32.Registry]::CurrentUser
$machine = [Microsoft.Win32.Registry]::LocalMachine
$fileExts = 'Software\Microsoft\Windows\CurrentVersion\Explorer\FileExts'

function Get-Value($hive, $path, $name) {
  $key = $hive.OpenSubKey($path)
  if ($key) {
    $key.GetValue($name)
    $key.Close()
  }
}

function Set-Value($path, $name, $value) {
  $key = $user.CreateSubKey("Software\Classes\$path")
  $key.SetValue($name, $value)
  $key.Close()
}

function Get-ProgId($type) {
  $progid = Get-Value $user "$fileExts\$type\UserChoice" 'ProgId'
  if (-not $progid) { $progid = Get-Value $user "Software\Classes\$type" '' }
  if (-not $progid) { $progid = Get-Value $machine "Software\Classes\$type" '' }
  $progid
}

function Show-Key($key) {
  $ErrorActionPreference = 'Continue'
  "-- $key"
  reg query $key /s 2>&1 | ForEach-Object { "$_" }
}

# why: this repeats Launch::of in src/platform/windows.rs, so the log says what the library would answer.
function Get-Launch($type) {
  foreach ($what in 1, 18, 17, 21) {
    $length = [uint32]0
    if ([Shell]::AssocQueryStringW(0x400, $what, $type, 'open', $null, [ref]$length) -ge 0) { return 'DefaultApp' }
  }
  if ([Shell]::Handlers($type, 1).Length -gt 0) { return 'Picker' }
  'NoApp'
}

function Show-Association($type) {
  "== $type"
  Show-Key "HKCU\$fileExts\$type"
  Show-Key "HKCU\Software\Classes\$type"
  Show-Key "HKLM\Software\Classes\$type"
  $progid = Get-ProgId $type
  if ($progid) {
    Show-Key "HKCU\Software\Classes\$progid"
    Show-Key "HKLM\Software\Classes\$progid"
  }
  foreach ($query in @{ command = 1; droptarget = 17; delegate = 18; progid = 20; appid = 21 }.GetEnumerator()) {
    $length = [uint32]1024
    $value = [System.Text.StringBuilder]::new(1024)
    $result = [Shell]::AssocQueryStringW(0x400, $query.Value, $type, 'open', $value, [ref]$length)
    '-- {0}: 0x{1:X8} {2}' -f $query.Key, $result, $value
  }
  "-- handlers: $([Shell]::Handlers($type, 0) -join ' | ')"
  "-- recommended handlers: $([Shell]::Handlers($type, 1) -join ' | ')"
  "-- the library would answer: $(Get-Launch $type)"
}

$marker = Join-Path $env:RUNNER_TEMP 'nsh-smoke-opened.txt'
$handler = Join-Path $env:RUNNER_TEMP 'nsh-smoke-handler.cmd'
Set-Content -Path $handler -Value "@echo opened> `"$marker`""
$command = "`"$handler`" `"%1`""

# why: Windows protects a per-user choice, so the handler goes into the ProgId that is in force; HKCU outranks HKLM there.
function Register-Handler($type) {
  $progid = Get-ProgId $type
  if (-not $progid) {
    $progid = 'NshSmoke'
    Set-Value $type '' $progid
  }
  $verb = "$progid\shell\open"
  $delegated = $null -ne (Get-Value $classes "$verb\command" 'DelegateExecute')
  $packaged = (Get-Value $classes $verb 'AppUserModelID') -or (Get-Value $classes "$progid\Application" 'AppUserModelID')
  $dropTarget = Get-Value $classes "$verb\DropTarget" 'Clsid'
  Set-Value "$verb\command" '' $command
  if ($delegated -or $packaged) { Set-Value "$verb\command" 'DelegateExecute' '' }
  if ($dropTarget) { Set-Value "$verb\DropTarget" 'Clsid' '' }
  "$type uses the ProgId $progid."
}

foreach ($type in $Types) { Show-Association $type }

$failed = @()
foreach ($type in $Types) {
  Register-Handler $type

  $probe = Join-Path $env:RUNNER_TEMP "nsh-smoke-probe$type"
  Set-Content -Path $probe -Value 'probe'
  Remove-Item -Path $marker -ErrorAction SilentlyContinue
  $refusal = ''
  try { Start-Process -FilePath $probe -Verb Open } catch { $refusal = "$_" }
  for ($look = 0; $look -lt 150 -and -not (Test-Path $marker); $look++) { Start-Sleep -Milliseconds 200 }
  if (Test-Path $marker) {
    "Windows opens $type with the smoke handler."
  } else {
    Show-Association $type
    $failed += "Windows does not open $type with the smoke handler. $refusal"
  }
}
if ($failed) { throw ($failed -join ' ') }
exit 0
