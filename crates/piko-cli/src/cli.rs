//! Command-line syntax.

use std::path::PathBuf;

use clap::{Parser, Subcommand};

const AFTER_HELP: &str = "\
Exit codes: 0 success, 1 error, 2 invalid usage, 3 daemon not running.

With --json every response from the daemon is printed on its own line, exactly as received,
so the output can be piped into tools such as jq.";

#[derive(Debug, Parser)]
#[command(
    name = "piko",
    version,
    about = "Control the Piko Wallpaper daemon",
    after_help = AFTER_HELP,
    propagate_version = true
)]
pub struct Cli {
    /// Print raw daemon responses as JSON, one object per line.
    #[arg(long, global = true)]
    pub json: bool,

    #[command(subcommand)]
    pub command: Command,
}

#[derive(Debug, Clone, PartialEq, Eq, Subcommand)]
pub enum Command {
    /// Show the daemon version, playback state and monitors.
    Status,

    /// List installed wallpapers.
    #[command(visible_alias = "ls")]
    List,

    /// Show a wallpaper. Accepts an installed wallpaper id, or a path to a media file or
    /// wallpaper folder, which is imported first.
    Set {
        /// Wallpaper id, or path to a file or folder.
        wallpaper: String,
        /// Only change this monitor (see `piko status`). Default: every monitor.
        #[arg(short, long, value_name = "ID")]
        monitor: Option<String>,
    },

    /// Remove the wallpaper from the desktop.
    Clear {
        /// Only clear this monitor. Default: every monitor.
        #[arg(short, long, value_name = "ID")]
        monitor: Option<String>,
    },

    /// Choose how wallpapers are fitted to the screen.
    Fit {
        /// cover (fill, cropping if needed), contain (letterbox), stretch or center.
        #[arg(value_parser = ["cover", "contain", "stretch", "center"])]
        mode: String,
        /// Only change this monitor. Default: every monitor.
        #[arg(short, long, value_name = "ID")]
        monitor: Option<String>,
    },

    /// Import media files or wallpaper folders into the library.
    Import {
        /// Files (image, video, shader, HTML) or folders containing a wallpaper.toml.
        #[arg(required = true, value_name = "PATH")]
        paths: Vec<PathBuf>,
    },

    /// Delete a wallpaper from the library.
    #[command(visible_alias = "rm")]
    Remove {
        /// Wallpaper id.
        wallpaper: String,
    },

    /// Pause every wallpaper.
    Pause,

    /// Resume playback after `piko pause`.
    Resume,

    /// Pause when playing, resume when paused.
    Toggle,

    /// Show or hide the clock drawn over the wallpaper. Its look is set in the app.
    Clock {
        #[arg(value_parser = ["on", "off", "toggle"])]
        state: String,
    },

    /// Switch to the next wallpaper of the playlist now.
    Next,

    /// Change the wallpaper by itself every so often. Which wallpapers take part is chosen
    /// in the app; with none chosen, the whole library does.
    Playlist {
        #[arg(value_parser = ["on", "off", "toggle"])]
        state: String,
        /// Minutes each wallpaper stays, 1 to 1440.
        #[arg(long, value_name = "MINUTES", value_parser = clap::value_parser!(u32).range(1..=1440))]
        every: Option<u32>,
        /// Pick the next wallpaper at random.
        #[arg(long, overrides_with = "in_order")]
        shuffle: bool,
        /// Go through the playlist in order.
        #[arg(long)]
        in_order: bool,
    },

    /// Show or change the settings a wallpaper offers, such as its speed or colours.
    #[command(visible_alias = "props")]
    Prop {
        /// Wallpaper id.
        wallpaper: String,
        /// Property to change. Without it, the wallpaper's properties are listed.
        name: Option<String>,
        /// New value: a number, on or off, a #rrggbb colour, or one of the listed choices.
        value: Option<String>,
        /// Go back to the default, for one property or for all of them.
        #[arg(long, conflicts_with = "value")]
        reset: bool,
    },

    /// Inspect the configuration.
    Config {
        #[command(subcommand)]
        action: ConfigCommand,
    },

    /// Start the daemon in the background if it is not running.
    Start,

    /// Ask the daemon to shut down.
    #[command(visible_alias = "stop")]
    Quit,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Subcommand)]
pub enum ConfigCommand {
    /// Print the path of config.toml.
    Path,
    /// Print the effective configuration as TOML.
    Show,
}

#[cfg(test)]
mod tests {
    use clap::CommandFactory;

    use super::*;

    fn parse(args: &[&str]) -> Result<Cli, clap::Error> {
        Cli::try_parse_from(std::iter::once("piko").chain(args.iter().copied()))
    }

    #[test]
    fn definition_is_valid() {
        Cli::command().debug_assert();
    }

    #[test]
    fn parses_commands_and_aliases() {
        assert_eq!(parse(&["status"]).unwrap().command, Command::Status);
        assert_eq!(parse(&["ls"]).unwrap().command, Command::List);
        assert_eq!(parse(&["list"]).unwrap().command, Command::List);
        assert_eq!(
            parse(&["rm", "local.clip"]).unwrap().command,
            Command::Remove { wallpaper: "local.clip".into() }
        );
        assert_eq!(parse(&["stop"]).unwrap().command, Command::Quit);
        assert_eq!(
            parse(&["config", "path"]).unwrap().command,
            Command::Config { action: ConfigCommand::Path }
        );
    }

    #[test]
    fn json_flag_is_global() {
        let before = parse(&["--json", "set", "a", "--monitor", "m1"]).unwrap();
        let after = parse(&["set", "a", "-m", "m1", "--json"]).unwrap();
        for cli in [before, after] {
            assert!(cli.json);
            assert_eq!(
                cli.command,
                Command::Set { wallpaper: "a".into(), monitor: Some("m1".into()) }
            );
        }
        assert!(!parse(&["status"]).unwrap().json);
    }

    #[test]
    fn rejects_invalid_usage() {
        assert!(parse(&[]).is_err());
        assert!(parse(&["import"]).is_err());
        assert!(parse(&["set"]).is_err());
        assert!(parse(&["config"]).is_err());
        assert!(parse(&["frobnicate"]).is_err());
    }

    #[test]
    fn import_takes_many_paths() {
        let cli = parse(&["import", "a.mp4", "dir"]).unwrap();
        assert_eq!(cli.command, Command::Import { paths: vec!["a.mp4".into(), "dir".into()] });
    }
}
