# Window-only capture and input for test runs: PrintWindow on one process's top-level window
# (never the screen), optional resize first, and posted mouse/key messages to that window only.
#   -ProcessId <id> -Out <png> [-Width 1280 -Height 800]   capture (resizes first when given)
#   -ProcessId <id> -Click x,y [-Double]                  left click at client pixel x,y
#   -ProcessId <id> -Move x,y                             pointer move (hover)
#   -ProcessId <id> -Key <virtual-key code> [-Ctrl]       key press
#   -ProcessId <id> -Wheel x,y,delta                      mouse wheel at client pixel x,y
param(
    [Parameter(Mandatory)][int]$ProcessId,
    [string]$Out,
    [int]$Width,
    [int]$Height,
    [int[]]$Click,
    [int[]]$Move,
    [int[]]$Wheel,
    [switch]$Double,
    [int]$Key,
    [switch]$Ctrl,
    [string]$Text,
    [switch]$Restore
)
$ErrorActionPreference = 'Stop'
Add-Type -ReferencedAssemblies System.Drawing -TypeDefinition @'
using System;
using System.Drawing;
using System.Drawing.Imaging;
using System.Runtime.InteropServices;
public static class Win {
    delegate bool EnumProc(IntPtr h, IntPtr l);
    [DllImport("user32")] static extern bool EnumWindows(EnumProc f, IntPtr l);
    [DllImport("user32")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
    [DllImport("user32")] static extern bool IsWindowVisible(IntPtr h);
    [DllImport("user32")] static extern bool IsIconic(IntPtr h);
    [DllImport("user32")] public static extern bool ShowWindow(IntPtr h, int cmd);
    [DllImport("user32")] static extern bool GetWindowRect(IntPtr h, out RECT r);
    [DllImport("user32")] static extern bool GetClientRect(IntPtr h, out RECT r);
    [DllImport("user32")] static extern bool PrintWindow(IntPtr h, IntPtr dc, uint flags);
    [DllImport("user32")] static extern bool SetWindowPos(IntPtr h, IntPtr after, int x, int y, int w, int hgt, uint flags);
    [DllImport("user32")] static extern bool PostMessage(IntPtr h, uint msg, IntPtr w, IntPtr l);
    [DllImport("user32", CharSet = CharSet.Unicode)] static extern int GetClassName(IntPtr h, System.Text.StringBuilder s, int n);
    [DllImport("user32")] public static extern bool SetProcessDpiAwarenessContext(IntPtr ctx);
    [StructLayout(LayoutKind.Sequential)] public struct RECT { public int L, T, R, B; }
    public static bool Iconic(IntPtr h) { return IsIconic(h); }
    public static IntPtr Find(uint pid) { return Find(pid, false); }
    public static IntPtr Find(uint pid, bool withIconic) {
        IntPtr found = IntPtr.Zero; int best = 0;
        EnumWindows((h, l) => {
            uint p; GetWindowThreadProcessId(h, out p);
            if (p != pid || !IsWindowVisible(h) || (IsIconic(h) && !withIconic)) return true;
            var sb = new System.Text.StringBuilder(256); GetClassName(h, sb, 256);
            if (sb.ToString().Contains("Tray")) return true;
            RECT r; GetWindowRect(h, out r);
            if (IsIconic(h)) { found = h; best = int.MaxValue; return true; }
            int area = (r.R - r.L) * (r.B - r.T);
            if (area > best) { best = area; found = h; }
            return true;
        }, IntPtr.Zero);
        return found;
    }
    public static void Resize(IntPtr h, int w, int hgt) { SetWindowPos(h, IntPtr.Zero, 40, 40, w, hgt, 0x0014); }
    public static void Capture(IntPtr h, string path) {
        RECT r; GetClientRect(h, out r);
        using (var bmp = new Bitmap(r.R - r.L, r.B - r.T, PixelFormat.Format32bppArgb))
        using (var g = Graphics.FromImage(bmp)) {
            IntPtr dc = g.GetHdc();
            PrintWindow(h, dc, 3);
            g.ReleaseHdc(dc);
            bmp.Save(path, ImageFormat.Png);
        }
    }
    static IntPtr Xy(int x, int y) { return (IntPtr)((y << 16) | (x & 0xFFFF)); }
    public static void Move(IntPtr h, int x, int y) { PostMessage(h, 0x0200, IntPtr.Zero, Xy(x, y)); }
    public static void Click(IntPtr h, int x, int y, bool dbl) {
        Move(h, x, y);
        PostMessage(h, 0x0201, (IntPtr)1, Xy(x, y));
        PostMessage(h, 0x0202, IntPtr.Zero, Xy(x, y));
        if (dbl) { PostMessage(h, 0x0203, (IntPtr)1, Xy(x, y)); PostMessage(h, 0x0202, IntPtr.Zero, Xy(x, y)); }
    }
    public static void Wheel(IntPtr h, int x, int y, int delta) {
        RECT r; GetWindowRect(h, out r);
        PostMessage(h, 0x020A, (IntPtr)(delta << 16), Xy(r.L + x, r.T + y));
    }
    public static void Key(IntPtr h, int vk, bool ctrl) {
        if (ctrl) PostMessage(h, 0x0100, (IntPtr)0x11, (IntPtr)1);
        PostMessage(h, 0x0100, (IntPtr)vk, (IntPtr)1);
        PostMessage(h, 0x0101, (IntPtr)vk, unchecked((IntPtr)0xC0000001));
        if (ctrl) PostMessage(h, 0x0101, (IntPtr)0x11, unchecked((IntPtr)0xC0000001));
    }
    public static void Type(IntPtr h, string s) { foreach (char c in s) PostMessage(h, 0x0102, (IntPtr)c, (IntPtr)1); }
}
'@
# Physical pixels: without this, sizes and captures are scaled by the display's DPI virtualization.
[Win]::SetProcessDpiAwarenessContext([IntPtr]-4) | Out-Null
if ($Restore) {
    $m = [Win]::Find([uint32]$ProcessId, $true)
    if ([Win]::Iconic($m)) { 'was minimized'; [Win]::ShowWindow($m, 9) | Out-Null; Start-Sleep -Milliseconds 500 }
}
$h = [Win]::Find([uint32]$ProcessId)
if ($h -eq [IntPtr]::Zero) { throw "no visible window for process $ProcessId" }
if ($Width -and $Height) { [Win]::Resize($h, $Width, $Height); Start-Sleep -Milliseconds 600 }
if ($Move) { [Win]::Move($h, $Move[0], $Move[1]) }
if ($Click) { [Win]::Click($h, $Click[0], $Click[1], [bool]$Double) }
if ($Wheel) { [Win]::Wheel($h, $Wheel[0], $Wheel[1], $Wheel[2]) }
if ($Key) { [Win]::Key($h, $Key, [bool]$Ctrl) }
if ($Text) { [Win]::Type($h, $Text) }
if ($Out) {
    $path = if ([IO.Path]::IsPathRooted($Out)) { $Out } else { Join-Path (Get-Location) $Out }
    [Win]::Capture($h, $path)
    "saved $path"
}
