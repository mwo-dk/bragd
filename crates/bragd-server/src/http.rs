//! The API over HTTP. TLS is the host's proxy's; this listens on the host only.
//!
//! Each connection carries one request and has [`DEADLINE`] to send it and read the answer, so a
//! client that announces a body and never sends it, or never reads, is dropped. Reading a request
//! takes no worker: at most `threads` requests reach the database at once.

use std::net::IpAddr;
use std::sync::Arc;
use std::time::Duration;

use http_body_util::{BodyExt, Full, Limited};
use hyper::body::{Bytes, Incoming};
use hyper::{Request, Response};
use hyper_util::rt::TokioIo;
use tokio::sync::Semaphore;

use crate::api::{MAX_BODY, Net, Service};

/// How long one connection may take, from its first byte to the end of the answer.
pub const DEADLINE: Duration = Duration::from_secs(20);

/// How often the Tournaments under way are moved on.
pub const TICK: Duration = Duration::from_secs(5);

/// Serves `service` on `addr` with `threads` workers, until the program ends.
pub fn serve(service: Service, addr: &str, threads: usize) -> Result<(), String> {
    let (runtime, listener) = bind(addr)?;
    runtime.block_on(run(listener, Arc::new(service), threads, DEADLINE));
    Ok(())
}

/// The address `serve` listens on, for a test that asked for port 0.
pub fn start(service: Service, addr: &str) -> Result<String, String> {
    start_with(service, addr, 1, DEADLINE)
}

/// [`start`] with `threads` workers and a `deadline` of its own.
pub fn start_with(service: Service, addr: &str, threads: usize, deadline: Duration) -> Result<String, String> {
    let (runtime, listener) = bind(addr)?;
    let bound = listener.local_addr().map_err(|e| e.to_string())?.to_string();
    std::thread::spawn(move || runtime.block_on(run(listener, Arc::new(service), threads, deadline)));
    Ok(bound)
}

fn bind(addr: &str) -> Result<(tokio::runtime::Runtime, std::net::TcpListener), String> {
    let runtime = tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build().map_err(|e| e.to_string())?;
    let listener = std::net::TcpListener::bind(addr).map_err(|e| format!("{addr}: {e}"))?;
    listener.set_nonblocking(true).map_err(|e| e.to_string())?;
    Ok((runtime, listener))
}

async fn run(listener: std::net::TcpListener, service: Arc<Service>, threads: usize, deadline: Duration) {
    let listener = tokio::net::TcpListener::from_std(listener).expect("a listener inside the runtime");
    let gate = Arc::new(Semaphore::new(threads.max(1)));
    // The Tournaments move on even while nobody looks: forfeits, flags and Rounds that are due.
    let ticking = service.clone();
    tokio::spawn(async move {
        let mut every = tokio::time::interval(TICK);
        loop {
            every.tick().await;
            let s = ticking.clone();
            if let Ok(Err(e)) = tokio::task::spawn_blocking(move || s.tick()).await {
                eprintln!("tournaments: {e:?}");
            }
        }
    });
    loop {
        // Out of file descriptors, say: wait a moment rather than spin.
        let Ok((stream, peer)) = listener.accept().await else {
            tokio::time::sleep(Duration::from_millis(100)).await;
            continue;
        };
        let (service, gate) = (service.clone(), gate.clone());
        tokio::spawn(async move {
            let answer = hyper::service::service_fn(move |req| answer(service.clone(), gate.clone(), peer.ip(), req));
            let conn = hyper::server::conn::http1::Builder::new().keep_alive(false).serve_connection(TokioIo::new(stream), answer);
            let _ = tokio::time::timeout(deadline, conn).await;
        });
    }
}

/// Who sent a request: the client a trusted proxy names in `X-Forwarded-For`, last, as the proxy
/// adds it. From any other connection the header is the client's own claim and is ignored.
fn client(proxies: &[Net], peer: IpAddr, headers: &hyper::HeaderMap) -> IpAddr {
    let peer = peer.to_canonical();
    if !proxies.iter().any(|n| n.contains(peer)) {
        return peer;
    }
    // A proxy may add its own line instead of appending to the client's, so the last line counts.
    let forwarded = headers.get_all("x-forwarded-for").iter().next_back().and_then(|v| v.to_str().ok());
    forwarded.and_then(|f| f.rsplit(',').next()).and_then(|a| a.trim().parse().ok()).unwrap_or(peer)
}

