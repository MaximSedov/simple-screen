# Interactive Windows smoke test. Start Simple Screen in the tray before running.
# Use -Area to exercise rectangular capture. The fixture never saves a screenshot.
param([switch]$Area)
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
public static int XY(int x,int y){return (x & 65535) | (y<<16);}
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
 [Probe]::Msg($hostWindow,$trayAction,$captureMode,0)
 if($Area){
   $sel=Wait-Window @('Simple Screen · Выбор области','Simple Screen · Select area')
   $middle=[int]($form.Width/2)
   $start=[Probe]::XY($middle-300,100)
   $end=[Probe]::XY($middle+300,500)
   [Probe]::Msg($sel,0x0201,1,$start) # WM_LBUTTONDOWN
   [Probe]::Msg($sel,0x0200,1,$end)   # WM_MOUSEMOVE
   [Probe]::Msg($sel,0x0202,0,$end)   # WM_LBUTTONUP
 }
 $editor=Wait-Window @('Simple Screen · Редактор','Simple Screen · Editor')
 $form.Hide();[void][Probe]::SetForegroundWindow($editor)
 Start-Sleep -Milliseconds 650
 $r=[Probe+Rect]::new()
 [void][Probe]::GetWindowRect($editor,[ref]$r)
 $y=[int](($r.t+$r.b)/2+20)
 $center=[int](($r.l+$r.r)/2)
 $deadline=[datetime]::UtcNow.AddSeconds(3)
 do {
   $left=[Probe]::Color($center-10,$y)
   $right=[Probe]::Color($center+10,$y)
   if($left -eq $src -and $right -eq 0x6baa14){return}
   Start-Sleep -Milliseconds 80
 } while([datetime]::UtcNow -lt $deadline)
 throw ('Visible canvas pixels {0:X6}, {1:X6}. Expected CF32BE, 6BAA14.' -f $left,$right)
}finally{
 $form.Dispose()
 if($editor -ne 0){[Probe]::Msg($editor,16,0,0)}
}
