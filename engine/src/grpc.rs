// SPDX-License-Identifier: MIT
//! gRPC over HTTP/2 – the server side, as far as a plugin needs it: one request, one response, both uncompressed, and
//! the two streams of HashiCorp's go-plugin that stay open without a message.
//!
//! Beside the provider it answers go-plugin's own services: the health check, the controller that ends the process,
//! `StreamStdio` (a plugin that prints nothing has nothing to send; its log goes to stderr) and the broker (which
//! OpenTofu's providers do not use).

use std::{
    fmt::Display,
    future::{Future, poll_fn},
    pin::Pin,
    sync::Arc,
    time::Instant,
};

use bytes::{Buf, Bytes};
use h2::{RecvStream, SendStream, server::SendResponse};
use http::{HeaderMap, HeaderValue, Request, Response};
use kernoid_codec::protobuf::Writer;
use tokio::{
    io::{AsyncRead, AsyncWrite},
    sync::watch,
};

use crate::log::{Level, log};

/// The largest request taken; OpenTofu sets no limit, and a state of this size is none.
const MAX_REQUEST: usize = 256 << 20;

const PROVIDER: &str = "tfplugin6.Provider";

/// gRPC's status codes, those used here.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Code {
    Ok = 0,
    InvalidArgument = 3,
    ResourceExhausted = 8,
    Unimplemented = 12,
    Internal = 13,
}

/// Why a request got no answer. The message is shown and logged: it has no values in it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Status {
    pub code: Code,
    pub message: String,
}

impl Status {
    pub fn new(code: Code, message: impl Into<String>) -> Self {
        Self { code, message: message.into() }
    }

    pub fn invalid(message: impl Display) -> Self {
        Self::new(Code::InvalidArgument, message.to_string())
    }
}

/// What answers the provider's requests.
pub(crate) trait Service: Send + Sync + 'static {
    /// `cancel` is set to true when OpenTofu gives the request up.
    fn call(
        self: Arc<Self>,
        method: String,
        request: Vec<u8>,
        cancel: watch::Sender<bool>,
    ) -> Pin<Box<dyn Future<Output = Result<Vec<u8>, Status>> + Send>>;
}

/// Serves a connection until the other side closes it or `shutdown` turns true – which a request to shut down does.
pub(crate) async fn connection<S: Service>(
    io: impl AsyncRead + AsyncWrite + Unpin,
    service: Arc<S>,
    shutdown: watch::Sender<bool>,
) -> Result<(), h2::Error> {
    let mut connection = h2::server::Builder::new()
        .initial_window_size(1 << 20)
        .initial_connection_window_size(8 << 20)
        .max_header_list_size(64 << 10)
        .handshake::<_, Bytes>(io)
        .await?;
    let mut ending = shutdown.subscribe();
    let mut ends = false;
    loop {
        let accepted = tokio::select! {
            accepted = connection.accept() => accepted,
            _ = ending.wait_for(|ending| *ending), if !ends => {
                ends = true;
                connection.graceful_shutdown();
                continue;
            }
        };
        let Some(accepted) = accepted else { return Ok(()) };
        let (request, respond) = accepted?;
        tokio::spawn(stream(request, respond, service.clone(), shutdown.clone()));
    }
}

async fn stream<S: Service>(
    request: Request<RecvStream>,
    mut respond: SendResponse<Bytes>,
    service: Arc<S>,
    shutdown: watch::Sender<bool>,
) {
    let (head, body) = request.into_parts();
    let path = head.uri.path().to_owned();
    let grpc =
        head.headers.get(http::header::CONTENT_TYPE).is_some_and(|ty| ty.as_bytes().starts_with(b"application/grpc"));
    if head.method != http::Method::POST || !grpc {
        let mut response = Response::new(());
        *response.status_mut() = http::StatusCode::UNSUPPORTED_MEDIA_TYPE;
        let _ = respond.send_response(response, true);
        return;
    }
    let started = Instant::now();
    let (service_name, method) = path.trim_start_matches('/').split_once('/').unwrap_or_default();
    let result = match (service_name, method) {
        ("plugin.GRPCStdio", "StreamStdio") | ("plugin.GRPCBroker", "StartStream") => {
            // The answer's head at once, the end when the plugin ends; the broker's messages would be offers of
            // connections, which nobody makes.
            if let Ok(mut out) = respond.send_response(head_of_response(), false) {
                let mut ending = shutdown.subscribe();
                tokio::select! {
                    _ = ending.wait_for(|ending| *ending) => {}
                    _ = poll_fn(|cx| out.poll_reset(cx)) => return,
                }
                let _ = out.send_trailers(trailers(&Ok(())));
            }
            return;
        }
        ("plugin.GRPCController", "Shutdown") => {
            send(&mut respond, Ok(Vec::new()));
            log(Level::Debug, "shutting down", &[]);
            shutdown.send_replace(true);
            return;
        }
        ("grpc.health.v1.Health", "Check") => {
            let mut serving = Writer::new();
            serving.uint(1, 1);
            Ok(serving.into_bytes())
        }
        (PROVIDER, method) => match message(body).await {
            Ok(request) => provider(service, method.to_owned(), request, &mut respond).await,
            Err(status) => Err(status),
        },
        _ => Err(Status::new(Code::Unimplemented, format!("{path} is not supported"))),
    };
    let took = format!("{:.1}", started.elapsed().as_secs_f64() * 1000.0);
    match &result {
        Ok(_) => log(Level::Debug, "answered", &[("method", method), ("ms", &took)]),
        // OpenTofu asks for what a provider may not have; that is no failure.
        Err(status) if status.code == Code::Unimplemented => log(Level::Debug, "not supported", &[("method", method)]),
        Err(status) => log(Level::Error, "failed", &[("method", method), ("ms", &took), ("why", &status.message)]),
    }
    send(&mut respond, result);
}

