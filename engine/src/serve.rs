// SPDX-License-Identifier: MIT
//! The program: listens, prints the handshake's line, serves until OpenTofu says it is done.

use std::{
    io::{self, Write},
    process::ExitCode,
    sync::Arc,
    time::Duration,
};

use serde_json::json;
use tokio::{
    io::{AsyncRead, AsyncWrite},
    net::TcpListener,
    sync::watch,
    task::JoinSet,
    time::timeout,
};
use tokio_rustls::TlsAcceptor;

use crate::{
    grpc::{self, Service},
    handshake,
    log::{Level, log},
    protocol::Plugin,
    provider::Provider,
};

/// How long the program stays without a connection: OpenTofu keeps one open all the time, so it is gone.
const ALONE: Duration = Duration::from_secs(120);

/// How long the connections have to end after the request to shut down.
const ENDING: Duration = Duration::from_secs(1);

/// The whole `main` of a provider. `address` is where configurations find it, such as `kernoid/kernoid`.
///
/// Without arguments it is what OpenTofu starts. With `--attach` it runs by itself, for a debugger or a test: it
/// prints a `TF_REATTACH_PROVIDERS` for the environment of `tofu`, which then uses this process – without TLS, on a
/// socket only this user can open – and ends with Ctrl-C.
pub async fn run<P: Provider>(plugin: Plugin<P>, address: &str) -> ExitCode {
    std::panic::set_hook(Box::new(|panic| {
        // Not the message: it may hold a value.
        let at = panic.location().map(ToString::to_string).unwrap_or_default();
        log(Level::Error, "the provider crashed; this is a bug in it", &[("at", &at)]);
    }));
    let mut arguments = std::env::args().skip(1);
    let result = match (arguments.next().as_deref(), arguments.next()) {
        (None, _) => start(plugin).await,
        (Some("--attach"), None) => attach(plugin, address).await,
        _ => Err("The only argument is --attach.".into()),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(why) => {
            eprintln!("{why}");
            ExitCode::FAILURE
        }
    }
}

async fn start<P: Provider>(plugin: Plugin<P>) -> Result<(), String> {
    let request = handshake::request(|name| std::env::var(name).ok())?;
    let (tls, certificate) = match request.client_certificate {
        Some(client) => {
            let (config, certificate) = handshake::tls(client)?;
            (Some(TlsAcceptor::from(Arc::new(config))), Some(certificate))
        }
        None => (None, None),
    };
    let listener = Listener::new(request.socket_dir, request.ports).await?;
    let (network, address) = listener.address();
    let line = handshake::line(network, &address, certificate.as_deref(), request.multiplex);
    let mut stdout = io::stdout();
    writeln!(stdout, "{line}").and_then(|()| stdout.flush()).map_err(|e| format!("writing the handshake: {e}"))?;
    // Ctrl-C reaches the whole group of processes. What it means for a request OpenTofu says itself (StopProvider).
    tokio::spawn(async { while tokio::signal::ctrl_c().await.is_ok() {} });
    serve(&listener, tls, Arc::new(plugin), watch::Sender::new(false), Some(ALONE)).await;
    Ok(())
}

async fn attach<P: Provider>(plugin: Plugin<P>, provider: &str) -> Result<(), String> {
    let listener = Listener::new(None, (0, 0)).await?;
    let (network, address) = listener.address();
    let attach = json!({ provider: {
        "Protocol": "grpc", "ProtocolVersion": handshake::PROTOCOL, "Pid": std::process::id(), "Test": true,
        "Addr": { "Network": network, "String": address },
    }});
    println!("TF_REATTACH_PROVIDERS='{attach}'");
    tokio::select! {
        () = serve(&listener, None, Arc::new(plugin), watch::Sender::new(false), None) => {}
        _ = tokio::signal::ctrl_c() => {}
    }
    Ok(())
}

/// Serves every connection. With `alone` it ends when asked to, or after that long without any; without it, `tofu`
/// comes and goes.
async fn serve<S: Service>(
    listener: &Listener,
    tls: Option<TlsAcceptor>,
    service: Arc<S>,
    shutdown: watch::Sender<bool>,
    alone: Option<Duration>,
) {
    let mut connections = JoinSet::new();
    let mut ending = shutdown.subscribe();
    loop {
        tokio::select! {
            accepted = listener.accept() => match accepted {
                Ok(io) => {
                    // One that is attached to is not ended by who leaves.
                    let shutdown = if alone.is_some() { shutdown.clone() } else { watch::Sender::new(false) };
                    connections.spawn(connection(io, tls.clone(), service.clone(), shutdown));
                }
                Err(error) => {
                    log(Level::Warn, "accepting a connection", &[("why", &error.to_string())]);
                    tokio::time::sleep(Duration::from_millis(100)).await;
                }
            },
            Some(_) = connections.join_next() => {}
            _ = ending.wait_for(|ending| *ending) => break,
            () = tokio::time::sleep(alone.unwrap_or_default()), if alone.is_some() && connections.is_empty() => {
                log(Level::Info, "nobody is connected any more", &[]);
                return;
            }
        }
    }
    let _ = timeout(ENDING, async { while connections.join_next().await.is_some() {} }).await;
}

