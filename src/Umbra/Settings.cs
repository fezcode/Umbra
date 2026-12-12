using System.ComponentModel;
using System.Globalization;
using System.Reflection;
using System.Text.Json;
using System.Text.Json.Serialization;

namespace Umbra;

public enum SceneKind { Black, Clock, Stars, Message, Wash }
public enum DriftMode { Jump, Glide }
public enum KeepAwakeMode { Off, System, SystemAndDisplay }

/// <summary>Every knob Umbra has. Flat on purpose: one name per setting, usable from JSON, --set and the grid.</summary>
public sealed class Settings
{
    // ── Scene ────────────────────────────────────────────────────────────
    [Category("1. Scene"), Description("What covers the screen. Black lights no pixels at all, which is the only scene with zero OLED wear.")]
    public SceneKind Scene { get; set; } = SceneKind.Black;

    [Category("1. Scene"), Description("Which monitors to cover: all, primary, or a list of monitor numbers such as 1,3.")]
    public string Monitors { get; set; } = "all";

    [Category("1. Scene"), Description("Per-monitor scene overrides, e.g. 2=Clock;3=Stars. Monitors not listed use Scene.")]
    public string MonitorScenes { get; set; } = "";

    // ── Protection ───────────────────────────────────────────────────────
    [Category("2. Protection"), Description("Brightness cap (1-100) applied to everything a scene draws.")]
    public int MaxBrightnessPercent { get; set; } = 12;

    [Category("2. Protection"), Description("How lit content moves: Jump to a new spot every interval, or Glide continuously.")]
    public DriftMode Drift { get; set; } = DriftMode.Glide;

    [Category("2. Protection"), Description("Seconds between jumps, or seconds per sweep across the screen when gliding.")]
    public int DriftIntervalSeconds { get; set; } = 30;

    [Category("2. Protection"), Description("Frames per second for moving scenes (1-60). Lower is gentler on CPU.")]
    public int FrameRate { get; set; } = 10;

    [Category("2. Protection"), Description("Minutes until any scene falls back to pure black. 0 = never.")]
    public int BlackAfterMinutes { get; set; } = 15;

    [Category("2. Protection"), Description("Minutes until the displays are powered off. 0 = never. Some DisplayPort monitors rearrange windows when powered off.")]
    public int DisplayOffAfterMinutes { get; set; } = 0;

    // ── Clock ────────────────────────────────────────────────────────────
    [Category("3. Clock scene"), Description(".NET time format, e.g. HH:mm, HH:mm:ss, h:mm tt.")]
    public string ClockFormat { get; set; } = "HH:mm";

    [Category("3. Clock scene"), Description("Show a date line under the time.")]
    public bool ClockShowDate { get; set; } = true;

    [Category("3. Clock scene"), Description(".NET date format for the date line.")]
    public string ClockDateFormat { get; set; } = "dddd d MMMM";

    [Category("3. Clock scene"), Description("Font family for the clock.")]
    public string ClockFont { get; set; } = "Segoe UI Light";

    [Category("3. Clock scene"), Description("Clock height as a percentage of screen height (1-50).")]
    public int ClockSizePercent { get; set; } = 12;

    [Category("3. Clock scene"), Description("Clock colour before the brightness cap.")]
    public Color ClockColor { get; set; } = Color.White;

    // ── Stars ────────────────────────────────────────────────────────────
    [Category("4. Stars scene"), Description("Stars visible at once (1-2000).")]
    public int StarCount { get; set; } = 60;

    [Category("4. Stars scene"), Description("Seconds each star takes to fade in and out before it reappears somewhere else.")]
    public int StarLifetimeSeconds { get; set; } = 8;

    [Category("4. Stars scene"), Description("Star diameter in pixels (1-20).")]
    public int StarSize { get; set; } = 2;

    [Category("4. Stars scene"), Description("Star colour before the brightness cap.")]
    public Color StarColor { get; set; } = Color.White;

    // ── Message ──────────────────────────────────────────────────────────
    [Category("5. Message scene"), Description("Text to show.")]
    public string MessageText { get; set; } = "Back soon";

    [Category("5. Message scene"), Description("Font family for the message.")]
    public string MessageFont { get; set; } = "Segoe UI Light";

    [Category("5. Message scene"), Description("Message height as a percentage of screen height (1-50).")]
    public int MessageSizePercent { get; set; } = 6;

    [Category("5. Message scene"), Description("Message colour before the brightness cap.")]
    public Color MessageColor { get; set; } = Color.White;

    // ── Wash ─────────────────────────────────────────────────────────────
    [Category("6. Wash scene"), Description("Seconds for one full trip round the colour wheel. Wash lights every pixel evenly; it spreads wear rather than avoiding it.")]
    public int WashCycleSeconds { get; set; } = 60;

    // ── Wake ─────────────────────────────────────────────────────────────
    [Category("7. Wake"), Description("A key press ends protection.")]
    public bool WakeOnKey { get; set; } = true;

