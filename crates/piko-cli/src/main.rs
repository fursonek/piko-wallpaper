//! `piko`: command-line client for the Piko Wallpaper daemon.

mod app;
mod cli;
mod launch;
mod output;

use std::io::Write;
use std::process::ExitCode;

use clap::Parser;

use crate::app::{App, Connector, Daemon, NotRunning};
use crate::cli::Cli;

fn connect() -> anyhow::Result<Box<dyn Daemon>> {
    match piko_ipc::Client::connect() {
        Ok(client) => Ok(Box::new(client)),
        // Connecting only fails when nothing listens on the socket.
        Err(_) => Err(NotRunning.into()),
    }
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    let mut stdout = std::io::stdout().lock();
    let connector: Connector = Box::new(connect);
    let result = App::new(cli.json, &mut stdout, connector, Box::new(launch::launch))
        .run(cli.command)
        .and_then(|()| Ok(stdout.flush()?));

    match result {
        Ok(()) => ExitCode::SUCCESS,
        // `piko ls | head` closes the pipe early; that is not an error.
        Err(err)
            if err
                .downcast_ref::<std::io::Error>()
                .is_some_and(|e| e.kind() == std::io::ErrorKind::BrokenPipe) =>
        {
            ExitCode::SUCCESS
        }
        Err(err) => {
            eprintln!("error: {err:#}");
            if err.is::<NotRunning>() { ExitCode::from(3) } else { ExitCode::FAILURE }
        }
    }
}
