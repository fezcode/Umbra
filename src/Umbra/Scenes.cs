using System.Drawing.Drawing2D;
using System.Drawing.Text;

namespace Umbra;

/// <summary>Draws one frame of a scene. Stateless: the picture depends only on the inputs.</summary>
public static class SceneRenderer
{
    public static Color Dim(Color c, int percent) =>
        Color.FromArgb(c.R * percent / 100, c.G * percent / 100, c.B * percent / 100);

    public static void Draw(Graphics g, Size size, SceneKind scene, Settings s, double t, int seed, DateTime now)
    {
        if (scene == SceneKind.Wash) { g.Clear(WashColor(t, s)); return; }
        g.Clear(Color.Black);
        switch (scene)
        {
            case SceneKind.Clock:
                var lines = new List<(string, float)> { (now.ToString(s.ClockFormat), size.Height * s.ClockSizePercent / 100f) };
                if (s.ClockShowDate) lines.Add((now.ToString(s.ClockDateFormat), size.Height * s.ClockSizePercent / 100f * 0.3f));
                DrawText(g, size, lines, s.ClockFont, s.ClockColor, s, t, seed);
                break;
            case SceneKind.Message:
                var msg = s.MessageText.Replace("\r", "").Split('\n')
                    .Select(l => (l.Length == 0 ? " " : l, size.Height * s.MessageSizePercent / 100f)).ToList();
                DrawText(g, size, msg, s.MessageFont, s.MessageColor, s, t, seed);
                break;
            case SceneKind.Stars:
                DrawStars(g, size, s, t, seed);
                break;
        }
    }

    static void DrawText(Graphics g, Size size, List<(string text, float px)> lines, string fontName, Color color,
        Settings s, double t, int seed)
    {
        g.TextRenderingHint = TextRenderingHint.AntiAlias;
        using var fmt = (StringFormat)StringFormat.GenericTypographic.Clone();
        fmt.FormatFlags |= StringFormatFlags.NoWrap;

        var fonts = lines.Select(l => new Font(fontName, Math.Max(4f, l.px), FontStyle.Regular, GraphicsUnit.Pixel)).ToList();
        try
        {
            var sizes = lines.Select((l, i) => g.MeasureString(l.text, fonts[i], PointF.Empty, fmt)).ToList();
            float w = sizes.Max(z => z.Width), h = sizes.Sum(z => z.Height);
            var pos = Drift.Position(s.Drift, t, s.DriftIntervalSeconds, seed, (int)(size.Width - w), (int)(size.Height - h));

            using var brush = new SolidBrush(Dim(color, s.MaxBrightnessPercent));
            float y = pos.Y;
            for (int i = 0; i < lines.Count; i++)
            {
                g.DrawString(lines[i].text, fonts[i], brush, pos.X + (w - sizes[i].Width) / 2, y, fmt);
                y += sizes[i].Height;
            }
        }
        finally { fonts.ForEach(f => f.Dispose()); }
    }

    static void DrawStars(Graphics g, Size size, Settings s, double t, int seed)
    {
        g.SmoothingMode = SmoothingMode.AntiAlias;
        double life = s.StarLifetimeSeconds;
        for (int i = 0; i < s.StarCount; i++)
        {
            double local = t + Drift.Hash01(seed, i, 7) * life;   // stagger so stars don't pulse together
            long cycle = (long)Math.Floor(local / life);
            double glow = Math.Sin(Math.PI * (local / life - cycle));
            int pct = (int)Math.Round(s.MaxBrightnessPercent * glow);
            if (pct <= 0) continue;

            // A new spot every cycle: no pixel is ever lit for more than one lifetime.
            float x = (float)(Drift.Hash01(seed + i * 31, cycle, 8) * (size.Width - s.StarSize));
            float y = (float)(Drift.Hash01(seed + i * 31, cycle, 9) * (size.Height - s.StarSize));
            using var brush = new SolidBrush(Dim(s.StarColor, pct));
            g.FillEllipse(brush, x, y, s.StarSize, s.StarSize);
        }
    }

    public static Color WashColor(double t, Settings s)
    {
        double h = t / s.WashCycleSeconds % 1 * 6;
        double x = 1 - Math.Abs(h % 2 - 1);
        var (r, gr, b) = (int)h switch
        {
            0 => (1.0, x, 0.0), 1 => (x, 1.0, 0.0), 2 => (0.0, 1.0, x),
            3 => (0.0, x, 1.0), 4 => (x, 0.0, 1.0), _ => (1.0, 0.0, x),
        };
        double v = 255 * s.MaxBrightnessPercent / 100.0;
        return Color.FromArgb((int)(r * v), (int)(gr * v), (int)(b * v));
    }

    /// <summary>Renders a frame to a PNG without touching the screen.</summary>
    public static void SaveShot(string path, Size size, SceneKind scene, Settings s, double t, DateTime now)
    {
        using var bmp = new Bitmap(size.Width, size.Height);
        using (var g = Graphics.FromImage(bmp)) Draw(g, size, scene, s, t, 0, now);
        Directory.CreateDirectory(Path.GetDirectoryName(Path.GetFullPath(path))!);
        bmp.Save(path, System.Drawing.Imaging.ImageFormat.Png);
    }
}
