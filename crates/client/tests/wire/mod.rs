//! A site on this computer that answers as a test tells it to.

use serde_json::Value;
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::Arc;
use std::thread;

#[derive(Debug, Clone)]
pub struct Asked {
    pub method: String,
    /// Without what stands after the question mark.
    pub path: String,
    pub query: String,
    /// The names in small letters.
    pub headers: HashMap<String, String>,
    pub body: Vec<u8>,
}

impl Asked {
    pub fn json(&self) -> Value {
        serde_json::from_slice(&self.body).unwrap_or_default()
    }

    fn read(from: &mut impl BufRead) -> Option<Self> {
        let mut line = String::new();
        from.read_line(&mut line).ok()?;
        let mut words = line.split(' ');
        let (method, target) = (words.next()?.to_owned(), words.next()?.to_owned());
        let (path, query) = target.split_once('?').unwrap_or((&target, ""));
        let mut headers = HashMap::new();
        loop {
            let mut line = String::new();
            from.read_line(&mut line).ok()?;
            let Some((name, value)) = line.trim_end().split_once(':') else {
                break;
            };
            headers.insert(name.to_lowercase(), value.trim().to_owned());
        }
        let size = headers.get("content-length").and_then(|size| size.parse().ok());
        let mut body = vec![0; size.unwrap_or(0)];
        from.read_exact(&mut body).ok()?;
        Some(Self {
            method,
            path: path.into(),
            query: query.into(),
            headers,
            body,
        })
    }
}

#[derive(Debug, Clone)]
pub enum Said {
    Answer {
        status: u16,
        headers: Vec<(String, String)>,
        body: Vec<u8>,
    },
    /// The connection is lost.
    Nothing,
}

impl Said {
    pub fn text(status: u16, body: impl Into<Vec<u8>>) -> Self {
        Self::Answer {
            status,
            headers: Vec::new(),
            body: body.into(),
        }
    }

    pub fn json(status: u16, body: &Value) -> Self {
        Self::text(status, body.to_string())
    }

    pub fn with(mut self, name: &str, value: &str) -> Self {
        if let Self::Answer { headers, .. } = &mut self {
            headers.push((name.into(), value.into()));
        }
        self
    }

    fn write(&self, to: &mut impl Write) -> std::io::Result<()> {
        let Self::Answer { status, headers, body } = self else {
            return Ok(());
        };
        write!(
            to,
            "HTTP/1.1 {status} Said\r\ncontent-length: {}\r\nconnection: close\r\n",
            body.len()
        )?;
        for (name, value) in headers {
            write!(to, "{name}: {value}\r\n")?;
        }
        to.write_all(b"\r\n")?;
        to.write_all(body)?;
        to.flush()
    }
}

/// Answers one call on each connection, for as long as the test runs. The address of it comes back.
pub fn serve(answer: impl Fn(&Asked) -> Said + Send + Sync + 'static) -> String {
    let door = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("http://{}", door.local_addr().unwrap());
    let answer = Arc::new(answer);
    thread::spawn(move || {
        for caller in door.incoming().flatten() {
            let answer = Arc::clone(&answer);
            thread::spawn(move || hear(caller, &*answer));
        }
    });
    address
}

fn hear(mut caller: TcpStream, answer: &dyn Fn(&Asked) -> Said) -> Option<()> {
    let asked = Asked::read(&mut BufReader::new(caller.try_clone().ok()?))?;
    answer(&asked).write(&mut caller).ok()
}
