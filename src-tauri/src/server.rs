//! Waiting for the server: at login an ssh tunnel or the network can come up after the app.

use std::io::{Read, Write};
use std::net::TcpStream;
use std::thread::sleep;
use std::time::Duration;

use tauri::Url;

const TIMEOUT: Duration = Duration::from_secs(2);
const PAUSE: Duration = Duration::from_secs(1);

/// An http server must send a status line: an ssh tunnel accepts connections even when the far end is down.
fn answers(url: &Url) -> bool {
    let Ok(addrs) = url.socket_addrs(|| None) else {
        return false;
    };
    addrs.iter().any(|addr| {
        let Ok(mut stream) = TcpStream::connect_timeout(addr, TIMEOUT) else {
            return false;
        };
        if url.scheme() != "http" {
            return true;
        }
        let _ = stream.set_read_timeout(Some(TIMEOUT));
        let request = format!(
            "HEAD / HTTP/1.0\r\nHost: {}\r\n\r\n",
            url.host_str().unwrap_or("")
        );
        let mut head = [0u8; 5];
        stream.write_all(request.as_bytes()).is_ok()
            && stream.read_exact(&mut head).is_ok()
            && &head == b"HTTP/"
    })
}

const READ_CHECK: &str = "/api/boot";
const UNAUTHORIZED: &[u8] = b" 401 ";

pub enum Token {
    Accepted,
    Refused,
    /// No answer, or https, which this check cannot speak: the page decides.
    Unknown,
}

/// Asks the read API once with the token, so a wrong one never reaches the page.
pub fn token_check(url: &Url, token: &str) -> Token {
    if url.scheme() != "http" {
        return Token::Unknown;
    }
    let Some(addr) = url
        .socket_addrs(|| None)
        .ok()
        .and_then(|a| a.into_iter().next())
    else {
        return Token::Unknown;
    };
    let Ok(mut stream) = TcpStream::connect_timeout(&addr, TIMEOUT) else {
        return Token::Unknown;
    };
    let _ = stream.set_read_timeout(Some(TIMEOUT));
    let request = format!(
        "GET {READ_CHECK} HTTP/1.0\r\nHost: {}\r\nAuthorization: Bearer {token}\r\n\r\n",
        url.host_str().unwrap_or("")
    );
    let mut status = [0u8; 13];
    if stream.write_all(request.as_bytes()).is_err() || stream.read_exact(&mut status).is_err() {
        return Token::Unknown;
    }
    if status.ends_with(UNAUTHORIZED) {
        return Token::Refused;
    }
    Token::Accepted
}

/// Blocks until the server answers.
pub fn wait(url: &Url) {
    while !answers(url) {
        sleep(PAUSE);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;

    /// A server that answers one request with this status line.
    fn replying(status: &'static str) -> Url {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let _ = stream.read(&mut [0u8; 512]);
            stream.write_all(status.as_bytes()).unwrap();
        });
        Url::parse(&format!("http://127.0.0.1:{port}")).unwrap()
    }

    #[test]
    fn wrong_token_is_refused() {
        let url = replying("HTTP/1.1 401 Unauthorized\r\n\r\n");
        assert!(matches!(token_check(&url, "x"), Token::Refused));
    }

    #[test]
    fn right_token_is_accepted() {
        let url = replying("HTTP/1.1 200 OK\r\n\r\n");
        assert!(matches!(token_check(&url, "x"), Token::Accepted));
    }

    #[test]
    fn closed_port_does_not_answer() {
        let port = TcpListener::bind("127.0.0.1:0")
            .unwrap()
            .local_addr()
            .unwrap()
            .port();
        assert!(!answers(
            &Url::parse(&format!("http://127.0.0.1:{port}")).unwrap()
        ));
    }

    #[test]
    fn silent_listener_does_not_answer() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        std::thread::spawn(move || {
            let (stream, _) = listener.accept().unwrap();
            drop(stream);
        });
        assert!(!answers(
            &Url::parse(&format!("http://127.0.0.1:{port}")).unwrap()
        ));
    }

    #[test]
    fn http_server_answers() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let _ = stream.read(&mut [0u8; 256]);
            stream.write_all(b"HTTP/1.0 200 OK\r\n\r\n").unwrap();
        });
        assert!(answers(
            &Url::parse(&format!("http://127.0.0.1:{port}")).unwrap()
        ));
    }
}
