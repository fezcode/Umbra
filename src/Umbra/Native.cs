using System.Runtime.InteropServices;

namespace Umbra;

static class Native
{
    public const int WM_KEYDOWN = 0x100, WM_KEYUP = 0x101, WM_SYSKEYDOWN = 0x104, WM_SYSKEYUP = 0x105;
    public const int WM_LBUTTONDOWN = 0x201, WM_RBUTTONDOWN = 0x204, WM_MBUTTONDOWN = 0x207, WM_XBUTTONDOWN = 0x20B;
    public const int WM_MOUSEWHEEL = 0x20A, WM_MOUSEHWHEEL = 0x20E;
    public const int WM_SYSCOMMAND = 0x112, WM_HOTKEY = 0x312;
    public const int SC_MONITORPOWER = 0xF170;
    public const uint ES_CONTINUOUS = 0x80000000, ES_SYSTEM_REQUIRED = 1, ES_DISPLAY_REQUIRED = 2;
    public const uint MOD_NOREPEAT = 0x4000;

    public const uint EVENT_OBJECT_REORDER = 0x8004;
    public delegate void WinEventProc(IntPtr hook, uint evt, IntPtr hWnd, int idObject, int idChild, uint thread, uint time);

    [DllImport("user32.dll")] public static extern IntPtr SetWinEventHook(uint evtMin, uint evtMax, IntPtr module, WinEventProc proc, uint pid, uint thread, uint flags);
    [DllImport("user32.dll")] public static extern bool UnhookWinEvent(IntPtr hook);
    [DllImport("user32.dll")] static extern IntPtr GetWindow(IntPtr hWnd, uint cmd);
    [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr hWnd);
    [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr hWnd, out RECT rect);
    [DllImport("user32.dll")] static extern bool SetWindowPos(IntPtr hWnd, IntPtr after, int x, int y, int cx, int cy, uint flags);

    [StructLayout(LayoutKind.Sequential)]
    struct RECT { public int Left, Top, Right, Bottom; }

    /// <summary>True when a visible window that isn't one of <paramref name="ours"/> sits above <paramref name="hWnd"/> and overlaps <paramref name="area"/>.</summary>
    public static bool IsCoveredByOthers(IntPtr hWnd, Rectangle area, ICollection<IntPtr> ours)
    {
        for (var h = GetWindow(hWnd, 3 /* GW_HWNDPREV */); h != IntPtr.Zero; h = GetWindow(h, 3))
        {
            if (ours.Contains(h) || !IsWindowVisible(h) || !GetWindowRect(h, out var r)) continue;
            if (r.Right > r.Left && r.Bottom > r.Top && Rectangle.FromLTRB(r.Left, r.Top, r.Right, r.Bottom).IntersectsWith(area)) return true;
        }
        return false;
    }

    /// <summary>Moves the window to the front of the always-on-top group without activating, moving or resizing it.</summary>
    public static void BringToTop(IntPtr hWnd) =>
        SetWindowPos(hWnd, new IntPtr(-1), 0, 0, 0, 0, 0x0001 | 0x0002 | 0x0010 | 0x0200);

    [DllImport("user32.dll")] public static extern bool LockWorkStation();
    [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr hWnd, int msg, IntPtr wParam, IntPtr lParam);
    [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
    [DllImport("user32.dll")] public static extern bool RegisterHotKey(IntPtr hWnd, int id, uint modifiers, uint vk);
    [DllImport("user32.dll")] public static extern bool UnregisterHotKey(IntPtr hWnd, int id);
    [DllImport("kernel32.dll")] public static extern uint SetThreadExecutionState(uint flags);
    [DllImport("kernel32.dll")] public static extern bool AttachConsole(int processId);
    [DllImport("shell32.dll")] static extern int SHQueryUserNotificationState(out int state);
    [DllImport("user32.dll")] static extern bool GetLastInputInfo(ref LASTINPUTINFO info);

    [StructLayout(LayoutKind.Sequential)]
    struct LASTINPUTINFO { public uint cbSize; public uint dwTime; }

    /// <summary>Milliseconds since the last keyboard or mouse input anywhere in the session.</summary>
    public static long IdleMs()
    {
        var info = new LASTINPUTINFO { cbSize = (uint)Marshal.SizeOf<LASTINPUTINFO>() };
        return GetLastInputInfo(ref info) ? unchecked((uint)Environment.TickCount - info.dwTime) : 0;
    }

    /// <summary>True while a full-screen app, D3D full-screen game or presentation is in front.</summary>
    public static bool FullscreenAppRunning() =>
        SHQueryUserNotificationState(out int state) == 0 && state is 2 or 3 or 4;
}
