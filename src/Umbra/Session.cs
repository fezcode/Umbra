using System.Diagnostics;

namespace Umbra;

/// <summary>A borderless window that covers one monitor and paints its scene.</summary>
sealed class CoverForm : Form
{
    readonly ProtectSession _session;
    public SceneKind Configured { get; }
    public SceneKind Showing;
    public int Seed { get; }
    public long LastPaintMs;

    public CoverForm(ProtectSession session, Rectangle bounds, SceneKind scene, int seed, bool topMost)
    {
        _session = session;
        Configured = Showing = scene;
        Seed = seed;
        AutoScaleMode = AutoScaleMode.None;
        FormBorderStyle = FormBorderStyle.None;
        StartPosition = FormStartPosition.Manual;
        Bounds = bounds;
        ShowInTaskbar = false;
        TopMost = topMost;
        BackColor = Color.Black;
        DoubleBuffered = true;
        Text = "Umbra";
    }

    protected override CreateParams CreateParams
    {
        get { var cp = base.CreateParams; cp.ExStyle |= 0x80; return cp; } // WS_EX_TOOLWINDOW: stay out of Alt+Tab
    }

    protected override void OnPaintBackground(PaintEventArgs e) { }

    protected override void OnPaint(PaintEventArgs e) =>
        SceneRenderer.Draw(e.Graphics, ClientSize, Showing, _session.Settings, _session.Seconds, Seed, DateTime.Now);
}

/// <summary>One stretch of protection: covers the monitors, watches for wake input, then cleans up.</summary>
sealed class ProtectSession : IMessageFilter
{
    public Settings Settings { get; }
    public double Seconds => _clock.Elapsed.TotalSeconds;
    public event Action? Ended;

    readonly Stopwatch _clock = new();
    readonly System.Windows.Forms.Timer _timer = new() { Interval = 15 };
    readonly List<CoverForm> _forms = [];
    readonly WakeDetector _wake;
    string _layout = "";
    long _lastSlowCheckMs, _lastRaiseMs = -1000;
    long? _closingSince;
    bool _displayOffSent, _cursorHidden, _finished;
    Native.WinEventProc? _reorderProc; // kept in a field so the hook's callback isn't collected
    IntPtr _reorderHook;

    public ProtectSession(Settings settings)
    {
        Settings = settings;
        _wake = new WakeDetector(settings);
        _timer.Tick += (_, _) => Tick();
    }

    public void Start()
    {
        _clock.Start();
        BuildForms();
        Application.AddMessageFilter(this);
        if (Settings.HideCursor) { Cursor.Hide(); _cursorHidden = true; }
        if (Settings.KeepAwake != KeepAwakeMode.Off)
            Native.SetThreadExecutionState(Native.ES_CONTINUOUS | Native.ES_SYSTEM_REQUIRED |
                (Settings.KeepAwake == KeepAwakeMode.SystemAndDisplay ? Native.ES_DISPLAY_REQUIRED : 0));
        if (Settings.TopMost)
        {
            // Other always-on-top windows (docks, desktop pets, overlays) raise themselves now and then.
            // The hook lets us answer at once; the timer tick is the backstop.
            _reorderProc = (_, _, _, _, _, _, _) => StayOnTop(fromHook: true);
            _reorderHook = Native.SetWinEventHook(Native.EVENT_OBJECT_REORDER, Native.EVENT_OBJECT_REORDER,
                IntPtr.Zero, _reorderProc, 0, 0, 0 /* out of context: delivered on this thread's message loop */);
        }
        _timer.Start();
    }

    /// <summary>Puts any cover that another window has climbed above back in front.</summary>
    void StayOnTop(bool fromHook = false)
    {
        if (_finished || !Settings.TopMost || _forms.Count == 0) return;
        // Raising a window fires the very event the hook listens for. If something we can't get above
        // (a system overlay) is in the way, that would loop, so the hook path is rate-limited.
        long ms = _clock.ElapsedMilliseconds;
        if (fromHook && ms - _lastRaiseMs < 10) return;
        var ours = _forms.Select(f => f.Handle).ToHashSet();
        foreach (var f in _forms)
            if (Native.IsCoveredByOthers(f.Handle, f.Bounds, ours)) { _lastRaiseMs = ms; Native.BringToTop(f.Handle); }
    }

    static string LayoutOf(Screen[] screens) => string.Join("|", screens.Select(s => s.Bounds.ToString()));