async fn connection<S: Service>(
    io: Box<dyn Io>,
    tls: Option<TlsAcceptor>,
    service: Arc<S>,
    shutdown: watch::Sender<bool>,
) {
    let result = match tls {
        Some(tls) => match timeout(Duration::from_secs(10), tls.accept(io)).await {
            Ok(Ok(io)) => grpc::connection(io, service, shutdown).await,
            Ok(Err(error)) => return log(Level::Warn, "refused a connection", &[("why", &error.to_string())]),
            Err(_) => return log(Level::Warn, "refused a connection", &[("why", "it said nothing")]),
        },
        None => grpc::connection(io, service, shutdown).await,
    };
    if let Err(error) = result {
        log(Level::Debug, "a connection broke off", &[("why", &error.to_string())]);
    }
}

trait Io: AsyncRead + AsyncWrite + Unpin + Send {}
impl<T: AsyncRead + AsyncWrite + Unpin + Send> Io for T {}

/// A Unix socket in a directory of its own that only this user can enter, or – on Windows – a port of this computer.
enum Listener {
    #[cfg(unix)]
    Unix(tokio::net::UnixListener, std::path::PathBuf),
    #[cfg_attr(unix, allow(dead_code))]
    Tcp(TcpListener, u16),
}

impl Listener {
    #[cfg(unix)]
    async fn new(dir: Option<String>, _ports: (u16, u16)) -> Result<Self, String> {
        // A path of a socket has about 100 bytes at most; a temporary directory may be longer than that.
        let bases = dir.map_or_else(|| vec![std::env::temp_dir(), "/tmp".into()], |dir| vec![dir.into()]);
        let mut why = String::new();
        for base in bases {
            match Self::unix(base) {
                Ok(listener) => return Ok(listener),
                Err(error) => why = error.to_string(),
            }
        }
        Err(format!("listening on a socket: {why}"))
    }

    #[cfg(unix)]
    fn unix(base: std::path::PathBuf) -> io::Result<Self> {
        use std::os::unix::fs::DirBuilderExt;
        // Made anew or not at all: nobody can have put a directory there before.
        let mut attempt = 0;
        let dir = loop {
            let dir = base.join(format!("tofu-provider-{}-{attempt}", std::process::id()));
            match std::fs::DirBuilder::new().mode(0o700).create(&dir) {
                Ok(()) => break dir,
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists && attempt < 100 => attempt += 1,
                Err(error) => return Err(error),
            }
        };
        match tokio::net::UnixListener::bind(dir.join("s")) {
            Ok(listener) => Ok(Listener::Unix(listener, dir)),
            Err(error) => {
                let _ = std::fs::remove_dir(dir);
                Err(error)
            }
        }
    }

    #[cfg(not(unix))]
    async fn new(_dir: Option<String>, ports: (u16, u16)) -> Result<Self, String> {
        Self::tcp(ports).await
    }

    #[cfg_attr(unix, allow(dead_code))]
    async fn tcp((from, to): (u16, u16)) -> Result<Self, String> {
        for port in from..=to {
            if let Ok(listener) = TcpListener::bind(("127.0.0.1", port)).await
                && let Ok(address) = listener.local_addr()
            {
                return Ok(Listener::Tcp(listener, address.port()));
            }
        }
        Err(format!("no port from {from} to {to} is free"))
    }

    fn address(&self) -> (&'static str, String) {
        match self {
            #[cfg(unix)]
            Listener::Unix(_, dir) => ("unix", dir.join("s").display().to_string()),
            Listener::Tcp(_, port) => ("tcp", format!("127.0.0.1:{port}")),
        }
    }

    async fn accept(&self) -> io::Result<Box<dyn Io>> {
        Ok(match self {
            #[cfg(unix)]
            Listener::Unix(listener, _) => Box::new(listener.accept().await?.0),
            Listener::Tcp(listener, _) => Box::new(listener.accept().await?.0),
        })
    }
}

impl Drop for Listener {
    fn drop(&mut self) {
        #[cfg(unix)]
        if let Listener::Unix(_, dir) = self {
            let _ = std::fs::remove_file(dir.join("s"));
            let _ = std::fs::remove_dir(dir);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What Windows does, tested everywhere.
    #[tokio::test]
    async fn a_port_of_the_range() {
        let taken = Listener::tcp((0, 0)).await.unwrap();
        let (network, address) = taken.address();
        let port: u16 = address.strip_prefix("127.0.0.1:").unwrap().parse().unwrap();
        assert_eq!(network, "tcp");
        assert!(Listener::tcp((port, port)).await.is_err());
        let next = port.saturating_add(20);
        let (_, other) = Listener::tcp((port, next)).await.unwrap().address();
        assert!(other.starts_with("127.0.0.1:") && other != address);
        tokio::net::TcpStream::connect(address).await.unwrap();
        taken.accept().await.unwrap();
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn a_socket_nobody_else_reaches() {
        use std::os::unix::fs::PermissionsExt;
        // Too long for a socket: the next directory is tried.
        let long = std::env::temp_dir().join(format!("{}{}", "x".repeat(100), std::process::id()));
        std::fs::create_dir(&long).unwrap();
        assert!(Listener::unix(long.clone()).is_err());
        std::fs::remove_dir(long).expect("empty: nothing is left in it");
        let listener = Listener::new(None, (0, 0)).await.unwrap();
        let path = std::path::PathBuf::from(listener.address().1);
        let mode = std::fs::metadata(path.parent().unwrap()).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o700);
        drop(listener);
        assert!(!path.parent().unwrap().exists());
    }
}
