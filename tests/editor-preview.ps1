# Interactive Windows smoke test. Start Simple Screen in the tray before running.
# Use -Area to exercise rectangular capture. The fixture never saves a screenshot.
param([switch]$Area, [switch]$FromHome)
$ErrorActionPreference='Stop'
Add-Type -AssemblyName System.Windows.Forms,System.Drawing
Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
public class Probe {
[DllImport("user32.dll")] public static extern IntPtr SetThreadDpiAwarenessContext(IntPtr dpi);
[DllImport("user32.dll",CharSet=CharSet.Unicode)] public static extern IntPtr FindWindow(string c,string n);
public static IntPtr Find(string n){return FindWindow(null,n);}
[DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr h,IntPtr after,int x,int y,int w,int ht,uint flags);
[DllImport("dwmapi.dll")] static extern int DwmGetWindowAttribute(IntPtr h,int id,out int value,int size);
public static bool Presented(IntPtr h){int cloaked; return IsWindowVisible(h) && DwmGetWindowAttribute(h,14,out cloaked,4)==0 && cloaked==0;}
[DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
[DllImport("user32.dll")] public static extern bool PostMessage(IntPtr h,uint m,IntPtr w,IntPtr l);
[DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h,out Rect r);
[DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
[DllImport("user32.dll")] public static extern IntPtr GetDC(IntPtr h);
[DllImport("user32.dll")] public static extern int ReleaseDC(IntPtr h,IntPtr d);
[DllImport("gdi32.dll")] public static extern int GetPixel(IntPtr d,int x,int y);
public struct Rect {public int l,t,r,b;}
public static int Color(int x,int y) {var d=GetDC(IntPtr.Zero);try{return GetPixel(d,x,y);}finally{ReleaseDC(IntPtr.Zero,d);}}
public static void Msg(IntPtr h,int m,int w,int l){PostMessage(h,(uint)m,(IntPtr)w,(IntPtr)l);}
[DllImport("user32.dll")] public static extern bool SetCursorPos(int x,int y);
[DllImport("user32.dll")] public static extern void mouse_event(uint flags,uint dx,uint dy,uint data,UIntPtr extra);
public static void Mouse(uint flags){mouse_event(flags,0,0,0,UIntPtr.Zero);}
}
'@
[void][Probe]::SetThreadDpiAwarenessContext([intptr](-4))
function Wait-Window([string[]]$titles){
 $deadline=[datetime]::UtcNow.AddSeconds(12)
 do {
   foreach($title in $titles){
     $h=[Probe]::Find($title)
     if ($h -ne 0 -and [Probe]::IsWindowVisible($h)){return $h}
   }
   [Windows.Forms.Application]::DoEvents()
   Start-Sleep -Milliseconds 50
 } while([datetime]::UtcNow -lt $deadline)
 throw "No visible window matching: $($titles -join ', ')"
}
$form=[Windows.Forms.Form]::new()
$form.FormBorderStyle='None'
$form.StartPosition='Manual'
$form.Bounds=[Windows.Forms.SystemInformation]::VirtualScreen
$form.BackColor=[Drawing.Color]::FromArgb(190,50,207)
$form.ShowInTaskbar=$false
$form.TopMost=$true
$editor=0
$hostWindow=[Probe]::Find('Simple Screen · Tray Host')
if($hostWindow -eq 0){throw 'Tray not running'}
if (@(Get-Process simple-screen).Count -ne 1){throw 'Run with Simple Screen idle in the tray'}
try{
 # Two bands distinguish the captured frame from a blank or stale surface.
 $panel=[Windows.Forms.Panel]::new()
 $panel.BackColor=[Drawing.Color]::FromArgb(20,170,107)
 $panel.SetBounds([int]($form.Width/2),0,$form.Width,$form.Height)
 $form.Controls.Add($panel)
 $form.Show();$form.Activate();$form.Refresh()
 [void][Probe]::SetWindowPos($form.Handle,[intptr](-1),0,0,0,0,0x43)
 $ready=[datetime]::UtcNow.AddSeconds(3)
 do {
   [Windows.Forms.Application]::DoEvents()
   Start-Sleep -Milliseconds 60
   $src=[Probe]::Color([int]($form.Left+$form.Width*.45),[int]($form.Top+$form.Height*.55))
 } while($src -ne 0xcf32be -and [datetime]::UtcNow -lt $ready)
 if ($src -ne 0xcf32be){throw "Fixture not visible: $src"}
 $trayAction=0x8000+71 # tray::ACTION
 $captureMode=if($Area){3}else{2}
 if($FromHome){
   $form.TopMost=$false
   [Probe]::Msg($hostWindow,$trayAction,1,0)
   $homeWindow=Wait-Window @('Simple Screen')
   Add-Type -AssemblyName UIAutomationClient,UIAutomationTypes
   $homeUI=[System.Windows.Automation.AutomationElement]::FromHandle($homeWindow)
   $buttonCondition=[System.Windows.Automation.PropertyCondition]::new(
      [System.Windows.Automation.AutomationElement]::ControlTypeProperty,[System.Windows.Automation.ControlType]::Button)
   $prefix=if($Area){'^(Выбрать область|Select area) '}else{'^(Весь экран|Full screen) '}
   $deadline=[datetime]::UtcNow.AddSeconds(5)
   do{
     $button=$homeUI.FindAll([System.Windows.Automation.TreeScope]::Descendants,$buttonCondition) |
       Where-Object {$_.Current.Name -match $prefix} | Select-Object -First 1
     if(!$button){Start-Sleep -Milliseconds 50}
   }while(!$button -and [datetime]::UtcNow -lt $deadline)
   if(!$button){throw 'Capture button not found'}
   $button.GetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern).Invoke()
 }else{
   [Probe]::Msg($hostWindow,$trayAction,$captureMode,0)
 }
 if($Area){
   # Sample a point away from the settings window throughout expansion and first paint.
   $sampleX=[int]($form.Left+$form.Width*.18)
   $sampleY=[int]($form.Top+$form.Height*.55)
   $deadline=[datetime]::UtcNow.AddSeconds(12)
   $presentedAt=$null
   do{
     [Windows.Forms.Application]::DoEvents()
     $pixel=[Probe]::Color($sampleX,$sampleY)
     if($pixel -ne 0xcf32be){throw ('Unexpected transition pixel {0:X6}' -f $pixel)}
     $sel=[Probe]::Find('Simple Screen · Выбор области')
     if($sel -eq 0){$sel=[Probe]::Find('Simple Screen · Select area')}
     if($sel -ne 0 -and [Probe]::Presented($sel) -and !$presentedAt){$presentedAt=[datetime]::UtcNow}
     if($presentedAt -and ([datetime]::UtcNow-$presentedAt).TotalMilliseconds -gt 100){break}
     Start-Sleep -Milliseconds 5
   }while([datetime]::UtcNow -lt $deadline)
   if(!$presentedAt){throw 'Selection frame was never presented'}
   $middle=[int]($form.Width/2)
   $form.Hide()
   [void][Probe]::SetForegroundWindow($sel)
   Start-Sleep -Milliseconds 650
   [void][Probe]::SetCursorPos($form.Left+$middle-300,$form.Top+100)
   [Probe]::Mouse(2)
   Start-Sleep -Milliseconds 100
   [void][Probe]::SetCursorPos($form.Left+$middle+300,$form.Top+500)
   Start-Sleep -Milliseconds 100
   [Probe]::Mouse(4)
 }
 $editor=Wait-Window @('Simple Screen · Редактор','Simple Screen · Editor')
 $form.Hide();[void][Probe]::SetForegroundWindow($editor)
 # Sample the editor itself even when Windows keeps the test console in front.
 [void][Probe]::SetWindowPos($editor,[intptr](-1),0,0,0,0,0x43)
 Start-Sleep -Milliseconds 650
 $r=[Probe+Rect]::new()
 [void][Probe]::GetWindowRect($editor,[ref]$r)
 $y=[int](($r.t+$r.b)/2+20)
 $center=[int](($r.l+$r.r)/2)
 $leftX=$center-10
 $rightX=$center+10
 if(-not $Area){
   # A spanning test form can be shorter than the virtual desktop on stacked monitors.
   Add-Type -AssemblyName UIAutomationClient,UIAutomationTypes
   $window=[System.Windows.Automation.AutomationElement]::FromHandle($editor)
   $condition=[System.Windows.Automation.PropertyCondition]::new(
      [System.Windows.Automation.AutomationElement]::ControlTypeProperty,[System.Windows.Automation.ControlType]::Image)
   $image=$window.FindFirst([System.Windows.Automation.TreeScope]::Descendants,$condition)
   $bounds=$image.Current.BoundingRectangle
   $desktop=[Windows.Forms.SystemInformation]::VirtualScreen
   $leftX=[int]($bounds.Left+$bounds.Width*($form.Left+$form.Width*.45-$desktop.Left)/$desktop.Width)
   $rightX=[int]($bounds.Left+$bounds.Width*($form.Left+$form.Width*.55-$desktop.Left)/$desktop.Width)
   $y=[int]($bounds.Top+$bounds.Height*($form.Top+$form.Height*.55-$desktop.Top)/$desktop.Height)
 }
 $deadline=[datetime]::UtcNow.AddSeconds(3)
 do {
   $left=[Probe]::Color($leftX,$y)
   $right=[Probe]::Color($rightX,$y)
   if($left -eq $src -and $right -eq 0x6baa14){return}
   Start-Sleep -Milliseconds 80
 } while([datetime]::UtcNow -lt $deadline)
 throw ('Visible canvas pixels {0:X6}, {1:X6}. Expected CF32BE, 6BAA14.' -f $left,$right)
}finally{
 $form.Dispose()
 if($editor -ne 0){[Probe]::Msg($editor,16,0,0)}
}
