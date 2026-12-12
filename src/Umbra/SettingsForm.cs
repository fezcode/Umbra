namespace Umbra;

/// <summary>Every setting in one searchable grid, with its description shown underneath.</summary>
sealed class SettingsForm : Form
{
    public event Action<Settings>? Saved;

    readonly string _path;
    readonly PropertyGrid _grid = new() { Dock = DockStyle.Fill, PropertySort = PropertySort.Categorized };
    ProtectSession? _preview;

    public SettingsForm(string path)
    {
        _path = path;
        Text = "Umbra settings";
        Icon = AppIcon.Create();
        StartPosition = FormStartPosition.CenterScreen;
        ClientSize = new Size(560, 720);
        MinimumSize = new Size(420, 400);

        _grid.SelectedObject = Settings.Load(path, out var error);
        if (error is not null) MessageBox.Show(error, "Umbra", MessageBoxButtons.OK, MessageBoxIcon.Warning);

        var buttons = new FlowLayoutPanel
        {
            Dock = DockStyle.Bottom, FlowDirection = FlowDirection.RightToLeft,
            AutoSize = true, Padding = new Padding(8),
        };
        buttons.Controls.Add(Button("Save", Save));
        buttons.Controls.Add(Button("Try it", Preview));
        buttons.Controls.Add(Button("Defaults", () => _grid.SelectedObject = new Settings()));

        Controls.Add(_grid);
        Controls.Add(buttons);
    }

    static Button Button(string text, Action onClick)
    {
        var b = new Button { Text = text, AutoSize = true, Padding = new Padding(10, 3, 10, 3), Margin = new Padding(4) };
        b.Click += (_, _) => onClick();
        return b;
    }

    Settings Current
    {
        get
        {
            var s = (Settings)_grid.SelectedObject!;
            s.Validate();
            _grid.Refresh();
            return s;
        }
    }

    void Save()
    {
        var s = Current;
        try
        {
            s.Save(_path);
            Autostart.Apply(s.StartWithWindows);
        }
        catch (Exception e)
        {
            MessageBox.Show($"Could not save: {e.Message}", "Umbra", MessageBoxButtons.OK, MessageBoxIcon.Error);
            return;
        }
        Saved?.Invoke(s.Clone());
        Close();
    }

    void Preview()
    {
        if (_preview is not null) return;
        _preview = new ProtectSession(Current.Clone());
        _preview.Ended += () => _preview = null;
        _preview.Start();
    }
}
