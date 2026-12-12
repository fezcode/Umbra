using Umbra;

namespace Umbra.Tests;

public class SettingsTests
{
    [Fact]
    public void Json_round_trip_keeps_every_value()
    {
        var s = new Settings { Scene = SceneKind.Stars, ClockColor = Color.FromArgb(0x12, 0x34, 0x56), StarCount = 99, WakeKey = "Escape" };
        var back = Settings.FromJson(s.ToJson());
        Assert.Equal(s.ToJson(), back.ToJson());
        Assert.Contains("\"#123456\"", s.ToJson());
        Assert.Contains("\"Stars\"", s.ToJson());
    }

    [Fact]
    public void Json_tolerates_comments_trailing_commas_and_unknown_keys()
    {
        var s = Settings.FromJson("""
            { // my tweaks
              "Scene": "Clock", "Nonsense": 1, "StarCount": 5,
            }
            """);
        Assert.Equal(SceneKind.Clock, s.Scene);
        Assert.Equal(5, s.StarCount);
    }

    [Fact]
    public void Load_creates_defaults_file_and_leaves_a_broken_file_alone()
    {
        var dir = Path.Combine(Path.GetTempPath(), "umbra-tests-" + Guid.NewGuid().ToString("N"));
        try
        {
            var path = Path.Combine(dir, "settings.json");
            var s = Settings.Load(path, out var error);
            Assert.Null(error);
            Assert.True(File.Exists(path));
            Assert.Equal(SceneKind.Black, s.Scene);

            File.WriteAllText(path, "{ not json");
            var broken = Settings.Load(path, out error);
            Assert.NotNull(error);
            Assert.Equal(new Settings().ToJson(), broken.ToJson());
            Assert.Equal("{ not json", File.ReadAllText(path));
        }
        finally { if (Directory.Exists(dir)) Directory.Delete(dir, true); }
    }

    [Fact]
    public void Set_converts_each_type_case_insensitively()
    {
        var s = new Settings();
        s.Set("scene", "wash");
        s.Set("StarCount", "250");
        s.Set("LOCKONWAKE", "yes");
        s.Set("ClockColor", "#FF8000");
        s.Set("MessageText", "a=b");
        Assert.Equal(SceneKind.Wash, s.Scene);
        Assert.Equal(250, s.StarCount);
        Assert.True(s.LockOnWake);
        Assert.Equal(Color.FromArgb(255, 128, 0).ToArgb(), s.ClockColor.ToArgb());
        Assert.Equal("a=b", s.MessageText);
    }

    [Theory]
    [InlineData("NoSuchThing", "1", "Unknown setting")]
    [InlineData("Scene", "Disco", "Black, Clock")]
    [InlineData("StarCount", "many", "not a valid value")]
    [InlineData("HideCursor", "maybe", "not a valid value")]
    public void Set_rejects_bad_input_with_a_useful_message(string key, string value, string expected)
    {
        var e = Assert.Throws<ArgumentException>(() => new Settings().Set(key, value));
        Assert.Contains(expected, e.Message);
    }

    [Fact]
    public void Validate_clamps_and_always_leaves_a_way_to_wake()
    {
        var s = new Settings
        {
            MaxBrightnessPercent = 500, FrameRate = 0, StarCount = -3, WakeKey = "NotAKey",
            WakeOnKey = false, WakeOnMouseMove = false, WakeOnMouseClick = false,
        };
        s.Validate();
        Assert.Equal(100, s.MaxBrightnessPercent);
        Assert.Equal(1, s.FrameRate);
        Assert.Equal(1, s.StarCount);
        Assert.Equal("Any", s.WakeKey);
        Assert.True(s.WakeOnKey);
    }

    [Fact]
    public void Describe_lists_every_setting()
    {
        var text = Settings.Describe();
        foreach (var p in typeof(Settings).GetProperties().Where(p => p.CanWrite))
            Assert.Contains($"  {p.Name} = ", text);
    }
}

public class WakeDetectorTests
{
    static Settings S(Action<Settings>? tweak = null)
    {
        var s = new Settings { StartGraceMs = 1000, MouseMoveThresholdPx = 40 };
        tweak?.Invoke(s);
        return s;
    }

