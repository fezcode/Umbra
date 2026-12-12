using System.Globalization;
using System.Reflection;

namespace Umbra;

public enum RunMode { Now, Tray, Settings, Shot, PrintConfig, HelpConfig, Help, Version }

public sealed class CliOptions
{
    public RunMode Mode = RunMode.Now;
    public string ConfigPath = Settings.DefaultPath;
    public List<(string Key, string Value)> Sets = [];
    public string ShotPath = "";
    public Size ShotSize = new(1920, 1080);
    public double ShotAt;

    /// <summary>Parses the command line. Throws ArgumentException with a readable message on bad input.</summary>
    public static CliOptions Parse(string[] args)
    {
        var o = new CliOptions();
        for (int i = 0; i < args.Length; i++)
        {
            string Next() => i + 1 < args.Length ? args[++i] : throw new ArgumentException($"{args[i]} needs a value.");
            switch (args[i].ToLowerInvariant())
            {
                case "--now": o.Mode = RunMode.Now; break;
                case "--tray": o.Mode = RunMode.Tray; break;
                case "--settings": o.Mode = RunMode.Settings; break;
                case "--print-config": o.Mode = RunMode.PrintConfig; break;
                case "--help-config": o.Mode = RunMode.HelpConfig; break;
                case "--help" or "-h" or "/?": o.Mode = RunMode.Help; break;
                case "--version": o.Mode = RunMode.Version; break;
                case "--config": o.ConfigPath = Next(); break;
                case "--scene": o.Sets.Add(("Scene", Next())); break;
                case "--shot": o.Mode = RunMode.Shot; o.ShotPath = Next(); break;
                case "--at":
                    if (!double.TryParse(Next(), NumberStyles.Float, CultureInfo.InvariantCulture, out o.ShotAt))
                        throw new ArgumentException("--at needs a number of seconds.");
                    break;
                case "--size":
                    var wh = Next().ToLowerInvariant().Split('x');
                    if (wh.Length != 2 || !int.TryParse(wh[0], out int w) || !int.TryParse(wh[1], out int h) ||
                        w is < 1 or > 16384 || h is < 1 or > 16384)
                        throw new ArgumentException("--size needs WIDTHxHEIGHT, e.g. 3840x2160.");
                    o.ShotSize = new Size(w, h);
                    break;
                case "--set":
                    var kv = Next().Split('=', 2);
                    if (kv.Length != 2 || kv[0].Length == 0) throw new ArgumentException("--set needs Key=Value.");
                    o.Sets.Add((kv[0].Trim(), kv[1]));
                    break;
                default: throw new ArgumentException($"Unknown option '{args[i]}'. Try --help.");
            }
        }
        return o;
    }

    public const string HelpText = """
        Umbra - OLED screen protector

          Umbra.exe                 Protect now; exits when you wake it
          Umbra.exe --tray          Stay in the tray: hotkey, idle auto-start, settings menu
          Umbra.exe --settings      Open the settings window

        Options
          --scene <name>            Black, Clock, Stars, Message or Wash (this run only)
          --set Key=Value           Override any setting for this run; repeatable
          --config <path>           Use another settings file
          --print-config            Print the effective settings as JSON
          --help-config             List every setting with its default and meaning
          --shot <file.png>         Render the scene to a PNG instead of the screen
            --size WxH                size of the shot (default 1920x1080)
            --at <seconds>            how far into the session to render
          --version

        If Umbra is already running in the tray, a plain launch tells it to protect now.
        """;
}

static class Program
{
    [STAThread]
    static int Main(string[] args)
    {
        CliOptions opt;
        Settings settings;
        string? loadError = null;
        try
        {
            opt = CliOptions.Parse(args);
            bool readsConfig = opt.Mode is not (RunMode.Help or RunMode.HelpConfig or RunMode.Version);
            settings = readsConfig ? Settings.Load(opt.ConfigPath, out loadError) : new Settings();
            foreach (var (key, value) in opt.Sets) settings.Set(key, value);
            settings.Validate();
        }
        catch (ArgumentException e)
        {
            Say(e.Message, error: true);
            return 2;
        }

        switch (opt.Mode)
        {
            case RunMode.Help: Say(CliOptions.HelpText); return 0;
            case RunMode.HelpConfig: Say($"Settings file: {Settings.DefaultPath}\n{Settings.Describe()}"); return 0;
            case RunMode.Version:
                Say("Umbra " + Assembly.GetExecutingAssembly().GetName().Version?.ToString(3));
                return 0;
            case RunMode.PrintConfig:
                if (loadError is not null) Say(loadError, error: true);
                Say(settings.ToJson());
                return loadError is null ? 0 : 1;
            case RunMode.Shot:
                var scene = Planner.Effective(settings.Scene, opt.ShotAt / 60, settings.BlackAfterMinutes);
                try { SceneRenderer.SaveShot(opt.ShotPath, opt.ShotSize, scene, settings, opt.ShotAt, DateTime.Now); }
                catch (Exception e) { Say($"Could not write {opt.ShotPath}: {e.Message}", error: true); return 1; }
                return 0;
        }

        ApplicationConfiguration.Initialize();
        if (loadError is not null)
            MessageBox.Show(loadError, "Umbra", MessageBoxButtons.OK, MessageBoxIcon.Warning);

        switch (opt.Mode)
        {
            case RunMode.Settings:
                Application.Run(new SettingsForm(opt.ConfigPath));
                return 0;

            case RunMode.Tray:
                using (var mutex = new Mutex(true, @"Local\Umbra.Tray", out bool first))
                {
                    if (!first) return 0; // already resident
                    Application.Run(new TrayContext(settings, opt.ConfigPath));
                }
                return 0;

            default:
                // Hand off to the tray instance when there is one and this launch carries no overrides of its own.
                if (opt.Sets.Count == 0 && opt.ConfigPath == Settings.DefaultPath &&
                    EventWaitHandle.TryOpenExisting(TrayContext.SignalName, out var signal))
                {
                    using (signal) signal.Set();
                    return 0;
                }
                Application.Run(new OneShotContext(settings));
                return 0;
        }
    }

    /// <summary>Writes to the launching console; a windowed exe has none of its own.</summary>
    static void Say(string text, bool error = false)
    {
        if (!(error ? Console.IsErrorRedirected : Console.IsOutputRedirected)) Native.AttachConsole(-1);
        (error ? Console.Error : Console.Out).WriteLine(text);
    }
}