    [Category("7. Wake"), Description("Any, or one key name such as Escape, Space, F12. Other keys are ignored.")]
    public string WakeKey { get; set; } = "Any";

    [Category("7. Wake"), Description("Milliseconds the key must be held before waking. 0 = a tap is enough.")]
    public int WakeHoldMs { get; set; } = 0;

    [Category("7. Wake"), Description("Moving the mouse ends protection.")]
    public bool WakeOnMouseMove { get; set; } = true;

    [Category("7. Wake"), Description("Pixels the mouse must travel in one motion to count. Raise it if desk bumps wake the screen.")]
    public int MouseMoveThresholdPx { get; set; } = 40;

    [Category("7. Wake"), Description("A mouse click or wheel turn ends protection.")]
    public bool WakeOnMouseClick { get; set; } = true;

    [Category("7. Wake"), Description("Milliseconds after start during which input is ignored, so the launch click or hotkey doesn't wake it.")]
    public int StartGraceMs { get; set; } = 1500;

    [Category("7. Wake"), Description("Lock Windows when protection ends, so waking lands on the sign-in screen.")]
    public bool LockOnWake { get; set; } = false;

    // ── Behaviour ────────────────────────────────────────────────────────
    [Category("8. Behaviour"), Description("Fade to the scene over this many milliseconds. 0 = instant.")]
    public int FadeInMs { get; set; } = 800;

    [Category("8. Behaviour"), Description("Fade back to the desktop over this many milliseconds. 0 = instant.")]
    public int FadeOutMs { get; set; } = 250;

    [Category("8. Behaviour"), Description("Hide the mouse pointer over covered monitors.")]
    public bool HideCursor { get; set; } = true;

    [Category("8. Behaviour"), Description("Keep the cover above every other window, including docks and overlays that keep raising themselves.")]
    public bool TopMost { get; set; } = true;

    [Category("8. Behaviour"), Description("Take keyboard focus back if another window grabs it, so stray typing can't reach apps underneath.")]
    public bool ReclaimFocus { get; set; } = true;

    [Category("8. Behaviour"), Description("Off lets Windows sleep and turn displays off as usual. System keeps the PC awake. SystemAndDisplay also keeps the displays powered.")]
    public KeepAwakeMode KeepAwake { get; set; } = KeepAwakeMode.Off;

    // ── Tray ─────────────────────────────────────────────────────────────
    [Category("9. Tray mode"), Description("Start protection automatically after this many idle minutes. 0 = only on demand.")]
    public int IdleStartMinutes { get; set; } = 5;

    [Category("9. Tray mode"), Description("Don't auto-start while a full-screen game, video or presentation is running.")]
    public bool SkipIdleWhenFullscreen { get; set; } = true;

    [Category("9. Tray mode"), Description("Global hotkey that starts protection, e.g. Ctrl+Alt+B. Empty = none.")]
    public string Hotkey { get; set; } = "Ctrl+Alt+B";

    [Category("9. Tray mode"), Description("Launch Umbra in the tray when you sign in to Windows.")]
    public bool StartWithWindows { get; set; } = false;

    // ── Plumbing ─────────────────────────────────────────────────────────

    public static string DefaultPath => Path.Combine(
        Environment.GetFolderPath(Environment.SpecialFolder.ApplicationData), "fezcode", "Umbra", "settings.json");

    static readonly JsonSerializerOptions Json = new()
    {
        WriteIndented = true,
        ReadCommentHandling = JsonCommentHandling.Skip,
        AllowTrailingCommas = true,
        Converters = { new JsonStringEnumConverter(), new ColorJsonConverter() },
    };

    public string ToJson() => JsonSerializer.Serialize(this, Json);

    public static Settings FromJson(string json)
    {
        var s = JsonSerializer.Deserialize<Settings>(json, Json) ?? new Settings();
        s.Validate();
        return s;
    }

    /// <summary>Loads settings, writing a defaults file on first run. A broken file is reported and left untouched.</summary>
    public static Settings Load(string path, out string? error)
    {
        error = null;
        if (!File.Exists(path))
        {
            var fresh = new Settings();
            try { fresh.Save(path); } catch (Exception e) { error = $"Could not create {path}: {e.Message}"; }
            return fresh;
        }
        try { return FromJson(File.ReadAllText(path)); }
        catch (Exception e)
        {
            error = $"Could not read {path}: {e.Message}. Using defaults.";
            return new Settings();
        }
    }

    public void Save(string path)
    {
        Directory.CreateDirectory(Path.GetDirectoryName(Path.GetFullPath(path))!);
        File.WriteAllText(path, ToJson());
    }

    public Settings Clone() => FromJson(ToJson());

