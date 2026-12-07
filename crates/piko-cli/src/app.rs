//! Command execution, independent of the real transport so it can be tested.

use std::fmt;
use std::io::Write;
use std::path::{Path, PathBuf};

use anyhow::{Context, bail};
use piko_core::manifest::is_valid_id;
use piko_core::{Config, WallpaperEntry, WallpaperKind, paths};
use piko_ipc::{PROTOCOL_VERSION, Request, Response};

use crate::cli::{Command, ConfigCommand};
use crate::output::{self, sanitize};

/// Anything that can answer protocol requests: the real [`piko_ipc::Client`] or a test fake.
pub trait Daemon {
    fn request(&mut self, request: &Request) -> anyhow::Result<Response>;
}

impl Daemon for piko_ipc::Client {
    fn request(&mut self, request: &Request) -> anyhow::Result<Response> {
        piko_ipc::Client::request(self, request)
    }
}

/// The daemon is not running (no one listens on the IPC socket).
#[derive(Debug)]
pub struct NotRunning;

impl fmt::Display for NotRunning {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("the Piko Wallpaper daemon is not running (start it with `piko start`)")
    }
}

impl std::error::Error for NotRunning {}

/// The daemon answered with [`Response::Error`].
#[derive(Debug)]
pub struct DaemonError(pub String);

impl fmt::Display for DaemonError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&sanitize(&self.0))
    }
}

impl std::error::Error for DaemonError {}

/// Opens a connection to the daemon. Must return [`NotRunning`] when nobody is listening.
pub type Connector = Box<dyn FnMut() -> anyhow::Result<Box<dyn Daemon>>>;

/// Starts the daemon process (only used by `piko start`).
pub type Launcher = Box<dyn FnMut(&mut Connector) -> anyhow::Result<u32>>;

pub struct App<'a> {
    json: bool,
    out: &'a mut dyn Write,
    connector: Connector,
    launcher: Launcher,
    conn: Option<Box<dyn Daemon>>,
}

impl<'a> App<'a> {
    pub fn new(
        json: bool,
        out: &'a mut dyn Write,
        connector: Connector,
        launcher: Launcher,
    ) -> Self {
        Self { json, out, connector, launcher, conn: None }
    }

    pub fn run(&mut self, command: Command) -> anyhow::Result<()> {
        match command {
            Command::Status => self.status(),
            Command::List => self.list(),
            Command::Set { wallpaper, monitor } => self.set(&wallpaper, monitor),
            Command::Clear { monitor } => self.clear(monitor),
            Command::Fit { mode, monitor } => self.fit(&mode, monitor),
            Command::Import { paths } => self.import_all(&paths),
            Command::Remove { wallpaper } => self.remove(wallpaper),
            Command::Pause => self.pause(true),
            Command::Resume => self.pause(false),
            Command::Toggle => self.toggle(),
            Command::Clock { state } => self.clock(&state),
            Command::Next => self.next(),
            Command::Playlist { state, every, shuffle, in_order } => {
                self.playlist(&state, every, shuffle, in_order)
            }
            Command::Prop { wallpaper, name, value, reset } => {
                self.prop(wallpaper, name, value, reset)
            }
            Command::Config { action: ConfigCommand::Path } => self.config_path(),
            Command::Config { action: ConfigCommand::Show } => self.config_show(),
            Command::Start => self.start(),
            Command::Quit => self.quit(),
        }
    }

    // ---- transport helpers -------------------------------------------------------------

    fn daemon(&mut self) -> anyhow::Result<&mut dyn Daemon> {
        if self.conn.is_none() {
            self.conn = Some((self.connector)()?);
        }
        Ok(self.conn.as_deref_mut().expect("connected above"))
    }

