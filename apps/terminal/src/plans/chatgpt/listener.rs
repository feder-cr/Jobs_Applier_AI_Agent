//! The one door AIHawk opens, for the time of a sign-in: a port on this computer alone, to which the browser brings the
//! answer.

use std::collections::HashMap;
use std::io;
use std::time::Duration;
use subtle::ConstantTimeEq;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::task::JoinSet;
use tokio::time::{sleep, timeout};
use url::Url;

const CALLBACK: &str = "/auth/callback";
/// More than any browser sends before the empty line.
const LONGEST: usize = 64 * 1024;
const PATIENCE: Duration = Duration::from_secs(10);

/// What the browser brought, by name.
pub type Brought = HashMap<String, String>;

pub struct Listener {
    door: TcpListener,
}

impl Listener {
    pub async fn open() -> io::Result<Self> {
        let door = TcpListener::bind("127.0.0.1:0").await?;
        Ok(Self { door })
    }

    /// The address the browser is to come back to.
    pub fn address(&self) -> io::Result<String> {
        Ok(format!("http://127.0.0.1:{}{CALLBACK}", self.door.local_addr()?.port()))
    }

    /// Waits for OpenAI's answer to this sign-in, which has the `state`. Whatever else knocks is sent away, and the wait
    /// goes on. Each is heard beside the others: a browser also opens connections on which it never says anything.
    pub async fn answer(self, state: &str) -> Brought {
        let mut heard = JoinSet::new();
        loop {
            tokio::select! {
                knock = self.door.accept() => match knock {
                    Ok((browser, _)) => {
                        heard.spawn(hear(browser, state.to_owned()));
                    }
                    // This computer has no room for one more connection at the moment.
                    Err(_) => sleep(Duration::from_millis(100)).await,
                },
                Some(done) = heard.join_next() => if let Ok(Some(brought)) = done {
                    return brought;
                },
            }
        }
    }
}

async fn hear(mut browser: TcpStream, state: String) -> Option<Brought> {
    let request = timeout(PATIENCE, whole_request(&mut browser)).await.ok()??;
    let brought = brought(&request, &state);
    let (status, words) = match brought {
        Some(_) => ("200 OK", "Go back to AIHawk. You can close this tab."),
        None => ("404 Not Found", "There is nothing here."),
    };
    let page = format!(
        "<!doctype html><html lang=\"en\"><meta charset=\"utf-8\"><title>AIHawk</title>\
         <body style=\"font: 18px system-ui; max-width: 32rem; margin: 20vh auto; padding: 0 1rem\"><p>{words}</p>"
    );
    let answer = format!(
        "HTTP/1.1 {status}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nCache-Control: no-store\r\n\
         Referrer-Policy: no-referrer\r\nConnection: close\r\n\r\n{page}",
        page.len()
    );
    // The answer counts also when the browser went away without reading this.
    let _ = timeout(PATIENCE, browser.write_all(answer.as_bytes())).await;
    let _ = browser.shutdown().await;
    brought
}

/// All that the browser says: closing before its end would cut the answer off.
async fn whole_request(browser: &mut TcpStream) -> Option<String> {
    let mut request = Vec::new();
    while !request.windows(4).any(|end| end == b"\r\n\r\n") {
        if request.len() > LONGEST || browser.read_buf(&mut request).await.ok()? == 0 {
            return None;
        }
    }
    String::from_utf8(request).ok()
}

/// What OpenAI's answer to this sign-in says, and nothing for any other request.
fn brought(request: &str, state: &str) -> Option<Brought> {
    let target = request
        .lines()
        .next()?
        .strip_prefix("GET ")?
        .strip_suffix(" HTTP/1.1")?;
    let page = Url::parse("http://127.0.0.1").ok()?.join(target).ok()?;
    let mut brought = Brought::new();
    for (name, value) in page.query_pairs() {
        if brought.insert(name.into(), value.into()).is_some() {
            // Said twice, it is not known which of the two is meant.
            return None;
        }
    }
    let said = brought.get("state")?.as_bytes();
    (page.path() == CALLBACK && bool::from(said.ct_eq(state.as_bytes()))).then_some(brought)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn get(target: &str) -> String {
        format!("GET {target} HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n")
    }

    #[test]
    fn only_openais_answer_to_this_sign_in_is_taken() {
        let good = brought(&get("/auth/callback?code=a%20b&state=mine"), "mine").unwrap();
        assert_eq!(good["code"], "a b");
        for other in [
            get("/auth/callback?code=a&state=theirs"),
            get("/auth/callback?code=a"),
            get("/auth/callback?code=a&state=mine&state=mine"),
            get("/auth/callback?code=a&code=b&state=mine"),
            get("/other?code=a&state=mine"),
            get("/auth/callback?code=a&state=mine").replace("GET", "POST"),
            get("//evil.example/auth/callback"),
            "\r\n\r\n".into(),
        ] {
            assert_eq!(brought(&other, "mine"), None, "{other}");
        }
    }

    #[tokio::test]
    async fn the_wait_goes_on_while_others_knock_and_say_nothing() {
        let listener = Listener::open().await.unwrap();
        let address = listener.address().unwrap();
        let host = address
            .trim_start_matches("http://")
            .trim_end_matches(CALLBACK)
            .to_owned();
        let knock = async {
            // One that never says a word, and one that asks for the icon.
            let _silent = TcpStream::connect(&host).await.unwrap();
            let ask = async |target: &str| {
                let mut to = TcpStream::connect(&host).await.unwrap();
                to.write_all(get(target).as_bytes()).await.unwrap();
                let mut said = String::new();
                to.read_to_string(&mut said).await.unwrap();
                said
            };
            let icon = ask("/favicon.ico").await;
            assert!(icon.starts_with("HTTP/1.1 404 Not Found\r\n") && icon.contains("There is nothing here."));
            let page = ask("/auth/callback?code=1&state=mine").await;
            assert!(
                page.starts_with("HTTP/1.1 200 OK\r\n") && page.contains("Go back to AIHawk."),
                "{page}"
            );
            assert!(page.contains("Cache-Control: no-store\r\nReferrer-Policy: no-referrer\r\n"));
        };
        let (brought, ()) = tokio::join!(listener.answer("mine"), knock);
        assert_eq!(brought["code"], "1");
    }
}