    [Fact]
    public void Input_during_grace_is_ignored()
    {
        var w = new WakeDetector(S());
        Assert.False(w.OnKeyDown("A", 500));
        Assert.False(w.OnClick(999));
        Assert.False(w.OnMouse(new Point(0, 0), 100));
        Assert.False(w.OnMouse(new Point(900, 900), 900));
        Assert.True(w.OnKeyDown("A", 1000));
    }

    [Fact]
    public void Mouse_must_travel_the_threshold_from_where_it_was_after_grace()
    {
        var w = new WakeDetector(S());
        Assert.False(w.OnMouse(new Point(500, 500), 1000)); // origin
        Assert.False(w.OnMouse(new Point(520, 520), 1100)); // ~28px
        Assert.True(w.OnMouse(new Point(530, 530), 1200));  // ~42px
    }

    [Fact]
    public void Small_bumps_separated_by_rests_never_add_up()
    {
        var w = new WakeDetector(S());
        long ms = 1000;
        var p = new Point(500, 500);
        Assert.False(w.OnMouse(p, ms));
        for (int i = 0; i < 10; i++)
        {
            p.Offset(25, 0);
            Assert.False(w.OnMouse(p, ms += 50));   // bump
            Assert.False(w.OnMouse(p, ms += 1500)); // rest
        }
    }

    [Fact]
    public void Specific_wake_key_ignores_other_keys()
    {
        var w = new WakeDetector(S(s => s.WakeKey = "Escape"));
        Assert.False(w.OnKeyDown("A", 2000));
        Assert.True(w.OnKeyDown("escape", 2000));
    }

    [Fact]
    public void Hold_requires_the_key_to_stay_down()
    {
        var w = new WakeDetector(S(s => s.WakeHoldMs = 800));
        Assert.False(w.OnKeyDown("Space", 2000));
        Assert.False(w.OnTick(2500));
        w.OnKeyUp();
        Assert.False(w.OnTick(3000));                 // released early: no wake
        Assert.False(w.OnKeyDown("Space", 4000));
        Assert.True(w.OnTick(4800));
    }

    [Fact]
    public void Disabled_methods_never_wake()
    {
        var w = new WakeDetector(S(s => { s.WakeOnKey = false; s.WakeOnMouseClick = false; s.WakeOnMouseMove = false; }));
        Assert.False(w.OnKeyDown("A", 5000));
        Assert.False(w.OnClick(5000));
        w.OnMouse(new Point(0, 0), 5000);
        Assert.False(w.OnMouse(new Point(999, 999), 5100));
    }
}

public class PlannerTests
{
    [Theory]
    [InlineData(SceneKind.Clock, 14.9, 15, SceneKind.Clock)]
    [InlineData(SceneKind.Clock, 15.0, 15, SceneKind.Black)]
    [InlineData(SceneKind.Stars, 9999, 0, SceneKind.Stars)]
    public void Scene_falls_back_to_black_on_schedule(SceneKind scene, double minutes, int after, SceneKind expected) =>
        Assert.Equal(expected, Planner.Effective(scene, minutes, after));

    [Theory]
    [InlineData(SceneKind.Black, DriftMode.Glide, 10, 0)]
    [InlineData(SceneKind.Clock, DriftMode.Jump, 10, 1000)]
    [InlineData(SceneKind.Clock, DriftMode.Glide, 10, 100)]
    [InlineData(SceneKind.Stars, DriftMode.Jump, 20, 50)]
    public void Frame_interval_matches_what_the_scene_needs(SceneKind scene, DriftMode drift, int fps, int expected) =>
        Assert.Equal(expected, Planner.FrameIntervalMs(scene, drift, fps));
}

public class MonitorSpecTests
{
    [Theory]
    [InlineData("all", new[] { 0, 1, 2 })]
    [InlineData("", new[] { 0, 1, 2 })]
    [InlineData("primary", new[] { 1 })]
    [InlineData("3, 1", new[] { 0, 2 })]
    [InlineData("2;2;9", new[] { 1 })]
    [InlineData("7", new[] { 0, 1, 2 })]      // selects nothing → cover everything rather than nothing
    [InlineData("garbage", new[] { 0, 1, 2 })]
    public void Pick_selects_monitors(string spec, int[] expected) =>
        Assert.Equal(expected, MonitorSpec.Pick(spec, 3, 1));

