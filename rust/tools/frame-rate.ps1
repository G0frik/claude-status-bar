<#
.SYNOPSIS
  Counts how often the running widget's icon changes on screen, so two builds can be shown to
  animate at the same rate. Only meaningful while a session is working.
#>
param([int]$Seconds = 15)
$ErrorActionPreference = "Stop"
Add-Type -ReferencedAssemblies System.Drawing -TypeDefinition @'
using System; using System.Drawing; using System.Runtime.InteropServices; using System.Threading;
public static class Frames {
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern IntPtr FindWindow(string c, string t);
    [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr h, out RECT r);
    [DllImport("winmm.dll")] static extern uint timeBeginPeriod(uint ms);
    [DllImport("winmm.dll")] static extern uint timeEndPeriod(uint ms);
    public struct RECT { public int L, T, R, B; }
    // The icon's place depends on the pill's width, so watch the window's left part up to the label.
    public static string Count(int seconds, int fromRight) {
        IntPtr h = FindWindow(null, "Claude Status Bar"); RECT r;
        if (h == IntPtr.Zero || !GetWindowRect(h, out r)) return "no widget window";
        int changes = 0, looks = 0; long last = 0;
        using (var bmp = new Bitmap(18, 18)) using (var g = Graphics.FromImage(bmp)) {
            timeBeginPeriod(1);
            var t = System.Diagnostics.Stopwatch.StartNew();
            while (t.Elapsed.TotalSeconds < seconds) {
                g.CopyFromScreen(r.R - fromRight, (r.T + r.B) / 2 - 9, 0, 0, bmp.Size);
                long hash = 17;
                for (int y = 0; y < 18; y++) for (int x = 0; x < 18; x++) hash = hash * 31 + bmp.GetPixel(x, y).ToArgb();
                if (looks++ > 0 && hash != last) changes++;
                last = hash; Thread.Sleep(5);
            }
            timeEndPeriod(1);
            return String.Format("{0:F2} changes/s ({1} looks/s)", changes / t.Elapsed.TotalSeconds, (int)(looks / t.Elapsed.TotalSeconds));
        }
    }
}
'@
# Pill width less border and padding (10), with the usage bars (17) or without them.
foreach ($pill in 247, 230) { "pill $pill`: " + [Frames]::Count($Seconds, $pill - 10) }