/// Runs a request to its end, also when OpenTofu gives it up: it is told so and may stop, but what it has begun is not
/// torn off in the middle.
async fn provider<S: Service>(
    service: Arc<S>,
    method: String,
    request: Vec<u8>,
    respond: &mut SendResponse<Bytes>,
) -> Result<Vec<u8>, Status> {
    let cancel = watch::Sender::new(false);
    let mut task = tokio::spawn(service.call(method, request, cancel.clone()));
    let done = tokio::select! {
        done = &mut task => done,
        _ = poll_fn(|cx| respond.poll_reset(cx)) => {
            cancel.send_replace(true);
            task.await
        }
    };
    // A panic is caught here: the other requests go on, and its message, which may hold anything, is not passed on.
    done.unwrap_or_else(|_| Err(Status::new(Code::Internal, "the provider crashed; this is a bug in it")))
}

/// The one message of a request: a flag, a length of four bytes, and as many bytes.
async fn message(mut body: RecvStream) -> Result<Vec<u8>, Status> {
    let broken = |_| Status::new(Code::Internal, "the request broke off");
    let mut bytes = Vec::new();
    while let Some(chunk) = body.data().await {
        let chunk = chunk.map_err(broken)?;
        if bytes.len() + chunk.len() > MAX_REQUEST {
            return Err(Status::new(Code::ResourceExhausted, "the request is too large"));
        }
        body.flow_control().release_capacity(chunk.len()).map_err(broken)?;
        bytes.extend_from_slice(&chunk);
    }
    unframe(bytes)
}

fn unframe(mut bytes: Vec<u8>) -> Result<Vec<u8>, Status> {
    let Some((mut head, rest)) = bytes.split_at_checked(5) else { return Err(Status::invalid("a message is missing")) };
    if head.get_u8() != 0 {
        return Err(Status::new(Code::Unimplemented, "compressed messages are not supported"));
    }
    if head.get_u32() as usize != rest.len() {
        return Err(Status::invalid("one message of the length it names was expected"));
    }
    bytes.drain(..5);
    Ok(bytes)
}

fn head_of_response() -> Response<()> {
    let mut response = Response::new(());
    response.headers_mut().insert(http::header::CONTENT_TYPE, HeaderValue::from_static("application/grpc"));
    response
}

fn trailers(result: &Result<(), Status>) -> HeaderMap {
    let mut trailers = HeaderMap::new();
    let code = result.as_ref().map_or_else(|status| status.code, |()| Code::Ok);
    trailers.insert("grpc-status", HeaderValue::from(code as u16));
    if let Err(status) = result {
        let mut message = String::new();
        for byte in status.message.bytes() {
            match byte {
                b'%' | 0..=0x1f | 0x7f.. => message.push_str(&format!("%{byte:02X}")),
                byte => message.push(byte.into()),
            }
        }
        trailers.insert("grpc-message", HeaderValue::from_str(&message).expect("visible ASCII"));
    }
    trailers
}