    [Fact]
    public void Scene_overrides_parse_and_skip_bad_entries()
    {
        var map = MonitorSpec.SceneOverrides("2=clock; 3=Stars; x=Wash; 4=Disco; 5");
        Assert.Equal(2, map.Count);
        Assert.Equal(SceneKind.Clock, map[2]);
        Assert.Equal(SceneKind.Stars, map[3]);
    }
}

public class DriftTests
{
    [Theory]
    [InlineData(DriftMode.Jump)]
    [InlineData(DriftMode.Glide)]
    public void Position_stays_inside_the_free_area_and_moves(DriftMode mode)
    {
        var seen = new HashSet<Point>();
        for (double t = 0; t < 600; t += 0.37)
        {
            var p = Drift.Position(mode, t, 20, 3, 800, 400);
            Assert.InRange(p.X, 0, 800);
            Assert.InRange(p.Y, 0, 400);
            seen.Add(p);
        }
        Assert.True(seen.Count >= 25, $"only {seen.Count} distinct positions");
    }

    [Fact]
    public void Jump_holds_still_within_an_interval()
    {
        Assert.Equal(Drift.Position(DriftMode.Jump, 20.1, 20, 1, 500, 500), Drift.Position(DriftMode.Jump, 39.9, 20, 1, 500, 500));
        Assert.NotEqual(Drift.Position(DriftMode.Jump, 39.9, 20, 1, 500, 500), Drift.Position(DriftMode.Jump, 40.1, 20, 1, 500, 500));
    }

    [Fact]
    public void Content_larger_than_the_screen_pins_to_the_corner() =>
        Assert.Equal(Point.Empty, Drift.Position(DriftMode.Glide, 123, 20, 1, -50, -10));
}

public class HotkeySpecTests
{
    [Fact]
    public void Parses_modifiers_and_key()
    {
        Assert.True(HotkeySpec.TryParse("Ctrl+Alt+B", out uint mods, out Keys key));
        Assert.Equal(HotkeySpec.ModCtrl | HotkeySpec.ModAlt, mods);
        Assert.Equal(Keys.B, key);
        Assert.True(HotkeySpec.TryParse(" win + shift + f12 ", out mods, out key));
        Assert.Equal(HotkeySpec.ModWin | HotkeySpec.ModShift, mods);
        Assert.Equal(Keys.F12, key);
    }

    [Theory]
    [InlineData("")]
    [InlineData("Ctrl+Alt")]
    [InlineData("Ctrl+Nope")]
    [InlineData("A+B")]
    public void Rejects_incomplete_or_invalid(string spec) => Assert.False(HotkeySpec.TryParse(spec, out _, out _));
}

public class CliTests
{
    [Fact]
    public void Defaults_to_protect_now() => Assert.Equal(RunMode.Now, CliOptions.Parse([]).Mode);

    [Fact]
    public void Parses_a_full_command_line()
    {
        var o = CliOptions.Parse(["--scene", "Clock", "--set", "MessageText=a=b", "--shot", "x.png", "--size", "640x360", "--at", "12.5", "--config", "c.json"]);
        Assert.Equal(RunMode.Shot, o.Mode);
        Assert.Equal([("Scene", "Clock"), ("MessageText", "a=b")], o.Sets);
        Assert.Equal(new Size(640, 360), o.ShotSize);
        Assert.Equal(12.5, o.ShotAt);
        Assert.Equal("c.json", o.ConfigPath);
    }

    [Theory]
    [InlineData("--bogus")]
    [InlineData("--set")]
    [InlineData("--set", "novalue")]
    [InlineData("--size", "big")]
    [InlineData("--at", "soon")]
    public void Rejects_bad_arguments(params string[] args) => Assert.Throws<ArgumentException>(() => CliOptions.Parse(args));
}

