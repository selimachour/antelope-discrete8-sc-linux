# Read-only discovery report. Does not read input reports, send vendor
# commands, change drivers, or stop Antelope software. No administrator needed.
param([string]$OutputPath = (Join-Path $PSScriptRoot 'd8-usb-diagnostics.json'))
$ErrorActionPreference = 'Stop'
$report = [ordered]@{
    time = (Get-Date -Format 'yyyy-MM-ddTHH:mm:ss')
    powershell = $PSVersionTable.PSVersion.ToString()
    process64 = [Environment]::Is64BitProcess
    expectedUsbId = '23e5:a2b4'
    cli = $null
    nativeHid = $null
    pnp = @()
    cim = @()
    drivers = @()
    errors = @()
}
$cli = Join-Path $PSScriptRoot 'd8ctl.exe'
if (!(Test-Path $cli)) { $cli = Join-Path $PSScriptRoot '..\target\release\d8ctl.exe' }
try {
    if (!(Test-Path $cli)) { throw 'd8ctl.exe not found beside this script or in target\release' }
    $lines = & $cli devices --json 2>&1
    $report.cli = [ordered]@{ exitCode = $LASTEXITCODE; output = ($lines -join "`n") }
} catch { $report.errors += "CLI: $($_.Exception.Message)" }

try {
    $devices = @(Get-PnpDevice -PresentOnly | Where-Object {
        $_.InstanceId -match 'VID_23E5' -or $_.FriendlyName -match 'Antelope|Discrete.?8'
    })
    foreach ($device in $devices) {
        $entry = [ordered]@{ name = $device.FriendlyName; status = $device.Status; class = $device.Class; instanceId = $device.InstanceId; properties = [ordered]@{} }
        foreach ($key in @('HardwareIds', 'CompatibleIds', 'Service', 'DriverProvider', 'DriverVersion', 'ClassGuid', 'ProblemCode')) {
            try {
                $entry.properties[$key] = (Get-PnpDeviceProperty -InstanceId $device.InstanceId -KeyName "DEVPKEY_Device_$key").Data
            } catch { $entry.properties[$key] = "Unavailable: $($_.Exception.Message)" }
        }
        $report.pnp += $entry
    }
} catch { $report.errors += "PnP: $($_.Exception.Message)" }

# CIM provides a second view and a fallback for stripped-down Windows installs.
try {
    $report.cim = @(Get-CimInstance Win32_PnPEntity -Filter "PNPDeviceID LIKE '%VID_23E5%'" |
        Select-Object Name, PNPDeviceID, PNPClass, Service, Status, ConfigManagerErrorCode, HardwareID)
} catch { $report.errors += "CIM devices: $($_.Exception.Message)" }
try {
    $report.drivers = @(Get-CimInstance Win32_PnPSignedDriver -Filter "DeviceID LIKE '%VID_23E5%'" |
        Select-Object DeviceName, DeviceID, DriverProviderName, DriverVersion, InfName, IsSigned)
} catch { $report.errors += "CIM drivers: $($_.Exception.Message)" }

# This probes metadata handles only: no input reports, feature reports or writes.
try {
    if (!('D8NativeHidProbe' -as [type])) {
        Add-Type -TypeDefinition @'
using System;
using System.Collections.Generic;
using System.Runtime.InteropServices;
using Microsoft.Win32.SafeHandles;
public static class D8NativeHidProbe {
    [StructLayout(LayoutKind.Sequential)]
    public struct Attributes { public uint Size; public ushort VendorID, ProductID, VersionNumber; }
    public class OpenResult {
        public string Access; public bool Opened; public int OpenError;
        public bool AttributesRead; public int AttributesError;
        public string VendorID, ProductID;
    }
    public class Entry { public string Path; public OpenResult[] Opens; }
    public class Result {
        public string InterfaceGuid; public uint SizeResult, ListResult;
        public int TotalPaths; public Entry[] AntelopePaths;
    }
    [DllImport("hid.dll", ExactSpelling=true)] static extern void HidD_GetHidGuid(out Guid guid);
    [DllImport("hid.dll", ExactSpelling=true, SetLastError=true)]
    [return: MarshalAs(UnmanagedType.U1)]
    static extern bool HidD_GetAttributes(SafeFileHandle handle, ref Attributes attributes);
    [DllImport("cfgmgr32.dll", CharSet=CharSet.Unicode, ExactSpelling=true)]
    static extern uint CM_Get_Device_Interface_List_SizeW(out uint length, ref Guid guid, IntPtr id, uint flags);
    [DllImport("cfgmgr32.dll", CharSet=CharSet.Unicode, ExactSpelling=true)]
    static extern uint CM_Get_Device_Interface_ListW(ref Guid guid, IntPtr id, [Out] char[] buffer, uint length, uint flags);
    [DllImport("kernel32.dll", CharSet=CharSet.Unicode, ExactSpelling=true, SetLastError=true)]
    static extern SafeFileHandle CreateFileW(string name, uint access, uint share, IntPtr security, uint creation, uint flags, IntPtr template);
    static OpenResult Probe(string path, string label, uint access) {
        var result=new OpenResult(); result.Access=label;
        using (var handle=CreateFileW(path,access,3,IntPtr.Zero,3,0x40000000,IntPtr.Zero)) {
            if (handle.IsInvalid) {result.OpenError=Marshal.GetLastWin32Error();return result;}
            result.Opened=true;
            var attributes=new Attributes(); attributes.Size=(uint)Marshal.SizeOf(typeof(Attributes));
            result.AttributesRead=HidD_GetAttributes(handle,ref attributes);
            if (!result.AttributesRead) result.AttributesError=Marshal.GetLastWin32Error();
            result.VendorID=attributes.VendorID.ToString("x4"); result.ProductID=attributes.ProductID.ToString("x4");
        }
        return result;
    }
    public static Result Inspect() {
        var result=new Result(); Guid guid; HidD_GetHidGuid(out guid);result.InterfaceGuid=guid.ToString();
        char[] buffer=null;
        for (int attempt=0;attempt<3;attempt++) {
            uint length;result.SizeResult=CM_Get_Device_Interface_List_SizeW(out length,ref guid,IntPtr.Zero,0);
            if (result.SizeResult!=0) break;
            buffer=new char[length];result.ListResult=CM_Get_Device_Interface_ListW(ref guid,IntPtr.Zero,buffer,length,0);
            if (result.ListResult!=26) break; // CR_BUFFER_SMALL: retry a changing list.
        }
        var entries=new List<Entry>();
        if (result.SizeResult==0 && result.ListResult==0 && buffer!=null) {
            var paths=new string(buffer).Split(new char[]{'\0'},StringSplitOptions.RemoveEmptyEntries);
            result.TotalPaths=paths.Length;
            foreach (string path in paths) {
                if (path.IndexOf("vid_23e5",StringComparison.OrdinalIgnoreCase)<0) continue;
                var entry=new Entry();entry.Path=path;
                entry.Opens=new OpenResult[]{Probe(path,"metadata",0),Probe(path,"read",0x80000000),Probe(path,"read-write",0xc0000000)};
                entries.Add(entry);
            }
        }
        result.AntelopePaths=entries.ToArray();return result;
    }
}
'@
    }
    $report.nativeHid = [D8NativeHidProbe]::Inspect()
} catch { $report.errors += "Native HID metadata probe: $($_.Exception.Message)" }

$json = $report | ConvertTo-Json -Depth 8
$json | Set-Content -LiteralPath $OutputPath -Encoding UTF8
Write-Output $json
Write-Host "`nSaved report: $OutputPath"
Write-Host 'Please provide this report together with the exact d8control connection error.'
