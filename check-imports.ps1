<#
.SYNOPSIS
    Fails when the Windows exe needs a DLL that a clean Windows 10 or 11 may lack. Built against
    the dynamic C runtime, the exe imports VCRUNTIME140.dll and does not even start without the
    Visual C++ Redistributable; .cargo/config.toml links that runtime into the exe.
#>
[CmdletBinding()]
param([Parameter(Mandatory)] [string] $Path)

$ErrorActionPreference = 'Stop'

# The imports of the exe as built. Add one only after checking that Windows 10 ships it; the
# api-ms-win-crt-* sets stay out, they belong to the C runtime.
$systemDlls = @(
    'advapi32.dll', 'api-ms-win-core-synch-l1-2-0.dll', 'api-ms-win-core-winrt-error-l1-1-0.dll',
    'bcryptprimitives.dll', 'combase.dll', 'dwmapi.dll', 'dwrite.dll', 'dxgi.dll', 'gdi32.dll',
    'imm32.dll', 'iphlpapi.dll', 'kernel32.dll', 'ntdll.dll', 'ole32.dll', 'oleaut32.dll',
    'opengl32.dll', 'propsys.dll', 'setupapi.dll', 'shell32.dll', 'shlwapi.dll',
    'uiautomationcore.dll', 'user32.dll', 'uxtheme.dll', 'winhttp.dll', 'ws2_32.dll'
)

# Places in the PE format: which data directory lists the imports and the delayed imports, and
# for each the size of one entry and where in it the DLL's name is given.
$importTables = @(
    @{ Directory = 1; EntrySize = 20; NameField = 12 },
    @{ Directory = 13; EntrySize = 32; NameField = 4 }
)
$peSignature = 0x4550
$pe64Magic = 0x20b
$sectionHeaderSize = 40

$bytes = [System.IO.File]::ReadAllBytes((Resolve-Path -LiteralPath $Path).Path)
$header = [BitConverter]::ToInt32($bytes, 0x3C)
if ([BitConverter]::ToUInt32($bytes, $header) -ne $peSignature) { throw "$Path is not a Windows program" }
$sectionCount = [BitConverter]::ToUInt16($bytes, $header + 6)
$optionalHeader = $header + 24
if ([BitConverter]::ToUInt16($bytes, $optionalHeader) -ne $pe64Magic) { throw "$Path is not a 64-bit program" }
$sectionTable = $optionalHeader + [BitConverter]::ToUInt16($bytes, $header + 20)

# Addresses in the file's tables count in memory; the sections say where that lies in the file.
function Get-FileOffset {
    param([uint32] $Address)
    for ($index = 0; $index -lt $sectionCount; $index++) {
        $section = $sectionTable + $sectionHeaderSize * $index
        $start = [BitConverter]::ToUInt32($bytes, $section + 12)
        $size = [Math]::Max([BitConverter]::ToUInt32($bytes, $section + 8), [BitConverter]::ToUInt32($bytes, $section + 16))
        if ($Address -ge $start -and $Address -lt $start + $size) {
            return $Address - $start + [BitConverter]::ToUInt32($bytes, $section + 20)
        }
    }
    throw "address $Address lies in no section of $Path"
}

function Get-ImportedDlls {
    param([hashtable] $Table)
    $tableAddress = [BitConverter]::ToUInt32($bytes, $optionalHeader + 112 + 8 * $Table.Directory)
    if ($tableAddress -eq 0) { return }
    $entry = Get-FileOffset $tableAddress
    # An entry without a name ends the table.
    while (($nameAddress = [BitConverter]::ToUInt32($bytes, $entry + $Table.NameField)) -ne 0) {
        $name = Get-FileOffset $nameAddress
        $end = [Array]::IndexOf($bytes, [byte]0, [int]$name)
        [System.Text.Encoding]::ASCII.GetString($bytes, $name, $end - $name)
        $entry += $Table.EntrySize
    }
}

$imports = @($importTables | ForEach-Object { Get-ImportedDlls $_ })
if (-not $imports) { throw "$Path names no DLL; the import tables were not read" }
Write-Host "$Path needs $($imports -join ', ')"
$foreign = @($imports | Where-Object { $systemDlls -notcontains $_ })
if ($foreign) { throw "$Path needs DLLs a clean Windows may lack: $($foreign -join ', ')" }
