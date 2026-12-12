using System.Diagnostics;
using Microsoft.Win32;

namespace Umbra;

/// <summary>Runs one protection session, then exits. This is what a plain launch does.</summary>
sealed class OneShotContext : ApplicationContext
{
    public OneShotContext(Settings settings)
    {
        var session = new ProtectSession(settings);
        session.Ended += ExitThread;
        session.Start();
    }
}

/// <summary>Hidden window that receives the global hotkey and marshals cross-thread calls.</summary>
sealed class HotkeyHost : Control
{
    public event Action? Pressed;
    bool _registered;

    public HotkeyHost() => _ = Handle;

    /// <summary>Registers the hotkey; returns false if the text is invalid or another app owns the combination.</summary>
    public bool Register(string spec)
    {
        if (_registered) { Native.UnregisterHotKey(Handle, 1); _registered = false; }
        if (!HotkeySpec.TryParse(spec, out uint mods, out Keys key)) return string.IsNullOrWhiteSpace(spec);
        return _registered = Native.RegisterHotKey(Handle, 1, mods | Native.MOD_NOREPEAT, (uint)key);
    }

    protected override void WndProc(ref Message m)
    {
        if (m.Msg == Native.WM_HOTKEY) Pressed?.Invoke();
        base.WndProc(ref m);
    }

    protected override void Dispose(bool disposing)
    {
        if (_registered) Native.UnregisterHotKey(Handle, 1);
        base.Dispose(disposing);
    }
}

/// <summary>Resident mode: tray icon, hotkey, idle auto-start, and a signal other launches use to trigger protection.</summary>
sealed class TrayContext : ApplicationContext
{
    public const string SignalName = @"Local\Umbra.ProtectNow";

    readonly string _path;
    readonly NotifyIcon _icon;
    readonly HotkeyHost _host = new();
    readonly System.Windows.Forms.Timer _idle = new() { Interval = 1000 };
    readonly EventWaitHandle _signal;
    readonly RegisteredWaitHandle _signalWait;
    Settings _settings;
    ProtectSession? _session;
    SettingsForm? _settingsForm;
    bool _idleArmed = true;

    public TrayContext(Settings settings, string path)
    {
        _settings = settings;
        _path = path;

        _icon = new NotifyIcon { Icon = AppIcon.Create(), Text = "Umbra", Visible = true };
        _icon.DoubleClick += (_, _) => Protect();
        BuildMenu();

        _host.Pressed += Protect;
        ApplyHotkey();

        _idle.Tick += (_, _) => CheckIdle();
        _idle.Start();

        _signal = new EventWaitHandle(false, EventResetMode.AutoReset, SignalName);
        _signalWait = ThreadPool.RegisterWaitForSingleObject(_signal,
            (_, _) => { try { _host.BeginInvoke(Protect); } catch (InvalidOperationException) { } }, null, -1, false);
    }

    void BuildMenu()
    {
        var menu = new ContextMenuStrip();
        menu.Items.Add("Protect now", null, (_, _) => Protect());
        var scenes = new ToolStripMenuItem("Scene");
        foreach (var kind in Enum.GetValues<SceneKind>())
            scenes.DropDownItems.Add(new ToolStripMenuItem(kind.ToString(), null, (_, _) =>
            {
                _settings.Scene = kind;
                _settings.Save(_path);
                _host.BeginInvoke(BuildMenu); // rebuild after this click finishes, not while the menu is handling it
            }) { Checked = _settings.Scene == kind });
        menu.Items.Add(scenes);
        menu.Items.Add(new ToolStripSeparator());
        menu.Items.Add("Settings…", null, (_, _) => ShowSettings());
        menu.Items.Add("Open settings file", null, (_, _) =>
            Process.Start(new ProcessStartInfo(_path) { UseShellExecute = true }));
        menu.Items.Add(new ToolStripSeparator());
        menu.Items.Add("Exit", null, (_, _) => ExitThread());
        _icon.ContextMenuStrip?.Dispose();
        _icon.ContextMenuStrip = menu;
    }

    void ApplyHotkey()
    {
        if (!_host.Register(_settings.Hotkey))
            _icon.ShowBalloonTip(5000, "Umbra", $"Hotkey '{_settings.Hotkey}' is invalid or already in use.", ToolTipIcon.Warning);
    }

    void Protect()
    {
        if (_session is not null) return;
        _session = new ProtectSession(_settings.Clone());
        _session.Ended += () => _session = null;
        _session.Start();
    }

    void CheckIdle()
    {
        long idleMs = Native.IdleMs();
        long limit = _settings.IdleStartMinutes * 60_000L;
        if (idleMs < limit) { _idleArmed = true; return; }       // re-arm once the user is active again
        if (limit <= 0 || !_idleArmed || _session is not null) return;
        if (_settings.SkipIdleWhenFullscreen && Native.FullscreenAppRunning()) return;
        _idleArmed = false;
        Protect();
    }

    void ShowSettings()
    {
        if (_settingsForm is not null) { _settingsForm.Activate(); return; }
        _settingsForm = new SettingsForm(_path);
        _settingsForm.Saved += s => { _settings = s; ApplyHotkey(); BuildMenu(); };
        _settingsForm.FormClosed += (_, _) => _settingsForm = null;
        _settingsForm.Show();
    }

    protected override void ExitThreadCore()
    {
        _session?.Finish();
        _signalWait.Unregister(null);
        _signal.Dispose();
        _idle.Dispose();
        _host.Dispose();
        _icon.Visible = false;
        _icon.Dispose();
        base.ExitThreadCore();
    }
}

static class AppIcon
{
    /// <summary>A crescent on black, drawn at runtime so the app ships without an icon file.</summary>
    public static Icon Create()
    {
        using var bmp = new Bitmap(32, 32);
        using (var g = Graphics.FromImage(bmp))
        {
            g.SmoothingMode = System.Drawing.Drawing2D.SmoothingMode.AntiAlias;
            g.Clear(Color.Transparent);
            using var disc = new SolidBrush(Color.FromArgb(20, 22, 28));
            using var moon = new SolidBrush(Color.FromArgb(150, 185, 255));
            g.FillEllipse(disc, 1, 1, 30, 30);
            g.FillEllipse(moon, 7, 6, 20, 20);
            g.FillEllipse(disc, 13, 3, 18, 18);
        }
        return Icon.FromHandle(bmp.GetHicon());
    }
}

static class Autostart
{
    const string RunKey = @"Software\Microsoft\Windows\CurrentVersion\Run";

    public static void Apply(bool enabled)
    {
        using var key = Registry.CurrentUser.CreateSubKey(RunKey);
        if (enabled) key.SetValue("Umbra", $"\"{Environment.ProcessPath}\" --tray");
        else key.DeleteValue("Umbra", false);
    }
}