/// Sends the response. That nobody waits for it any more is no failure.
fn send(respond: &mut SendResponse<Bytes>, result: Result<Vec<u8>, Status>) {
    let send = |out: &mut SendStream<Bytes>| match result {
        Ok(message) => {
            let mut frame = Vec::with_capacity(message.len() + 5);
            frame.push(0);
            frame.extend((message.len() as u32).to_be_bytes());
            frame.extend(message);
            // h2 keeps what the window has no room for yet, and cuts it into frames.
            out.send_data(frame.into(), false)?;
            out.send_trailers(trailers(&Ok(())))
        }
        Err(status) => out.send_trailers(trailers(&Err(status))),
    };
    let _ = respond.send_response(head_of_response(), false).and_then(|mut out| send(&mut out));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frames() {
        assert_eq!(unframe(vec![0, 0, 0, 0, 2, 7, 8]).unwrap(), [7, 8]);
        assert!(unframe(vec![0; 5]).unwrap().is_empty());
        for (frame, code) in [
            (vec![], Code::InvalidArgument),
            (vec![0, 0, 0, 0], Code::InvalidArgument),
            (vec![1, 0, 0, 0, 0], Code::Unimplemented),
            (vec![0, 0, 0, 0, 2, 7], Code::InvalidArgument),
            (vec![0, 0, 0, 0, 1, 7, 8], Code::InvalidArgument),
        ] {
            assert_eq!(unframe(frame).unwrap_err().code, code);
        }
    }

    #[test]
    fn a_message_in_a_header() {
        let trailers = trailers(&Err(Status::invalid("100 % \"ü\"\n")));
        assert_eq!(trailers["grpc-status"], "3");
        assert_eq!(trailers["grpc-message"], "100 %25 \"%C3%BC\"%0A");
    }

    struct Echo(watch::Sender<bool>);

    impl Service for Echo {
        fn call(
            self: Arc<Self>,
            method: String,
            request: Vec<u8>,
            cancel: watch::Sender<bool>,
        ) -> Pin<Box<dyn Future<Output = Result<Vec<u8>, Status>> + Send>> {
            Box::pin(async move {
                match method.as_str() {
                    "Echo" => Ok(request),
                    "Panic" => panic!("with a secret"),
                    _ => {
                        let _ = cancel.subscribe().wait_for(|cancelled| *cancelled).await;
                        self.0.send_replace(true);
                        Err(Status::invalid("cancelled"))
                    }
                }
            })
        }
    }

    type Client = h2::client::SendRequest<Bytes>;

    async fn connected() -> (Client, watch::Receiver<bool>, watch::Sender<bool>) {
        let (here, there) = tokio::io::duplex(1 << 16);
        let cancelled = watch::Sender::new(false);
        let shutdown = watch::Sender::new(false);
        let service = Arc::new(Echo(cancelled.clone()));
        tokio::spawn(connection(there, service, shutdown.clone()));
        let (client, connection) = h2::client::handshake(here).await.unwrap();
        tokio::spawn(connection);
        (client, cancelled.subscribe(), shutdown)
    }

    /// Sends `frame`; answers with the message and the status.
    async fn call(client: &Client, path: &str, frame: Vec<u8>) -> (Vec<u8>, String) {
        let request = Request::post(format!("http://localhost{path}"));
        let request = request.header("content-type", "application/grpc").body(()).unwrap();
        let (response, mut body) = client.clone().ready().await.unwrap().send_request(request, false).unwrap();
        body.send_data(frame.into(), true).unwrap();
        let mut body = response.await.unwrap().into_body();
        let mut bytes = Vec::new();
        while let Some(chunk) = body.data().await {
            let chunk = chunk.unwrap();
            body.flow_control().release_capacity(chunk.len()).unwrap();
            bytes.extend_from_slice(&chunk);
        }
        let trailers = body.trailers().await.unwrap().unwrap();
        (bytes, trailers["grpc-status"].to_str().unwrap().to_owned())
    }

    #[tokio::test]
    async fn requests_and_refusals() {
        let (client, _, shutdown) = connected().await;
        let frame = vec![0, 0, 0, 0, 2, 7, 8];
        let ok = |bytes: &[u8]| (bytes.to_vec(), "0".to_owned());
        let refused = |code: &str| (Vec::new(), code.to_owned());
        assert_eq!(call(&client, "/tfplugin6.Provider/Echo", frame.clone()).await, ok(&frame));
        assert_eq!(call(&client, "/grpc.health.v1.Health/Check", vec![0; 5]).await, ok(&[0, 0, 0, 0, 2, 8, 1]));
        assert_eq!(call(&client, "/tfplugin5.Provider/Echo", frame.clone()).await, refused("12"));
        assert_eq!(call(&client, "/tfplugin6.Provider/Echo", vec![0]).await, refused("3"));
        assert_eq!(call(&client, "/tfplugin6.Provider/Echo", vec![1, 0, 0, 0, 0]).await, refused("12"));
        // A crash is that request's alone.
        assert_eq!(call(&client, "/tfplugin6.Provider/Panic", frame.clone()).await, refused("13"));
        assert_eq!(call(&client, "/tfplugin6.Provider/Echo", frame.clone()).await, ok(&frame));
        // What is not gRPC.
        let request = Request::get("http://localhost/").body(()).unwrap();
        let (response, _) = client.clone().ready().await.unwrap().send_request(request, true).unwrap();
        assert_eq!(response.await.unwrap().status(), 415);
        assert_eq!(call(&client, "/plugin.GRPCController/Shutdown", vec![0; 5]).await, ok(&[0; 5]));
        assert!(*shutdown.borrow());
    }

    #[tokio::test]
    async fn a_request_given_up_is_told_so() {
        let (client, mut cancelled, _) = connected().await;
        let request = Request::post("http://localhost/tfplugin6.Provider/Wait");
        let request = request.header("content-type", "application/grpc").body(()).unwrap();
        let (response, mut body) = client.clone().ready().await.unwrap().send_request(request, false).unwrap();
        body.send_data(vec![0; 5].into(), true).unwrap();
        // Another is answered meanwhile.
        assert_eq!(call(&client, "/tfplugin6.Provider/Echo", vec![0; 5]).await.1, "0");
        assert!(!*cancelled.borrow());
        body.send_reset(h2::Reason::CANCEL);
        drop(response);
        cancelled.wait_for(|cancelled| *cancelled).await.unwrap();
    }
}
