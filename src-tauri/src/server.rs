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
