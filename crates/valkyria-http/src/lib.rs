//! Pooled HTTP for the launcher and game. Authentication never follows redirects.
use std::{sync::LazyLock, time::Duration};
use ureq::{Agent, RequestExt, http::Request, tls::TlsConfig};

static CLIENT: LazyLock<Agent> = LazyLock::new(|| {
    let tls = TlsConfig::builder()
        .unversioned_rustls_crypto_provider(rustls::crypto::ring::default_provider().into())
        .build();
    Agent::config_builder()
        .tls_config(tls)
        .user_agent("VALKYRIA/1.0")
        .timeout_connect(Some(Duration::from_secs(10)))
        .timeout_global(Some(Duration::from_secs(30)))
        .build()
        .new_agent()
});

pub struct Response {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

/// OAuth and session endpoints return structured errors on non-success status codes.
pub fn send_https(
    method: &str,
    url: &str,
    headers: &[(String, String)],
    payload: Option<&[u8]>,
    timeout: Duration,
) -> Result<Response, String> {
    let mut builder = Request::builder().method(method).uri(url);
    for (name, value) in headers {
        builder = builder.header(name.as_str(), value.as_str());
    }
    let result = if let Some(bytes) = payload {
        send(builder.body(bytes), timeout)
    } else {
        send(builder.body(()), timeout)
    };
    result.map_err(|e| e.to_string())
}

fn send<B: ureq::AsSendBody>(
    request: Result<Request<B>, ureq::http::Error>,
    timeout: Duration,
) -> Result<Response, ureq::Error> {
    let mut response = request?
        .with_agent(&*CLIENT)
        .configure()
        .https_only(true)
        .max_redirects(0)
        .http_status_as_error(false)
        .timeout_global(Some(timeout))
        .run()?;
    let status = response.status().as_u16();
    let headers = response
        .headers()
        .iter()
        .filter_map(|(k, v)| Some((k.as_str().to_owned(), v.to_str().ok()?.to_owned())))
        .collect();
    let body = response
        .body_mut()
        .with_config()
        .limit(2 * 1024 * 1024)
        .read_to_vec()?;
    Ok(Response {
        status,
        headers,
        body,
    })
}

/// Downloads are bounded while reading, including chunked and compressed responses.
/// Only legacy texture and server pack URLs may start with plain HTTP.
pub fn download(url: &str, timeout: Duration, limit: u64) -> Result<Vec<u8>, String> {
    fetch(&CLIENT, url, timeout, limit).map_err(|e| e.to_string())
}

fn fetch(client: &Agent, url: &str, timeout: Duration, limit: u64) -> Result<Vec<u8>, ureq::Error> {
    let mut response = client
        .get(url)
        .config()
        .https_only(!url.starts_with("http://"))
        .max_redirects(5)
        .timeout_global(Some(timeout))
        .build()
        .call()?;
    response.body_mut().with_config().limit(limit).read_to_vec()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        io::{Read, Write},
        net::TcpListener,
    };

    #[test]
    fn auth_does_not_send_credentials_over_plain_http() {
        let socket = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/", socket.local_addr().unwrap());
        assert!(send_https("POST", &url, &[], Some(b"fixture"), Duration::from_secs(1)).is_err());
        socket.set_nonblocking(true).unwrap();
        assert_eq!(
            socket.accept().unwrap_err().kind(),
            std::io::ErrorKind::WouldBlock
        );
    }

    #[test]
    fn chunked_download_enforces_exact_limit_and_http_status() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/test", listener.local_addr().unwrap());
        let client = Agent::config_builder().proxy(None).build().new_agent();
        let task = std::thread::spawn(move || {
            for status in [200, 200, 404] {
                let (mut stream, _) = listener.accept().unwrap();
                stream
                    .set_read_timeout(Some(Duration::from_secs(3)))
                    .unwrap();
                let mut buf = [0; 1024];
                let mut seen = 0;
                while !buf[..seen].ends_with(b"\r\n\r\n") {
                    let n = stream.read(&mut buf[seen..]).unwrap();
                    assert_ne!(n, 0);
                    seen += n;
                }
                write!(stream,"HTTP/1.1 {status} Test\r\nConnection: close\r\nTransfer-Encoding: chunked\r\n\r\n3\r\nabc\r\n2\r\nde\r\n0\r\n\r\n").unwrap();
            }
        });
        let get = |cap| fetch(&client, &url, Duration::from_secs(3), cap);
        assert_eq!(get(5).unwrap(), b"abcde");
        assert!(get(4).is_err());
        assert!(get(5).is_err());
        task.join().unwrap();
    }
}
