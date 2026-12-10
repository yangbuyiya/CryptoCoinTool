param([string]$Identity, [string]$Title, [string]$Caption)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes, System.Windows.Forms
Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
public static class TickNotificationInput {
    [DllImport("shcore.dll")] public static extern int SetProcessDpiAwareness(int awareness);
    [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
    [DllImport("user32.dll")] public static extern bool SetPhysicalCursorPos(int x, int y);
    [DllImport("user32.dll")] public static extern void keybd_event(byte key, byte scan, uint flags, UIntPtr extra);
    [DllImport("user32.dll")] public static extern void mouse_event(uint flags, uint x, uint y, uint data, UIntPtr extra);
}
'@
[TickNotificationInput]::SetProcessDpiAwareness(2) | Out-Null
$tree = [Windows.Automation.TreeScope]
$element = [Windows.Automation.AutomationElement]
function Find-ById($parent, $id) {
    $parent.FindFirst($tree::Descendants, [Windows.Automation.PropertyCondition]::new($element::AutomationIdProperty, $id))
}
function Click-Element($control) {
    $r = $control.Current.BoundingRectangle
    if ($control.Current.IsOffscreen -or $r.IsEmpty) { throw 'The notification control is off screen' }
    [void][TickNotificationInput]::SetPhysicalCursorPos([int]($r.X + $r.Width / 2),[int]($r.Y + $r.Height / 2))
    Start-Sleep -Milliseconds 150
    [TickNotificationInput]::mouse_event(2,0,0,0,[UIntPtr]::Zero)
    [TickNotificationInput]::mouse_event(4,0,0,0,[UIntPtr]::Zero)
}
function Get-NotificationList {
    $handle = [TickNotificationInput]::GetForegroundWindow()
    if ($handle -eq [IntPtr]::Zero) { return }
    $foreground = $element::FromHandle($handle)
    if ($foreground.Current.ClassName -eq 'Windows.UI.Core.CoreWindow') {
        $view = Find-ById $foreground 'MainListView'
        if ($view) { return $view }
    }
    foreach ($shellWindow in $root.FindAll($tree::Children, [Windows.Automation.PropertyCondition]::new($element::ClassNameProperty,'Windows.UI.Core.CoreWindow'))) {
        if (!$shellWindow.Current.IsOffscreen) {
            $view = Find-ById $shellWindow 'MainListView'
            if ($view -and !$view.Current.IsOffscreen) { return $view }
        }
    }
}
$root = $element::RootElement
$tray = $root.FindFirst($tree::Children, [Windows.Automation.PropertyCondition]::new($element::ClassNameProperty,'Shell_TrayWnd'))
$buttons = $tray.FindAll($tree::Descendants,[Windows.Automation.PropertyCondition]::new($element::ClassNameProperty,'SystemTray.OmniButton'))
$clock = $buttons | Where-Object { $_.Current.Name -match '\d{1,2}:\d{2}' } | Select-Object -First 1
$cursor = [Windows.Forms.Cursor]::Position
$opened = $false
try {
    $list = Get-NotificationList
    if (!$list) {
        if (!$clock) { throw 'Could not locate the Windows notification center button' }
        Click-Element $clock
        $opened = $true
    }
    for ($i = 0; !$list -and $i -lt 30; $i++) { Start-Sleep -Milliseconds 100; $list = Get-NotificationList }
    if (!$list) {
        [TickNotificationInput]::keybd_event(0x5b,0,0,[UIntPtr]::Zero)
        [TickNotificationInput]::keybd_event(0x4e,0,0,[UIntPtr]::Zero)
        [TickNotificationInput]::keybd_event(0x4e,0,2,[UIntPtr]::Zero)
        [TickNotificationInput]::keybd_event(0x5b,0,2,[UIntPtr]::Zero)
        for ($i = 0; !$list -and $i -lt 30; $i++) { Start-Sleep -Milliseconds 100; $list = Get-NotificationList }
    }
    if (!$list) {
        $current = $element::FromHandle([TickNotificationInput]::GetForegroundWindow()).Current
        throw "Notification Center did not open. Foreground class $($current.ClassName), clock $($clock.Current.BoundingRectangle)."
    }
    $groups = $list.FindAll($tree::Children, [Windows.Automation.Condition]::TrueCondition)
    $group = $groups | Where-Object { $_.Current.Name.Contains('Tick Trend Check') } | Select-Object -First 1
    if (!$group) {
        $group = $groups | Where-Object { $_.Current.Name.Contains($Identity) -and !$_.Current.Name.Contains('!') } | Select-Object -First 1
    }
    if (!$group) { throw 'Isolated notification group was not found' }
    $exactTitle = [Windows.Automation.PropertyCondition]::new($element::NameProperty, $Title)
    $text = $group.FindFirst($tree::Descendants, $exactTitle)
    if (!$text) {
        $more = Find-ById $group 'SeeMoreLessButton'
        if ($more) { $more.GetCurrentPattern([Windows.Automation.InvokePattern]::Pattern).Invoke() }
        for ($i = 0; !$text -and $i -lt 20; $i++) {
            Start-Sleep -Milliseconds 100
            $text = $group.FindFirst($tree::Descendants,$exactTitle)
        }
    }
    if (!$text) { throw "Cannot locate the requested notification: $Title" }
    $item = $text
    while ($item -and $item.Current.ControlType -ne [Windows.Automation.ControlType]::ListItem) {
        $item = [Windows.Automation.TreeWalker]::ControlViewWalker.GetParent($item)
    }
    if (!$item) { throw 'Windows notification list item was not found' }
    if ($item.Current.IsOffscreen) {
        $item.GetCurrentPattern([Windows.Automation.ScrollItemPattern]::Pattern).ScrollIntoView()
    }
    $expand = $item.GetCurrentPattern([Windows.Automation.ExpandCollapsePattern]::Pattern)
    if ($expand.Current.ExpandCollapseState -eq [Windows.Automation.ExpandCollapseState]::Collapsed) { $expand.Expand() }
    $byCaption = [Windows.Automation.PropertyCondition]::new($element::NameProperty,$Caption)
    $action = $null
    for ($i = 0; !$action -and $i -lt 20; $i++) {
        Start-Sleep -Milliseconds 100
        $action = $item.FindFirst($tree::Descendants,$byCaption)
    }
    if (!$action) { throw 'The expanded notification did not expose the registered action button' }
    $action.GetCurrentPattern([Windows.Automation.InvokePattern]::Pattern).Invoke()
    Start-Sleep -Milliseconds 350
} finally {
    if ($opened -and (Get-NotificationList)) { Click-Element $clock }
    [Windows.Forms.Cursor]::Position = $cursor
}