    /// Sends a request whose answer is part of the command's output: in JSON mode it is
    /// printed verbatim. Error responses become [`DaemonError`].
    fn call(&mut self, request: Request) -> anyhow::Result<Response> {
        let response = self.daemon()?.request(&request)?;
        if self.json {
            writeln!(self.out, "{}", serde_json::to_string(&response)?)?;
        }
        match response {
            Response::Error { message } => Err(DaemonError(message).into()),
            response => Ok(response),
        }
    }

    /// Like [`App::call`], but never printed (internal lookups).
    fn call_quiet(&mut self, request: Request) -> anyhow::Result<Response> {
        match self.daemon()?.request(&request)? {
            Response::Error { message } => Err(DaemonError(message).into()),
            response => Ok(response),
        }
    }

    /// Prints a human-readable message (suppressed in JSON mode).
    fn say(&mut self, text: impl AsRef<str>) -> anyhow::Result<()> {
        if !self.json {
            let text = text.as_ref();
            self.out.write_all(text.as_bytes())?;
            if !text.ends_with('\n') {
                self.out.write_all(b"\n")?;
            }
        }
        Ok(())
    }

    // ---- commands ----------------------------------------------------------------------

    fn status(&mut self) -> anyhow::Result<()> {
        let Response::Status(status) = self.call(Request::Status)? else {
            return Err(unexpected("status"));
        };
        if status.protocol != PROTOCOL_VERSION {
            eprintln!(
                "warning: daemon speaks protocol {}, this piko speaks {PROTOCOL_VERSION}; \
                 update the older one",
                status.protocol
            );
        }
        self.say(output::format_status(&status))
    }

    fn list(&mut self) -> anyhow::Result<()> {
        let Response::Wallpapers(list) = self.call(Request::ListWallpapers)? else {
            return Err(unexpected("wallpaper list"));
        };
        self.say(output::format_list(&list))
    }

    fn set(&mut self, target: &str, monitor: Option<String>) -> anyhow::Result<()> {
        let (id, by_id) = match resolve_target(target)? {
            Target::Id(id) => (id, true),
            Target::Path(path) => (self.import_one(&path)?.manifest.id, false),
        };
        let where_ = output::monitor_phrase(monitor.as_deref());
        let result = self.call(Request::SetWallpaper { wallpaper: id.clone(), monitor });
        if let Err(err) = result {
            // Only an unknown id that looks like a file name gets the hint; real daemon errors
            // (a shader that does not compile, an unsupported type) must reach the user as-is.
            let unknown = by_id && err.is::<DaemonError>() && err.to_string().contains("unknown");
            return Err(match media_hint(target) {
                Some(message) if unknown => anyhow::anyhow!(message),
                _ => err,
            });
        }
        self.say(format!("Set {} {where_}.", sanitize(&id)))
    }

    fn clear(&mut self, monitor: Option<String>) -> anyhow::Result<()> {
        let where_ = output::monitor_phrase(monitor.as_deref());
        self.call(Request::ClearWallpaper { monitor })?;
        self.say(format!("Cleared the wallpaper {where_}."))
    }

    fn fit(&mut self, mode: &str, monitor: Option<String>) -> anyhow::Result<()> {
        let fit = match mode {
            "contain" => piko_core::FitMode::Contain,
            "stretch" => piko_core::FitMode::Stretch,
            "center" => piko_core::FitMode::Center,
            _ => piko_core::FitMode::Cover,
        };
        let where_ = output::monitor_phrase(monitor.as_deref());
        self.call(Request::SetFit { fit, monitor })?;
        self.say(format!("Fit set to {mode} {where_}."))
    }

    fn import_all(&mut self, paths: &[PathBuf]) -> anyhow::Result<()> {
        let mut failed = 0;
        for path in paths {
            if let Err(err) = self.import_one(path) {
                // Without a connection nothing else can succeed either.
                if err.is::<NotRunning>() {
                    return Err(err);
                }
                eprintln!("error: {err:#}");
                failed += 1;
            }
        }
        match failed {
            0 => Ok(()),
            n if n == paths.len() => bail!("nothing was imported"),
            n => bail!("{n} of {} imports failed", paths.len()),
        }
    }

