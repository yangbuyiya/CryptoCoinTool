param(
    [ValidateSet('monitors','notifications','action','usage','minimized','chartSize','accountPreview','accountAffinity')] [string]$Mode,
    [string]$Identity,
    [string]$Argument
)
$ErrorActionPreference = 'Stop'
[Console]::OutputEncoding = [Text.UTF8Encoding]::new($false)

if ($Mode -eq 'monitors') {
    Add-Type -AssemblyName System.Windows.Forms
    Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
public static class MonitorDpi {
    [DllImport("shcore.dll")] public static extern int SetProcessDpiAwareness(int awareness);
    [DllImport("user32.dll")] public static extern IntPtr MonitorFromPoint(System.Drawing.Point point, uint flags);
    [DllImport("shcore.dll")] public static extern int GetDpiForMonitor(IntPtr monitor, int type, out uint x, out uint y);
}
'@ -ReferencedAssemblies System.Drawing
    [MonitorDpi]::SetProcessDpiAwareness(2) | Out-Null
    $items = foreach ($screen in [Windows.Forms.Screen]::AllScreens) {
        $area = $screen.WorkingArea
        $point = [Drawing.Point]::new($area.Left + 48,$area.Top + 48)
        $monitor = [MonitorDpi]::MonitorFromPoint($point,2)
        [uint32]$x = 0
        [uint32]$y = 0
        if ([MonitorDpi]::GetDpiForMonitor($monitor,0,[ref]$x,[ref]$y) -ne 0) { throw 'Cannot read monitor DPI' }
        [pscustomobject]@{scale = $x / 96; position = @($point.X,$point.Y); area = @($area.Left,$area.Top,$area.Right,$area.Bottom)}
    }
    ConvertTo-Json -InputObject @($items) -Compress
    return
}
if ($Mode -in @('accountPreview','accountAffinity')) {
    $proc = Get-Process -Id ([int]$Argument)
    if ($proc.MainWindowHandle -eq [IntPtr]::Zero -or $proc.Path -ne $Identity) {
        throw 'Expected the isolated desktop test window'
    }
    Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
public static class AccountPreview {
    [DllImport("user32.dll", SetLastError = true)] static extern bool GetWindowDisplayAffinity(IntPtr hwnd, out uint affinity);
    public static uint Affinity(IntPtr window) {
        uint value;
        if (!GetWindowDisplayAffinity(window, out value))
            throw new System.ComponentModel.Win32Exception(Marshal.GetLastWin32Error());
        return value;
    }
    [DllImport("user32.dll")] static extern IntPtr SendMessageTimeoutW(IntPtr hwnd, uint msg, UIntPtr w, IntPtr l, uint flags, uint timeout, out UIntPtr result);
    public static void Request(IntPtr window) {
        UIntPtr result;
        // WM_DWMSENDICONICTHUMBNAIL with the bounds of a shell preview.
        if (SendMessageTimeoutW(window, 0x0323, UIntPtr.Zero, new IntPtr((150 << 16) | 94), 2, 2500, out result) == IntPtr.Zero)
            throw new Exception("Preview request failed");
    }
}
'@
    if ($Mode -eq 'accountPreview') { [AccountPreview]::Request($proc.MainWindowHandle) }
    [AccountPreview]::Affinity($proc.MainWindowHandle) | ConvertTo-Json -Compress
    return
}
if ($Mode -eq 'chartSize') {
    $proc = Get-Process -Id ([int]$Argument)
    if ($proc.ProcessName -ne 'tick-chart-qa') { throw 'Expected isolated chart process' }
    Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
public static class ChartQA {
    [DllImport("user32.dll")] static extern IntPtr SetThreadDpiAwarenessContext(IntPtr context);
    [DllImport("user32.dll")] static extern uint GetDpiForWindow(IntPtr w);
    [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr w, out Rect r);
    [DllImport("user32.dll")] static extern bool GetClientRect(IntPtr w, out Rect r);
    struct Rect { public int left,top,right,bottom; }
    [DllImport("user32.dll")] static extern int GetWindowLong(IntPtr w,int index);
    [DllImport("user32.dll")] static extern bool SetWindowPos(IntPtr w, IntPtr z,int x,int y,int width,int height,uint flags);
    public static bool Resize(IntPtr w) {
        SetThreadDpiAwarenessContext(new IntPtr(-4));
        int dpi = (int)GetDpiForWindow(w);
        Rect outer, inner;
        if (dpi==0 || !GetWindowRect(w,out outer) || !GetClientRect(w,out inner) ||
            !SetWindowPos(w, IntPtr.Zero,0,0,640*dpi/96+outer.right-outer.left-inner.right,
                460*dpi/96+outer.bottom-outer.top-inner.bottom,22)) throw new Exception("Resize failed");
        return (GetWindowLong(w,-20) & 8) != 0;
    }
}
'@
    [ChartQA]::Resize($proc.MainWindowHandle) | ConvertTo-Json
    return
}
if ($Mode -in @('minimized','usage') -and [int]$Argument -le 0) { throw 'A desktop process ID is required' }
if ($Mode -eq 'minimized') {
    Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
public static class TickWindowState {
    private delegate bool Visit(IntPtr window, IntPtr arg);
    [DllImport("user32.dll")] private static extern bool EnumWindows(Visit visit, IntPtr arg);
    [DllImport("user32.dll")] private static extern uint GetWindowThreadProcessId(IntPtr window, out uint pid);
    [DllImport("user32.dll")] private static extern bool IsWindowVisible(IntPtr window);
    [DllImport("user32.dll")] private static extern bool IsIconic(IntPtr window);
    public static bool IsMinimized(uint process) {
        // MainWindowHandle may refer to the single-instance helper instead of the widget.
        bool found = false;
        EnumWindows(delegate(IntPtr window, IntPtr arg) {
            uint pid;
            GetWindowThreadProcessId(window, out pid);
            found = pid == process && IsWindowVisible(window) && IsIconic(window);
            return !found;
        }, IntPtr.Zero);
        return found;
    }
}
'@
    [TickWindowState]::IsMinimized([uint32]$Argument) | ConvertTo-Json -Compress
    return
}
if ($Mode -eq 'usage') {
    $ids = @([int]$Argument)
    $processes = Get-CimInstance Win32_Process
    do {
        $descendants = @($processes | Where-Object { $_.ParentProcessId -in $ids -and $_.ProcessId -notin $ids } | ForEach-Object ProcessId)
        $ids += $descendants
    } while ($descendants.Count -gt 0)
    $samples = @(Get-CimInstance Win32_PerfRawData_PerfProc_Process | Where-Object { $_.IDProcess -in $ids })
    [pscustomobject]@{
        count = $samples.Count
        cpu = ($samples | Measure-Object PercentProcessorTime -Sum).Sum
        privateBytes = ($samples | Measure-Object WorkingSetPrivate -Sum).Sum
        ticks = [DateTime]::UtcNow.Ticks
    } | ConvertTo-Json -Compress
    return
}
$toast = [Windows.UI.Notifications.ToastNotificationManager,Windows.UI.Notifications,ContentType=WindowsRuntime]
$items = foreach ($item in $toast::History.GetHistory($Identity)) {
    if (!$item -or !$item.Content) { continue }
    $xml = [xml]$item.Content.GetXml()
    [pscustomobject]@{
        launch = $xml.toast.launch
        title = $xml.toast.visual.binding.text[0]
        body = $xml.toast.visual.binding.text[1]
        action = $xml.toast.actions.action.arguments
        caption = $xml.toast.actions.action.content
    }
}
if ($Mode -eq 'notifications') {
    ConvertTo-Json -InputObject @($items) -Compress
} else {
    $link = @($items | Where-Object { $_.action -ceq $Argument -and $_.launch -ceq $Argument })
    if ($link.Count -ne 1 -or $Argument -cnotmatch ('^' + [Regex]::Escape($Identity) + '://record/\d+/\d+$')) {
        throw 'No matching action on the installed notification'
    }
    & (Join-Path $PSScriptRoot "click-notification.ps1") -Identity $Identity -Title $link[0].title -Caption $link[0].caption
}