    /// <summary>Clamps everything into a usable range and guarantees there is always a way to wake.</summary>
    public void Validate()
    {
        MaxBrightnessPercent = Math.Clamp(MaxBrightnessPercent, 1, 100);
        DriftIntervalSeconds = Math.Clamp(DriftIntervalSeconds, 1, 3600);
        FrameRate = Math.Clamp(FrameRate, 1, 60);
        BlackAfterMinutes = Math.Max(0, BlackAfterMinutes);
        DisplayOffAfterMinutes = Math.Max(0, DisplayOffAfterMinutes);
        ClockSizePercent = Math.Clamp(ClockSizePercent, 1, 50);
        MessageSizePercent = Math.Clamp(MessageSizePercent, 1, 50);
        StarCount = Math.Clamp(StarCount, 1, 2000);
        StarLifetimeSeconds = Math.Clamp(StarLifetimeSeconds, 1, 600);
        StarSize = Math.Clamp(StarSize, 1, 20);
        WashCycleSeconds = Math.Clamp(WashCycleSeconds, 1, 3600);
        WakeHoldMs = Math.Clamp(WakeHoldMs, 0, 10000);
        MouseMoveThresholdPx = Math.Clamp(MouseMoveThresholdPx, 1, 5000);
        StartGraceMs = Math.Clamp(StartGraceMs, 0, 30000);
        FadeInMs = Math.Clamp(FadeInMs, 0, 10000);
        FadeOutMs = Math.Clamp(FadeOutMs, 0, 10000);
        IdleStartMinutes = Math.Max(0, IdleStartMinutes);
        Monitors ??= "all";
        MonitorScenes ??= "";
        MessageText ??= "";
        Hotkey ??= "";
        if (string.IsNullOrWhiteSpace(ClockFormat)) ClockFormat = "HH:mm";
        if (string.IsNullOrWhiteSpace(ClockDateFormat)) ClockDateFormat = "dddd d MMMM";
        if (string.IsNullOrWhiteSpace(WakeKey) ||
            (!WakeKey.Equals("Any", StringComparison.OrdinalIgnoreCase) && !Enum.TryParse<Keys>(WakeKey, true, out _)))
            WakeKey = "Any";
        if (!WakeOnKey && !WakeOnMouseMove && !WakeOnMouseClick) WakeOnKey = true;
    }

    static IEnumerable<PropertyInfo> Knobs =>
        typeof(Settings).GetProperties(BindingFlags.Public | BindingFlags.Instance).Where(p => p.CanWrite);

    /// <summary>Sets one setting from text (used by --set Key=Value). Throws ArgumentException on a bad key or value.</summary>
    public void Set(string key, string value)
    {
        var p = Knobs.FirstOrDefault(k => k.Name.Equals(key, StringComparison.OrdinalIgnoreCase))
                ?? throw new ArgumentException($"Unknown setting '{key}'. Run with --help-config to list them.");
        try
        {
            object v =
                p.PropertyType == typeof(string) ? value :
                p.PropertyType == typeof(int) ? int.Parse(value, CultureInfo.InvariantCulture) :
                p.PropertyType == typeof(bool) ? ParseBool(value) :
                p.PropertyType == typeof(Color) ? ColorTranslator.FromHtml(value) :
                p.PropertyType.IsEnum ? Enum.Parse(p.PropertyType, value, true) :
                throw new NotSupportedException();
            p.SetValue(this, v);
        }
        catch (Exception)
        {
            var hint = p.PropertyType.IsEnum ? $" (one of: {string.Join(", ", Enum.GetNames(p.PropertyType))})" : "";
            throw new ArgumentException($"'{value}' is not a valid value for {p.Name}{hint}.");
        }
    }

    static bool ParseBool(string v) => v.ToLowerInvariant() switch
    {
        "true" or "1" or "yes" or "on" => true,
        "false" or "0" or "no" or "off" => false,
        _ => throw new FormatException(),
    };

    /// <summary>One line per setting: name, default and what it does.</summary>
    public static string Describe()
    {
        var defaults = new Settings();
        var sb = new System.Text.StringBuilder();
        string? lastCat = null;
        foreach (var p in Knobs)
        {
            var cat = p.GetCustomAttribute<CategoryAttribute>()?.Category ?? "";
            if (cat != lastCat) { sb.AppendLine().AppendLine(cat); lastCat = cat; }
            var val = p.GetValue(defaults);
            var text = val is Color c ? ColorTranslator.ToHtml(Color.FromArgb(c.R, c.G, c.B)) : Convert.ToString(val, CultureInfo.InvariantCulture);
            sb.AppendLine($"  {p.Name} = {text}");
            sb.AppendLine($"      {p.GetCustomAttribute<DescriptionAttribute>()?.Description}");
        }
        return sb.ToString();
    }
}

sealed class ColorJsonConverter : JsonConverter<Color>
{
    public override Color Read(ref Utf8JsonReader reader, Type t, JsonSerializerOptions o) =>
        ColorTranslator.FromHtml(reader.GetString() ?? "#FFFFFF");

    public override void Write(Utf8JsonWriter writer, Color c, JsonSerializerOptions o) =>
        writer.WriteStringValue($"#{c.R:X2}{c.G:X2}{c.B:X2}");
}