    fn import_one(&mut self, path: &Path) -> anyhow::Result<WallpaperEntry> {
        let abs = absolute_existing(path)?;
        let response = self
            .call(Request::Import { path: abs.clone() })
            .with_context(|| format!("cannot import {}", path.display()))?;
        let Response::Wallpaper(entry) = response else {
            return Err(unexpected("imported wallpaper"));
        };
        self.say(format!(
            "Imported {} as {} ({}).",
            path.display(),
            sanitize(entry.id()),
            output::kind_name(entry.manifest.kind)
        ))?;
        Ok(*entry)
    }

    fn remove(&mut self, wallpaper: String) -> anyhow::Result<()> {
        let message = format!("Removed {}.", sanitize(&wallpaper));
        self.call(Request::Remove { wallpaper })?;
        self.say(message)
    }

    fn pause(&mut self, pause: bool) -> anyhow::Result<()> {
        if pause {
            self.call(Request::Pause)?;
            self.say("Paused.")
        } else {
            self.call(Request::Resume)?;
            self.say("Resumed.")
        }
    }

    fn toggle(&mut self) -> anyhow::Result<()> {
        let Response::Status(status) = self.call_quiet(Request::Status)? else {
            return Err(unexpected("status"));
        };
        self.pause(!status.paused)
    }

    fn clock(&mut self, state: &str) -> anyhow::Result<()> {
        // Only the switch changes; position, style and the rest stay as configured.
        let Response::Config(config) = self.call_quiet(Request::GetConfig)? else {
            return Err(unexpected("config"));
        };
        let mut clock = config.clock;
        clock.enabled = match state {
            "on" => true,
            "off" => false,
            _ => !clock.enabled,
        };
        let enabled = clock.enabled;
        self.call(Request::SetClock { clock })?;
        self.say(if enabled { "Clock shown." } else { "Clock hidden." })
    }

    fn next(&mut self) -> anyhow::Result<()> {
        self.call(Request::NextWallpaper)?;
        let Response::Status(status) = self.call_quiet(Request::Status)? else {
            return Err(unexpected("status"));
        };
        match status.monitors.iter().find_map(|monitor| monitor.wallpaper.as_deref()) {
            Some(wallpaper) => self.say(format!("Now showing {}.", sanitize(wallpaper))),
            None => self.say("Switched."),
        }
    }

    fn playlist(
        &mut self,
        state: &str,
        every: Option<u32>,
        shuffle: bool,
        in_order: bool,
    ) -> anyhow::Result<()> {
        use piko_core::RotationMode;
        // Only what was asked for changes; the list of wallpapers and the schedule stay.
        let Response::Config(config) = self.call_quiet(Request::GetConfig)? else {
            return Err(unexpected("config"));
        };
        let mut rotation = config.rotation;
        let on = match state {
            "on" => true,
            "off" => false,
            _ => rotation.mode != RotationMode::Playlist,
        };
        if on {
            rotation.mode = RotationMode::Playlist;
        } else if rotation.mode == RotationMode::Playlist {
            rotation.mode = RotationMode::Off;
        }
        if let Some(minutes) = every {
            rotation.interval_minutes = minutes;
        }
        if shuffle {
            rotation.shuffle = true;
        } else if in_order {
            rotation.shuffle = false;
        }
        let summary = if on {
            let minutes = rotation.interval_minutes;
            let unit = if minutes == 1 { "minute" } else { "minutes" };
            let order = if rotation.shuffle { "at random" } else { "in order" };
            format!("Playlist on: a new wallpaper every {minutes} {unit}, {order}.")
        } else {
            "Playlist off.".to_owned()
        };
        self.call(Request::SetRotation { rotation })?;
        self.say(summary)
    }