async fn answer(service: Arc<Service>, gate: Arc<Semaphore>, peer: IpAddr, req: Request<Incoming>) -> Result<Response<Full<Bytes>>, std::convert::Infallible> {
    let from = client(&service.proxies, peer, req.headers());
    let method = req.method().as_str().to_string();
    let path = req.uri().path_and_query().map(|p| p.as_str().to_string()).unwrap_or_default();
    let auth = req.headers().get(hyper::header::AUTHORIZATION).and_then(|v| v.to_str().ok()).map(str::to_string);
    let body = Limited::new(req.into_body(), MAX_BODY).collect().await.ok().and_then(|b| String::from_utf8(b.to_bytes().to_vec()).ok());
    let (status, value) = match body {
        None => (413, serde_json::json!({ "error": "bad_request" })),
        Some(body) => {
            let permit = gate.acquire_owned().await.expect("the gate is never closed");
            // The permit goes with the work, which finishes even when the client is gone.
            tokio::task::spawn_blocking(move || {
                let _permit = permit;
                service.handle(from, &method, &path, auth.as_deref(), &body)
            })
            .await
            .unwrap_or((500, serde_json::json!({ "error": "server" })))
        }
    };
    let mut r = Response::new(Full::new(Bytes::from(value.to_string())));
    *r.status_mut() = hyper::StatusCode::from_u16(status).unwrap_or(hyper::StatusCode::INTERNAL_SERVER_ERROR);
    r.headers_mut().insert(hyper::header::CONTENT_TYPE, hyper::header::HeaderValue::from_static("application/json"));
    Ok(r)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A request's headers with one `X-Forwarded-For` line per entry.
    fn forwarded(lines: &[&str]) -> hyper::HeaderMap {
        let mut h = hyper::HeaderMap::new();
        for l in lines {
            h.append("x-forwarded-for", l.parse().unwrap());
        }
        h
    }

    #[test]
    fn a_proxys_own_second_forwarded_line_beats_the_clients_forged_first() {
        let loopback = Net::list("").unwrap();
        let host: IpAddr = [127, 0, 0, 1].into();
        let h = forwarded(&["10.0.0.1", "198.51.100.9, 203.0.113.5"]);
        assert_eq!(client(&loopback, host, &h), IpAddr::from([203, 0, 113, 5]));
        let other: IpAddr = [198, 51, 100, 7].into();
        assert_eq!(client(&loopback, other, &h), other, "still only from a proxy");
    }

    #[test]
    fn the_client_is_the_proxys_last_forwarded_address_and_only_from_a_proxy() {
        let loopback = Net::list("").unwrap();
        let host: IpAddr = [127, 0, 0, 1].into();
        let other: IpAddr = [198, 51, 100, 7].into();
        assert_eq!(client(&loopback, host, &forwarded(&["10.0.0.1, 203.0.113.5"])), IpAddr::from([203, 0, 113, 5]), "what the proxy added, not what the client sent");
        assert_eq!(client(&loopback, host, &forwarded(&[])), host);
        assert_eq!(client(&loopback, host, &forwarded(&["garbage"])), host);
        assert_eq!(client(&loopback, other, &forwarded(&["203.0.113.5"])), other, "a header from elsewhere is the client's own claim");
        // In a container, the host's proxy arrives from the network's gateway, not loopback.
        let podman = Net::list("10.89.0.0/24,192.168.0.0/16").unwrap();
        let gateway: IpAddr = "::ffff:192.168.1.20".parse().unwrap();
        assert_eq!(client(&podman, gateway, &forwarded(&["203.0.113.5"])), IpAddr::from([203, 0, 113, 5]));
        assert_eq!(client(&loopback, gateway, &forwarded(&["203.0.113.5"])), IpAddr::from([192, 168, 1, 20]), "not a proxy named");
    }
}
