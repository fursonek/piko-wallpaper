use std::io::{BufRead, BufReader, Write};

use anyhow::{Context, bail};
use interprocess::local_socket::{
    GenericNamespaced, ListenerOptions, Stream, ToNsName,
    traits::{ListenerExt as _, Stream as _},
};
use piko_core::paths::IPC_SOCKET_NAME;

use crate::{Request, Response};

/// The socket name: `PIKO_SOCKET_NAME` when set (isolated dev and test instances), else the
/// well-known default.
fn socket_name() -> String {
    std::env::var("PIKO_SOCKET_NAME").unwrap_or_else(|_| IPC_SOCKET_NAME.to_owned())
}

/// Blocking client connection to the daemon.
pub struct Client {
    reader: BufReader<Stream>,
}

impl Client {
    /// Connects to a running daemon. Fails when no daemon is listening.
    pub fn connect() -> anyhow::Result<Self> {
        let name = socket_name().to_ns_name::<GenericNamespaced>()?;
        let stream = Stream::connect(name).context("Piko Wallpaper daemon is not running")?;
        Ok(Self { reader: BufReader::new(stream) })
    }

    /// Sends a request and waits for the raw response (including [`Response::Error`]).
    pub fn request(&mut self, request: &Request) -> anyhow::Result<Response> {
        let mut line = serde_json::to_string(request)?;
        line.push('\n');
        self.reader.get_mut().write_all(line.as_bytes())?;
        self.reader.get_mut().flush()?;

        let mut reply = String::new();
        if self.reader.read_line(&mut reply)? == 0 {
            bail!("daemon closed the connection");
        }
        Ok(serde_json::from_str(&reply)?)
    }

    /// Like [`Client::request`], but turns [`Response::Error`] into an `Err`.
    pub fn call(&mut self, request: &Request) -> anyhow::Result<Response> {
        match self.request(request)? {
            Response::Error { message } => bail!(message),
            response => Ok(response),
        }
    }
}

/// Listens for clients and answers their requests with `handler`. Blocks forever; each
/// connection is served on its own thread. Fails immediately if another daemon already
/// owns the socket.
pub fn serve<H>(handler: H) -> anyhow::Result<()>
where
    H: Fn(Request) -> Response + Send + Sync + 'static,
{
    let name = socket_name().to_ns_name::<GenericNamespaced>()?;
    let listener = ListenerOptions::new()
        .name(name)
        .create_sync()
        .context("cannot create IPC socket (is another daemon running?)")?;
    let handler = std::sync::Arc::new(handler);

    for connection in listener.incoming() {
        let stream = match connection {
            Ok(stream) => stream,
            Err(err) => {
                tracing::warn!("IPC accept failed: {err}");
                continue;
            }
        };
        let handler = handler.clone();
        std::thread::Builder::new().name("piko-ipc-conn".into()).spawn(move || {
            if let Err(err) = serve_connection(stream, &*handler) {
                tracing::debug!("IPC connection ended: {err}");
            }
        })?;
    }
    Ok(())
}

fn serve_connection(
    stream: Stream,
    handler: &(dyn Fn(Request) -> Response + Send + Sync),
) -> anyhow::Result<()> {
    let mut reader = BufReader::new(stream);
    let mut line = String::new();
    loop {
        line.clear();
        if reader.read_line(&mut line)? == 0 {
            return Ok(());
        }
        let response = match serde_json::from_str::<Request>(&line) {
            Ok(request) => handler(request),
            Err(err) => Response::error(format!("malformed request: {err}")),
        };
        let mut reply = serde_json::to_string(&response)?;
        reply.push('\n');
        reader.get_mut().write_all(reply.as_bytes())?;
        reader.get_mut().flush()?;
    }
}
