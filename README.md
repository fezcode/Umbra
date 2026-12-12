# Umbra

OLED screen protector for Windows. Run it when you leave your desk; press a key or move the mouse to come back.

The default scene is pure black on every monitor. An unlit OLED pixel does not wear, so nothing protects better.
The other scenes (Clock, Stars, Message, Wash) are optional, capped in brightness, always moving, and fall back
to black after `BlackAfterMinutes`.

## Run

    Umbra.exe                  protect now, exit on wake
    Umbra.exe --tray           stay in the tray: Ctrl+Alt+B hotkey, idle auto-start, settings menu
    Umbra.exe --settings       settings window (every option, with descriptions)
    Umbra.exe --scene Clock --set MaxBrightnessPercent=8 --set Monitors=1,3

`--help` lists the options, `--help-config` lists every setting with its default. Settings live in
`%APPDATA%\fezcode\Umbra\settings.json`; `--set Key=Value` overrides any of them for one run.

`--shot out.png [--size WxH] [--at seconds]` renders a scene to a PNG instead of the screen.

## Build

    dotnet test tests/Umbra.Tests
    dotnet publish src/Umbra -c Release -r win-x64 --self-contained false -p:PublishSingleFile=true -o dist

Needs the .NET 10 desktop runtime.