    fn prop(
        &mut self,
        wallpaper: String,
        name: Option<String>,
        value: Option<String>,
        reset: bool,
    ) -> anyhow::Result<()> {
        if reset {
            let message = match &name {
                Some(name) => format!("{} is back at its default.", sanitize(name)),
                None => format!("{} is back at its defaults.", sanitize(&wallpaper)),
            };
            self.call(match name {
                Some(name) => Request::SetProperty { wallpaper, name, value: None },
                None => Request::ResetProperties { wallpaper },
            })?;
            return self.say(message);
        }

        let Response::Wallpapers(list) = self.call_quiet(Request::ListWallpapers)? else {
            return Err(unexpected("wallpaper list"));
        };
        let Some(entry) = list.into_iter().find(|entry| entry.id() == wallpaper) else {
            bail!("unknown wallpaper `{}` (see `piko list`)", sanitize(&wallpaper));
        };
        let properties = &entry.manifest.properties;

        if let (Some(name), Some(text)) = (&name, &value) {
            let Some(property) = properties.get(name) else {
                bail!(
                    "`{}` has no property `{}` (see `piko prop {0}`)",
                    sanitize(&wallpaper),
                    sanitize(name)
                );
            };
            let Some(value) = property.accept_text(text) else {
                bail!(
                    "`{}` is not a valid value for {}; expected {}",
                    sanitize(text),
                    sanitize(name),
                    output::property_hint(property)
                );
            };
            let message =
                format!("{} = {}", sanitize(name), sanitize(&output::property_text(&value)));
            self.call(Request::SetProperty { wallpaper, name: name.clone(), value: Some(value) })?;
            return self.say(message);
        }

        let Response::Config(config) = self.call_quiet(Request::GetConfig)? else {
            return Err(unexpected("config"));
        };
        let stored = config.properties.get(entry.id());
        if let Some(name) = &name
            && !properties.contains_key(name)
        {
            bail!(
                "`{}` has no property `{}` (see `piko prop {0}`)",
                sanitize(&wallpaper),
                sanitize(name)
            );
        }
        let shown: Vec<_> = properties
            .iter()
            .filter(|(key, _)| name.as_ref().is_none_or(|name| name == *key))
            .map(|(key, property)| {
                (key.as_str(), property, property.current(stored.and_then(|v| v.get(key))))
            })
            .collect();
        if self.json {
            let values: serde_json::Map<String, serde_json::Value> = shown
                .iter()
                .map(|(key, _, value)| Ok(((*key).to_owned(), serde_json::to_value(value)?)))
                .collect::<anyhow::Result<_>>()?;
            writeln!(
                self.out,
                "{}",
                serde_json::json!({ "wallpaper": entry.id(), "properties": values })
            )?;
            return Ok(());
        }
        self.say(output::format_properties(&entry.manifest.name, &shown))
    }

    fn config_path(&mut self) -> anyhow::Result<()> {
        let path = paths::config_file();
        if self.json {
            writeln!(self.out, "{}", serde_json::json!({ "path": path }))?;
            Ok(())
        } else {
            self.say(path.display().to_string())
        }
    }

    fn config_show(&mut self) -> anyhow::Result<()> {
        let config = match self.call(Request::GetConfig) {
            Ok(Response::Config(config)) => *config,
            Ok(_) => return Err(unexpected("config")),
            Err(err) if err.is::<NotRunning>() => {
                // Still useful offline: show what the daemon would load.
                let path = paths::config_file();
                eprintln!("note: daemon not running, showing {}", path.display());
                let config = Config::load(&path)
                    .with_context(|| format!("cannot read {}", path.display()))?;
                if self.json {
                    let response = Response::Config(Box::new(config));
                    writeln!(self.out, "{}", serde_json::to_string(&response)?)?;
                    return Ok(());
                }
                config
            }
            Err(err) => return Err(err),
        };
        self.say(toml::to_string_pretty(&config)?)
    }