    void BuildForms()
    {
        foreach (var f in _forms) { f.Close(); f.Dispose(); }
        _forms.Clear();

        var screens = Screen.AllScreens;
        _layout = LayoutOf(screens);
        var overrides = MonitorSpec.SceneOverrides(Settings.MonitorScenes);
        double opacity = CurrentOpacity();

        foreach (int i in MonitorSpec.Pick(Settings.Monitors, screens.Length, Array.FindIndex(screens, s => s.Primary)))
        {
            var scene = overrides.TryGetValue(i + 1, out var o) ? o : Settings.Scene;
            var form = new CoverForm(this, screens[i].Bounds, scene, i + 1, Settings.TopMost) { Opacity = opacity };
            form.Show();
            form.Bounds = screens[i].Bounds; // re-assert after show: mixed-DPI setups can nudge the first placement
            _forms.Add(form);
        }
        if (_forms.Count > 0) _forms[0].Activate();
    }

    double CurrentOpacity()
    {
        long ms = _clock.ElapsedMilliseconds;
        if (_closingSince is long c)
            return Settings.FadeOutMs <= 0 ? 0 : Math.Clamp(1 - (ms - c) / (double)Settings.FadeOutMs, 0, 1);
        return Settings.FadeInMs <= 0 ? 1 : Math.Clamp(ms / (double)Settings.FadeInMs, 0, 1);
    }

    void Tick()
    {
        if (_finished) return;
        long ms = _clock.ElapsedMilliseconds;

        double opacity = CurrentOpacity();
        foreach (var f in _forms) if (Math.Abs(f.Opacity - opacity) > 0.001) f.Opacity = opacity;
        if (_closingSince is not null) { if (opacity <= 0) Finish(); return; }

        if (_wake.OnMouse(Cursor.Position, ms) || _wake.OnTick(ms)) { BeginWake(); return; }
        StayOnTop();

        if (!_displayOffSent && Settings.DisplayOffAfterMinutes > 0 && _forms.Count > 0 &&
            ms >= Settings.DisplayOffAfterMinutes * 60_000L)
        {
            _displayOffSent = true;
            Native.PostMessage(_forms[0].Handle, Native.WM_SYSCOMMAND, Native.SC_MONITORPOWER, 2);
        }

        if (ms - _lastSlowCheckMs >= 1000)
        {
            _lastSlowCheckMs = ms;
            if (LayoutOf(Screen.AllScreens) != _layout) BuildForms(); // a monitor was plugged in, removed or resized
            if (Settings.ReclaimFocus && _forms.Count > 0 && !_forms.Any(f => f.Handle == Native.GetForegroundWindow()))
                _forms[0].Activate();
        }

        foreach (var f in _forms)
        {
            var scene = Planner.Effective(f.Configured, ms / 60_000.0, Settings.BlackAfterMinutes);
            int interval = Planner.FrameIntervalMs(scene, Settings.Drift, Settings.FrameRate);
            if (scene != f.Showing || (interval > 0 && ms - f.LastPaintMs >= interval))
            {
                f.Showing = scene;
                f.LastPaintMs = ms;
                f.Invalidate();
            }
        }
    }

    public bool PreFilterMessage(ref Message m)
    {
        if (_finished) return false;
        long ms = _clock.ElapsedMilliseconds;
        switch (m.Msg)
        {
            case Native.WM_KEYDOWN or Native.WM_SYSKEYDOWN:
                if (_wake.OnKeyDown(((Keys)(int)m.WParam).ToString(), ms)) BeginWake();
                return true; // swallowed, so Alt+F4 and friends can't bypass the wake rules
            case Native.WM_KEYUP or Native.WM_SYSKEYUP:
                _wake.OnKeyUp();
                return true;
            case Native.WM_LBUTTONDOWN or Native.WM_RBUTTONDOWN or Native.WM_MBUTTONDOWN or Native.WM_XBUTTONDOWN
                or Native.WM_MOUSEWHEEL or Native.WM_MOUSEHWHEEL:
                if (_wake.OnClick(ms)) BeginWake();
                return true;
        }
        return false;
    }

    void BeginWake()
    {
        if (_closingSince is not null) return;
        _closingSince = _clock.ElapsedMilliseconds;
        if (Settings.FadeOutMs <= 0) Finish();
    }

    /// <summary>Ends protection immediately, skipping the fade.</summary>
    public void Finish()
    {
        if (_finished) return;
        _finished = true;
        _timer.Stop();
        _timer.Dispose();
        Application.RemoveMessageFilter(this);
        if (_reorderHook != IntPtr.Zero) Native.UnhookWinEvent(_reorderHook);
        foreach (var f in _forms) { f.Close(); f.Dispose(); }
        _forms.Clear();
        if (_cursorHidden) Cursor.Show();
        if (Settings.KeepAwake != KeepAwakeMode.Off) Native.SetThreadExecutionState(Native.ES_CONTINUOUS);
        if (Settings.LockOnWake) Native.LockWorkStation();
        Ended?.Invoke();
    }
}