public class RendererTests
{
    static readonly Size Size = new(480, 270);
    static readonly DateTime Now = new(2026, 12, 12, 21, 47, 0);

    static (int lit, int maxChannel, Rectangle box) Render(SceneKind scene, Settings s, double t)
    {
        using var bmp = new Bitmap(Size.Width, Size.Height);
        using (var g = Graphics.FromImage(bmp)) SceneRenderer.Draw(g, Size, scene, s, t, 1, Now);
        int lit = 0, max = 0, x0 = int.MaxValue, y0 = int.MaxValue, x1 = -1, y1 = -1;
        for (int y = 0; y < Size.Height; y++)
            for (int x = 0; x < Size.Width; x++)
            {
                var c = bmp.GetPixel(x, y);
                int m = Math.Max(c.R, Math.Max(c.G, c.B));
                if (m == 0) continue;
                lit++; max = Math.Max(max, m);
                x0 = Math.Min(x0, x); y0 = Math.Min(y0, y); x1 = Math.Max(x1, x); y1 = Math.Max(y1, y);
            }
        return (lit, max, lit == 0 ? Rectangle.Empty : Rectangle.FromLTRB(x0, y0, x1 + 1, y1 + 1));
    }

    [Fact]
    public void Black_lights_no_pixel_at_all() => Assert.Equal(0, Render(SceneKind.Black, new Settings(), 5).lit);

    [Theory]
    [InlineData(SceneKind.Clock)]
    [InlineData(SceneKind.Message)]
    [InlineData(SceneKind.Stars)]
    public void Lit_scenes_draw_something_small_and_under_the_brightness_cap(SceneKind scene)
    {
        var s = new Settings { MaxBrightnessPercent = 20 };
        var (lit, max, box) = Render(scene, s, 3);
        Assert.True(lit > 0, "nothing drawn");
        Assert.True(lit < Size.Width * Size.Height / 4, $"{lit} lit pixels is too many");
        Assert.InRange(max, 1, 255 * 20 / 100);
        Assert.True(new Rectangle(Point.Empty, Size).Contains(box));
    }

    [Theory]
    [InlineData(DriftMode.Jump)]
    [InlineData(DriftMode.Glide)]
    public void Clock_moves_over_time_and_stays_fully_on_screen(DriftMode mode)
    {
        var s = new Settings { Drift = mode, DriftIntervalSeconds = 10 };
        var boxes = new HashSet<Point>();
        for (double t = 0; t < 200; t += 13)
        {
            var box = Render(SceneKind.Clock, s, t).box;
            Assert.True(box.Left >= 0 && box.Top >= 0 && box.Right <= Size.Width && box.Bottom <= Size.Height);
            boxes.Add(box.Location);
        }
        Assert.True(boxes.Count >= 8, $"only {boxes.Count} distinct positions");
    }

    [Fact]
    public void Stars_do_not_stay_on_the_same_pixels()
    {
        var s = new Settings { StarLifetimeSeconds = 4 };
        Assert.NotEqual(Render(SceneKind.Stars, s, 2).box, Render(SceneKind.Stars, s, 30).box);
    }

    [Fact]
    public void Wash_fills_the_screen_evenly_under_the_cap_and_changes_hue()
    {
        var s = new Settings { MaxBrightnessPercent = 10, WashCycleSeconds = 60 };
        var (lit, max, _) = Render(SceneKind.Wash, s, 0);
        Assert.Equal(Size.Width * Size.Height, lit);
        Assert.InRange(max, 1, 26);
        Assert.NotEqual(SceneRenderer.WashColor(0, s), SceneRenderer.WashColor(20, s));
    }

    [Fact]
    public void Shot_writes_a_png_of_the_requested_size()
    {
        var path = Path.Combine(Path.GetTempPath(), $"umbra-shot-{Guid.NewGuid():N}.png");
        try
        {
            SceneRenderer.SaveShot(path, new Size(320, 200), SceneKind.Clock, new Settings(), 1, Now);
            using var img = Image.FromFile(path);
            Assert.Equal(new Size(320, 200), img.Size);
        }
        finally { File.Delete(path); }
    }
}