    fn start(&mut self) -> anyhow::Result<()> {
        match (self.connector)() {
            Ok(_) => {
                if self.json {
                    writeln!(self.out, "{}", serde_json::json!({ "started": false }))?;
                }
                return self.say("The daemon is already running.");
            }
            Err(err) if err.is::<NotRunning>() => {}
            Err(err) => return Err(err),
        }
        let pid = (self.launcher)(&mut self.connector)?;
        if self.json {
            writeln!(self.out, "{}", serde_json::json!({ "started": true, "pid": pid }))?;
        }
        self.say(format!("Started the daemon (pid {pid})."))
    }

    fn quit(&mut self) -> anyhow::Result<()> {
        match self.call(Request::Shutdown) {
            Ok(_) => self.say("The daemon is shutting down."),
            Err(err) if err.is::<NotRunning>() => {
                if self.json {
                    writeln!(self.out, "{}", serde_json::to_string(&Response::Ok)?)?;
                }
                self.say("The daemon is not running.")
            }
            // A daemon may exit before its reply is flushed; that still counts as success.
            Err(err) if !err.is::<DaemonError>() && (self.connector)().is_err() => {
                self.say("The daemon is shutting down.")
            }
            Err(err) => Err(err),
        }
    }
}

fn unexpected(what: &str) -> anyhow::Error {
    anyhow::anyhow!("unexpected response from the daemon (expected {what})")
}

/// What `piko set` was asked to show.
#[derive(Debug, PartialEq, Eq)]
pub enum Target {
    Id(String),
    Path(PathBuf),
}

/// An existing file or folder wins; otherwise the argument must look like a wallpaper id.
pub fn resolve_target(arg: &str) -> anyhow::Result<Target> {
    let path = Path::new(arg);
    if path.exists() {
        return Ok(Target::Path(absolute_existing(path)?));
    }
    if is_valid_id(arg) {
        return Ok(Target::Id(arg.to_owned()));
    }
    if arg.contains(['/', '\\']) || path.is_absolute() {
        bail!("{arg}: no such file or folder");
    }
    bail!("`{arg}` is neither an existing file or folder nor a valid wallpaper id")
}

/// A clearer message when an unknown id looks like a media file name the user mistyped.
fn media_hint(arg: &str) -> Option<String> {
    let ext = Path::new(arg).extension()?.to_str()?;
    WallpaperKind::from_extension(ext)
        .map(|_| format!("`{arg}` is neither an installed wallpaper nor an existing file"))
}

