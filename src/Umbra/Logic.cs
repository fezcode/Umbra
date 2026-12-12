namespace Umbra;

/// <summary>Decides when input should end protection. Pure: feed it events and a millisecond clock.</summary>
public sealed class WakeDetector(Settings s)
{
    const int StillResetMs = 1000;

    Point? _origin;
    Point _last;
    long _lastMoveMs;
    long? _holdStart;

    bool InGrace(long ms) => ms < s.StartGraceMs;

    /// <summary>Feed the current pointer position. True when it travelled far enough in one motion.</summary>
    public bool OnMouse(Point p, long ms)
    {
        if (!s.WakeOnMouseMove || InGrace(ms)) return false;
        if (_origin is null) { _origin = _last = p; _lastMoveMs = ms; return false; }
        if (p != _last) { _last = p; _lastMoveMs = ms; }
        else if (ms - _lastMoveMs >= StillResetMs) _origin = p; // a rest ends the motion, so small bumps never add up

        double dx = p.X - _origin.Value.X, dy = p.Y - _origin.Value.Y;
        return Math.Sqrt(dx * dx + dy * dy) >= s.MouseMoveThresholdPx;
    }

    public bool OnKeyDown(string keyName, long ms)
    {
        if (!s.WakeOnKey || InGrace(ms)) return false;
        if (!s.WakeKey.Equals("Any", StringComparison.OrdinalIgnoreCase) &&
            !s.WakeKey.Equals(keyName, StringComparison.OrdinalIgnoreCase)) return false;
        if (s.WakeHoldMs <= 0) return true;
        _holdStart ??= ms;
        return ms - _holdStart >= s.WakeHoldMs;
    }

    public void OnKeyUp() => _holdStart = null;

    public bool OnClick(long ms) => s.WakeOnMouseClick && !InGrace(ms);

    /// <summary>Call regularly so a held key wakes even without auto-repeat events.</summary>
    public bool OnTick(long ms) => _holdStart is long start && ms - start >= s.WakeHoldMs;
}

public static class Planner
{
    /// <summary>The scene actually shown after <paramref name="elapsedMinutes"/> of protection.</summary>
    public static SceneKind Effective(SceneKind configured, double elapsedMinutes, int blackAfterMinutes) =>
        blackAfterMinutes > 0 && elapsedMinutes >= blackAfterMinutes ? SceneKind.Black : configured;

    /// <summary>Milliseconds between repaints; 0 means the scene never needs repainting.</summary>
    public static int FrameIntervalMs(SceneKind scene, DriftMode drift, int fps) => scene switch
    {
        SceneKind.Black => 0,
        SceneKind.Stars or SceneKind.Wash => 1000 / Math.Max(1, fps),
        _ => drift == DriftMode.Glide ? 1000 / Math.Max(1, fps) : 1000,
    };
}

public static class MonitorSpec
{
    /// <summary>Zero-based monitor indices to cover. Falls back to all monitors if the spec selects none.</summary>
    public static List<int> Pick(string spec, int count, int primaryIndex)
    {
        var all = Enumerable.Range(0, count).ToList();
        spec = (spec ?? "").Trim();
        if (spec.Length == 0 || spec.Equals("all", StringComparison.OrdinalIgnoreCase)) return all;
        if (spec.Equals("primary", StringComparison.OrdinalIgnoreCase))
            return primaryIndex >= 0 && primaryIndex < count ? [primaryIndex] : all;

        var picked = spec.Split([',', ';', ' '], StringSplitOptions.RemoveEmptyEntries)
            .Select(t => int.TryParse(t, out var n) ? n - 1 : -1)
            .Where(i => i >= 0 && i < count).Distinct().OrderBy(i => i).ToList();
        return picked.Count > 0 ? picked : all;
    }

    /// <summary>Parses "2=Clock;3=Stars" into monitor number (1-based) → scene. Bad entries are skipped.</summary>
    public static Dictionary<int, SceneKind> SceneOverrides(string spec)
    {
        var map = new Dictionary<int, SceneKind>();
        foreach (var part in (spec ?? "").Split([';', ','], StringSplitOptions.RemoveEmptyEntries))
        {
            var kv = part.Split('=', 2);
            if (kv.Length == 2 && int.TryParse(kv[0].Trim(), out var n) &&
                Enum.TryParse<SceneKind>(kv[1].Trim(), true, out var scene) && Enum.IsDefined(scene))
                map[n] = scene;
        }
        return map;
    }
}

public static class Drift
{
    /// <summary>Deterministic value in [0,1) from three integers.</summary>
    public static double Hash01(int a, long b, int c)
    {
        unchecked
        {
            ulong x = (ulong)a * 0x9E3779B97F4A7C15UL ^ (ulong)b * 0xC2B2AE3D27D4EB4FUL ^ (ulong)c * 0x165667B19E3779F9UL;
            x ^= x >> 33; x *= 0xFF51AFD7ED558CCDUL;
            x ^= x >> 33; x *= 0xC4CEB9FE1A85EC53UL;
            x ^= x >> 33;
            return (x >> 11) / (double)(1UL << 53);
        }
    }

    static double Triangle(double u) { u %= 2; return u <= 1 ? u : 2 - u; }

    /// <summary>Top-left position of drifting content inside the free space left around it.</summary>
    public static Point Position(DriftMode mode, double t, double intervalSeconds, int seed, int freeW, int freeH)
    {
        freeW = Math.Max(0, freeW); freeH = Math.Max(0, freeH);
        intervalSeconds = Math.Max(0.001, intervalSeconds);
        if (mode == DriftMode.Jump)
        {
            long step = (long)Math.Floor(t / intervalSeconds);
            return new Point((int)(Hash01(seed, step, 1) * freeW), (int)(Hash01(seed, step, 2) * freeH));
        }
        // Two different sweep periods so the path covers the whole area instead of retracing one diagonal.
        double ox = Hash01(seed, 0, 3) * 2, oy = Hash01(seed, 0, 4) * 2;
        return new Point(
            (int)(Triangle(t / intervalSeconds + ox) * freeW),
            (int)(Triangle(t / (intervalSeconds * 0.73) + oy) * freeH));
    }
}

public static class HotkeySpec
{
    public const uint ModAlt = 1, ModCtrl = 2, ModShift = 4, ModWin = 8;

    /// <summary>Parses "Ctrl+Alt+B". False for empty or unparseable text.</summary>
    public static bool TryParse(string? text, out uint modifiers, out Keys key)
    {
        modifiers = 0; key = Keys.None;
        if (string.IsNullOrWhiteSpace(text)) return false;
        foreach (var raw in text.Split('+', StringSplitOptions.RemoveEmptyEntries | StringSplitOptions.TrimEntries))
        {
            switch (raw.ToLowerInvariant())
            {
                case "ctrl" or "control": modifiers |= ModCtrl; break;
                case "alt": modifiers |= ModAlt; break;
                case "shift": modifiers |= ModShift; break;
                case "win" or "windows": modifiers |= ModWin; break;
                default:
                    if (key != Keys.None || !Enum.TryParse(raw, true, out key) || !Enum.IsDefined(key) || key == Keys.None)
                    { key = Keys.None; return false; }
                    break;
            }
        }
        return key != Keys.None;
    }
}
