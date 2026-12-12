//! Command line parsing.

use std::path::PathBuf;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum RunMode {
    Now,
    Tray,
    Settings,
    Shot,
    Icon,
    PrintConfig,
    HelpConfig,
    Help,
    Version,
}

#[derive(Debug)]
pub struct CliOptions {
    pub mode: RunMode,
    /// The settings file from `--config`; None means the default location.
    pub config: Option<PathBuf>,
    pub sets: Vec<(String, String)>,
    pub shot_path: PathBuf,
    pub shot_size: (u32, u32),
    pub shot_at: f64,
}

impl CliOptions {
    /// Parses the command line. The error is a readable message for the user.
    pub fn parse<S: AsRef<str>>(args: &[S]) -> Result<CliOptions, String> {
        let mut o = CliOptions {
            mode: RunMode::Now,
            config: None,
            sets: Vec::new(),
            shot_path: PathBuf::new(),
            shot_size: (1920, 1080),
            shot_at: 0.0,
        };
        let mut args = args.iter().map(|a| a.as_ref());
        while let Some(arg) = args.next() {
            let mut value = || args.next().ok_or_else(|| format!("{arg} needs a value."));
            match arg.to_ascii_lowercase().as_str() {
                "--now" => o.mode = RunMode::Now,
                "--tray" => o.mode = RunMode::Tray,
                "--settings" => o.mode = RunMode::Settings,
                "--print-config" => o.mode = RunMode::PrintConfig,
                "--help-config" => o.mode = RunMode::HelpConfig,
                "--help" | "-h" | "/?" => o.mode = RunMode::Help,
                "--version" | "-v" => o.mode = RunMode::Version,
                "--config" => o.config = Some(PathBuf::from(value()?)),
                "--scene" => o.sets.push(("Scene".into(), value()?.into())),
                "--shot" => {
                    o.mode = RunMode::Shot;
                    o.shot_path = PathBuf::from(value()?);
                }
                "--icon" => {
                    o.mode = RunMode::Icon;
                    o.shot_path = PathBuf::from(value()?);
                }
                "--at" => {
                    o.shot_at = value()?
                        .parse::<f64>()
                        .ok()
                        .filter(|v| v.is_finite())
                        .ok_or("--at needs a number of seconds.")?;
                }
                "--size" => {
                    let text = value()?.to_ascii_lowercase();
                    let side = |t: &str| t.parse::<u32>().ok().filter(|n| (1..=16384).contains(n));
                    o.shot_size = text
                        .split_once('x')
                        .and_then(|(w, h)| Some((side(w)?, side(h)?)))
                        .ok_or("--size needs WIDTHxHEIGHT, e.g. 3840x2160.")?;
                }
                "--set" => {
                    let (key, value) = value()?
                        .split_once('=')
                        .filter(|(key, _)| !key.trim().is_empty())
                        .ok_or("--set needs Key=Value.")?;
                    o.sets.push((key.trim().into(), value.into()));
                }
                _ => return Err(format!("Unknown option '{arg}'. Try --help.")),
            }
        }
        Ok(o)
    }
}

pub const HELP: &str = "\
Umbra - OLED screen protector

  umbra                     Protect now; exits when you wake it
  umbra --tray              Stay in the tray: hotkey, idle auto-start, settings menu
  umbra --settings          Open the settings window

Options
  --scene <name>            Black, Clock, Stars, Message or Wash (this run only)
  --set Key=Value           Override any setting for this run; repeatable
  --config <path>           Use another settings file
  --print-config            Print the effective settings as JSON
  --help-config             List every setting with its default and meaning
  --shot <file.png>         Render the scene to a PNG instead of the screen
    --size WxH                size of the shot (default 1920x1080)
    --at <seconds>            how far into the session to render
  --icon <file.png>         Write the Umbra logo as a square PNG (--size sets its width)
  --version

If Umbra is already running in the tray, a plain launch tells it to protect now.";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_to_protect_now() {
        assert_eq!(CliOptions::parse::<&str>(&[]).unwrap().mode, RunMode::Now);
    }

    #[test]
    fn parses_a_full_command_line() {
        let o = CliOptions::parse(&[
            "--scene", "Clock", "--set", "MessageText=a=b", "--shot", "x.png", "--size", "640x360", "--at", "12.5",
            "--config", "c.json",
        ])
        .unwrap();
        assert_eq!(o.mode, RunMode::Shot);
        assert_eq!(o.sets, [("Scene".to_string(), "Clock".to_string()), ("MessageText".to_string(), "a=b".to_string())]);
        assert_eq!(o.shot_size, (640, 360));
        assert_eq!(o.shot_at, 12.5);
        assert_eq!(o.config, Some(PathBuf::from("c.json")));
        assert_eq!(o.shot_path, PathBuf::from("x.png"));
    }

    #[test]
    fn rejects_bad_arguments() {
        let cases: [&[&str]; 6] =
            [&["--bogus"], &["--set"], &["--set", "novalue"], &["--size", "big"], &["--size", "0x10"], &["--at", "soon"]];
        for args in cases {
            assert!(CliOptions::parse(args).is_err(), "{args:?}");
        }
    }
}
