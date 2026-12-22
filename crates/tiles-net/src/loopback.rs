//! A plain-HTTP server on a loopback port, for tests only (feature
//! `loopback`): another crate's test answers each request from its path,
//! with no socket code of its own (`scripts/check-network-owners.py` keeps
//! sockets in the network crates). It reads one request per connection,
//! logs its path, writes the answer and closes the connection.

use std::fmt::Write as _;
use std::io::{BufRead as _, BufReader, Write as _};
use std::net::TcpListener;
use std::sync::{Arc, Mutex};

/// One answer: the status line's code and words, extra headers, and the
/// body.
pub struct Answer {
    /// Such as `200 OK` or `302 Found`.
    pub status: String,
    /// Headers beyond `content-length` and `connection`.
    pub headers: Vec<(String, String)>,
    /// The body.
    pub body: Vec<u8>,
}

impl Answer {
    /// `status` with `body` and no other header.
    #[must_use]
    pub fn new(status: &str, body: &[u8]) -> Self {
        Self {
            status: status.into(),
            headers: Vec::new(),
            body: body.to_vec(),
        }
    }

    /// A `302 Found` to `location`.
    #[must_use]
    pub fn redirect(location: &str) -> Self {
        Self {
            status: "302 Found".into(),
            headers: vec![("location".into(), location.into())],
            body: Vec::new(),
        }
    }
}

/// A running server; it serves until the process ends.
pub struct Server {
    /// `http://127.0.0.1:<port>`.
    pub base: String,
    log: Arc<Mutex<Vec<String>>>,
}

impl Server {
    /// Starts a server that answers each request's path with `answer`.
    ///
    /// # Panics
    ///
    /// When no loopback port can be bound.
    pub fn start(answer: impl Fn(&str) -> Answer + Send + 'static) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind a loopback port");
        let base = format!(
            "http://{}",
            listener.local_addr().expect("a loopback address")
        );
        let log = Arc::new(Mutex::new(Vec::new()));
        let logged = Arc::clone(&log);
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else { continue };
                let Ok(read) = stream.try_clone() else {
                    continue;
                };
                let mut reader = BufReader::new(read);
                let mut first = String::new();
                if reader.read_line(&mut first).is_err() {
                    continue;
                }
                loop {
                    let mut line = String::new();
                    if reader.read_line(&mut line).is_err() || line.trim().is_empty() {
                        break;
                    }
                }
                let path = first.split_whitespace().nth(1).unwrap_or("").to_string();
                if let Ok(mut log) = logged.lock() {
                    log.push(path.clone());
                }
                let a = answer(&path);
                let mut bytes = format!(
                    "HTTP/1.1 {}\r\ncontent-length: {}\r\nconnection: close\r\n",
                    a.status,
                    a.body.len()
                );
                for (name, value) in &a.headers {
                    let _ = write!(bytes, "{name}: {value}\r\n");
                }
                bytes.push_str("\r\n");
                let mut bytes = bytes.into_bytes();
                bytes.extend_from_slice(&a.body);
                let _ = stream.write_all(&bytes);
            }
        });
        Self { base, log }
    }

    /// The path of each request so far, in order.
    #[must_use]
    pub fn requests(&self) -> Vec<String> {
        self.log.lock().map(|l| l.clone()).unwrap_or_default()
    }
}