/// Resolves a path against the current directory (the daemon runs elsewhere) after checking
/// that it exists.
pub fn absolute_existing(path: &Path) -> anyhow::Result<PathBuf> {
    if !path.exists() {
        bail!("{}: no such file or folder", path.display());
    }
    std::path::absolute(path).with_context(|| format!("cannot resolve {}", path.display()))
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::collections::VecDeque;
    use std::rc::Rc;

    use piko_ipc::Status;

    use super::*;
    use crate::output::tests::{entry, monitor};

    #[derive(Default)]
    struct Log {
        requests: Vec<Request>,
        responses: VecDeque<Response>,
    }

    struct Fake(Rc<RefCell<Log>>);

    impl Daemon for Fake {
        fn request(&mut self, request: &Request) -> anyhow::Result<Response> {
            let mut log = self.0.borrow_mut();
            log.requests.push(request.clone());
            log.responses.pop_front().context("fake: no response queued")
        }
    }

    struct Harness {
        log: Option<Rc<RefCell<Log>>>,
        out: Vec<u8>,
    }

    impl Harness {
        /// A running fake daemon that will answer with `responses` in order.
        fn running(responses: Vec<Response>) -> Self {
            let log = Log { responses: responses.into(), ..Default::default() };
            Self { log: Some(Rc::new(RefCell::new(log))), out: Vec::new() }
        }

        fn stopped() -> Self {
            Self { log: None, out: Vec::new() }
        }

        fn run(&mut self, json: bool, command: Command) -> anyhow::Result<String> {
            let (result, out) = self.run_full(json, command);
            result.map(|()| out)
        }

        /// Runs a command and returns its result together with everything it printed.
        fn run_full(&mut self, json: bool, command: Command) -> (anyhow::Result<()>, String) {
            let log = self.log.clone();
            let connector: Connector = Box::new(move || match &log {
                Some(log) => Ok(Box::new(Fake(log.clone())) as Box<dyn Daemon>),
                None => Err(NotRunning.into()),
            });
            let launcher: Launcher = Box::new(|_| Ok(42));
            self.out.clear();
            let result = App::new(json, &mut self.out, connector, launcher).run(command);
            (result, String::from_utf8(self.out.clone()).unwrap())
        }

        fn requests(&self) -> Vec<Request> {
            self.log.as_ref().map(|l| l.borrow().requests.clone()).unwrap_or_default()
        }
    }

    fn status(paused: bool) -> Response {
        Response::Status(Status {
            version: "0.1.0".into(),
            protocol: PROTOCOL_VERSION,
            paused,
            monitors: vec![monitor("m1", true, None)],
        })
    }

    #[test]
    fn list_prints_table() {
        let mut h = Harness::running(vec![Response::Wallpapers(vec![entry("a.b", "A", "image")])]);
        let out = h.run(false, Command::List).unwrap();
        assert!(out.starts_with("ID   NAME  TYPE"));
        assert_eq!(h.requests(), vec![Request::ListWallpapers]);
    }

    fn rain() -> WallpaperEntry {
        let manifest = piko_core::Manifest::parse(
            r##"
spec = 1
id = "piko.rain"
name = "Rain"
type = "shader"
entry = "main.wgsl"

[properties.speed]
type = "slider"
label = "Speed"
min = 0.1
max = 3.0
default = 1.0

[properties.tint]
type = "color"
label = "Tint"
default = "#88AAFF"

[properties.mode]
type = "select"
label = "Mode"
options = ["drizzle", "storm"]
default = "drizzle"
"##,
        )
        .unwrap();
        WallpaperEntry { manifest, dir: "C:/lib/piko.rain".into() }
    }

    fn prop(name: Option<&str>, value: Option<&str>, reset: bool) -> Command {
        Command::Prop {
            wallpaper: "piko.rain".into(),
            name: name.map(Into::into),
            value: value.map(Into::into),
            reset,
        }
    }

    #[test]
    fn prop_lists_values_in_effect() {
        let mut config = Config::default();
        config.set_property(&rain().manifest, "speed", Some(&toml::Value::Float(2.5))).unwrap();
        let responses =
            vec![Response::Wallpapers(vec![rain()]), Response::Config(Box::new(config))];
        let mut h = Harness::running(responses.clone());
        let out = h.run(false, prop(None, None, false)).unwrap();
        assert_eq!(
            out,
            "Rain

\
             NAME   VALUE    ALLOWED         LABEL
\
             mode   drizzle  drizzle, storm  Mode
\
             speed  2.5      0.1 to 3        Speed
\
             tint   #88aaff  #rrggbb         Tint
"
        );

        let mut h = Harness::running(responses);
        let out = h.run(true, prop(Some("speed"), None, false)).unwrap();
        assert_eq!(out, "{\"properties\":{\"speed\":2.5},\"wallpaper\":\"piko.rain\"}\n");
    }

    #[test]
    fn prop_checks_the_value_before_sending_it() {
        let mut h = Harness::running(vec![Response::Wallpapers(vec![rain()]), Response::Ok]);
        let out = h.run(false, prop(Some("speed"), Some("9"), false)).unwrap();
        assert_eq!(out, "speed = 3\n");
        assert_eq!(
            h.requests()[1],
            Request::SetProperty {
                wallpaper: "piko.rain".into(),
                name: "speed".into(),
                value: Some(toml::Value::Float(3.0)),
            }
        );

        let mut h = Harness::running(vec![Response::Wallpapers(vec![rain()])]);
        let err = h.run(false, prop(Some("mode"), Some("hail"), false)).unwrap_err();
        assert_eq!(
            err.to_string(),
            "`hail` is not a valid value for mode; expected drizzle, storm"
        );
        assert_eq!(h.requests().len(), 1);
    }

    #[test]
    fn prop_reset_needs_no_lookup() {
        let mut h = Harness::running(vec![Response::Ok]);
        let out = h.run(false, prop(None, None, true)).unwrap();
        assert_eq!(out, "piko.rain is back at its defaults.\n");
        assert_eq!(h.requests(), vec![Request::ResetProperties { wallpaper: "piko.rain".into() }]);
    }

    #[test]
    fn json_mode_prints_raw_responses() {
        let mut h = Harness::running(vec![status(false)]);
        let out = h.run(true, Command::Status).unwrap();
        let parsed: Response = serde_json::from_str(out.trim()).unwrap();
        assert_eq!(parsed, status(false));
        assert_eq!(out.lines().count(), 1);
    }

    #[test]
    fn toggle_flips_pause_state_and_hides_lookup_in_json() {
        let mut h = Harness::running(vec![status(false), Response::Ok]);
        let out = h.run(true, Command::Toggle).unwrap();
        assert_eq!(h.requests(), vec![Request::Status, Request::Pause]);
        assert_eq!(out, "{\"result\":\"ok\"}\n");

        let mut h = Harness::running(vec![status(true), Response::Ok]);
        assert_eq!(h.run(false, Command::Toggle).unwrap(), "Resumed.\n");
        assert_eq!(h.requests(), vec![Request::Status, Request::Resume]);
    }

    #[test]
    fn clock_switch_keeps_the_other_settings() {
        use piko_core::config::{Clock, ClockPosition};
        let mut config = piko_core::Config::default();
        config.clock.position = ClockPosition::BottomRight;
        let mut h = Harness::running(vec![Response::Config(Box::new(config)), Response::Ok]);
        let cmd = Command::Clock { state: "toggle".into() };
        assert_eq!(
            h.run(false, cmd).unwrap(),
            "Clock shown.
"
        );
        let expected =
            Clock { enabled: true, position: ClockPosition::BottomRight, ..Default::default() };
        assert_eq!(h.requests(), vec![Request::GetConfig, Request::SetClock { clock: expected }]);
    }

    #[test]
    fn playlist_switch_keeps_the_list() {
        use piko_core::{Rotation, RotationMode};
        let mut config = piko_core::Config::default();
        config.rotation.wallpapers = vec!["a".into(), "b".into()];
        let mut h = Harness::running(vec![Response::Config(Box::new(config)), Response::Ok]);
        let cmd = Command::Playlist {
            state: "on".into(),
            every: Some(5),
            shuffle: true,
            in_order: false,
        };
        assert_eq!(
            h.run(false, cmd).unwrap(),
            "Playlist on: a new wallpaper every 5 minutes, at random.
"
        );
        let expected = Rotation {
            mode: RotationMode::Playlist,
            wallpapers: vec!["a".into(), "b".into()],
            interval_minutes: 5,
            shuffle: true,
            ..Default::default()
        };
        assert_eq!(
            h.requests(),
            vec![Request::GetConfig, Request::SetRotation { rotation: expected }]
        );
    }

    #[test]
    fn next_says_what_is_shown() {
        let mut h = Harness::running(vec![Response::Ok, status(false)]);
        let out = h.run(false, Command::Next).unwrap();
        assert!(
            out.starts_with("Now showing ")
                || out
                    == "Switched.
",
            "{out}"
        );
        assert_eq!(h.requests(), vec![Request::NextWallpaper, Request::Status]);
    }

    #[test]
    fn set_by_id() {
        let mut h = Harness::running(vec![Response::Ok]);
        let cmd = Command::Set { wallpaper: "local.clip".into(), monitor: Some("m2".into()) };
        assert_eq!(h.run(false, cmd).unwrap(), "Set local.clip on monitor m2.\n");
        assert_eq!(
            h.requests(),
            vec![Request::SetWallpaper {
                wallpaper: "local.clip".into(),
                monitor: Some("m2".into())
            }]
        );
    }

    #[test]
    fn set_by_path_imports_first_with_absolute_path() {
        // The crate manifest is a file that certainly exists, addressed relatively.
        let rel = PathBuf::from("Cargo.toml");
        let imported = entry("local.cargo", "Cargo", "image");
        let mut h = Harness::running(vec![Response::Wallpaper(Box::new(imported)), Response::Ok]);
        let cmd = Command::Set { wallpaper: "Cargo.toml".into(), monitor: None };
        let out = h.run(true, cmd).unwrap();
        assert_eq!(out.lines().count(), 2, "one JSON line per response");

        let requests = h.requests();
        let Request::Import { path } = &requests[0] else { panic!("{requests:?}") };
        assert!(path.is_absolute());
        assert_eq!(path, &std::path::absolute(&rel).unwrap());
        assert_eq!(
            requests[1],
            Request::SetWallpaper { wallpaper: "local.cargo".into(), monitor: None }
        );
    }

    #[test]
    fn daemon_errors_fail_the_command() {
        let mut h = Harness::running(vec![Response::error("unknown wallpaper `x`")]);
        let err = h.run(false, Command::Remove { wallpaper: "x".into() }).unwrap_err();
        assert!(err.is::<DaemonError>());
        assert_eq!(err.to_string(), "unknown wallpaper `x`");
    }

    #[test]
    fn json_mode_still_prints_error_responses() {
        let mut h = Harness::running(vec![Response::error("nope")]);
        let (result, out) = h.run_full(true, Command::Pause);
        assert!(result.is_err());
        assert_eq!(
            out,
            "{\"result\":\"error\",\"data\":{\"message\":\"nope\"}}
"
        );
    }

    #[test]
    fn not_running_is_reported() {
        let mut h = Harness::stopped();
        let err = h.run(false, Command::Status).unwrap_err();
        assert!(err.is::<NotRunning>());
        assert!(err.to_string().contains("piko start"));
    }

    #[test]
    fn quit_and_start_are_idempotent() {
        let mut h = Harness::stopped();
        assert_eq!(h.run(false, Command::Quit).unwrap(), "The daemon is not running.\n");
        assert_eq!(h.run(false, Command::Start).unwrap(), "Started the daemon (pid 42).\n");

        let mut h = Harness::running(vec![]);
        assert_eq!(h.run(false, Command::Start).unwrap(), "The daemon is already running.\n");
        assert!(h.requests().is_empty());
    }

    #[test]
    fn import_reports_missing_files_locally() {
        let mut h = Harness::running(vec![]);
        let cmd = Command::Import { paths: vec!["definitely/missing.mp4".into()] };
        let err = h.run(false, cmd).unwrap_err();
        assert_eq!(err.to_string(), "nothing was imported");
        assert!(h.requests().is_empty());
    }

    #[test]
    fn resolve_target_rules() {
        assert_eq!(
            resolve_target("com.example.neon").unwrap(),
            Target::Id("com.example.neon".into())
        );
        assert!(
            matches!(resolve_target("Cargo.toml").unwrap(), Target::Path(p) if p.is_absolute())
        );
        assert!(resolve_target("src").is_ok_and(|t| matches!(t, Target::Path(_))));
        let err = resolve_target("missing/clip.mp4").unwrap_err().to_string();
        assert!(err.contains("no such file"), "{err}");
        assert!(resolve_target("Not An Id").is_err());
    }

    #[test]
    fn unknown_media_name_gets_a_hint() {
        let mut h = Harness::running(vec![Response::error("unknown wallpaper `clip.mp4`")]);
        let cmd = Command::Set { wallpaper: "clip.mp4".into(), monitor: None };
        let err = h.run(false, cmd).unwrap_err();
        assert!(format!("{err:#}").contains("neither an installed wallpaper nor an existing file"));
    }
}
