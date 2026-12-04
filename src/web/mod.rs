use crate::collectors::TelemetryEngine;
use std::io::{self, BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex};
use std::thread;

const INDEX_HTML: &str = include_str!("index.html");

pub fn run_web(mut engine: TelemetryEngine, bind_addr: &str) -> io::Result<()> {
    engine.start_background_worker();
    let shared_engine = Arc::new(Mutex::new(engine));
    let listener = TcpListener::bind(bind_addr)?;
    println!("devtop web dashboard listening on http://{bind_addr}");

    for stream in listener.incoming().flatten() {
        let eng = Arc::clone(&shared_engine);
        thread::spawn(move || {
            let _ = handle_client(stream, &eng);
        });
    }
    Ok(())
}

fn handle_client(mut stream: TcpStream, engine: &Arc<Mutex<TelemetryEngine>>) -> io::Result<()> {
    let mut reader = BufReader::new(stream.try_clone()?);
    let mut request_line = String::new();
    if reader.read_line(&mut request_line)? == 0 {
        return Ok(());
    }

    let path = request_line.split_whitespace().nth(1).unwrap_or("/");
    if path.starts_with("/api/snapshot") {
        let json = {
            let mut guard = engine
                .lock()
                .map_err(|_| io::Error::other("telemetry lock poisoned"))?;
            let snap = guard.sample();
            serde_json::to_string(&snap).unwrap_or_else(|_| "{}".to_string())
        };
        write_response(
            &mut stream,
            "200 OK",
            "application/json; charset=utf-8",
            &json,
        )
    } else if path == "/" || path == "/index.html" {
        write_response(
            &mut stream,
            "200 OK",
            "text/html; charset=utf-8",
            INDEX_HTML,
        )
    } else {
        write_response(
            &mut stream,
            "404 Not Found",
            "text/plain; charset=utf-8",
            "Not Found",
        )
    }
}

fn write_response(
    stream: &mut TcpStream,
    status: &str,
    content_type: &str,
    body: &str,
) -> io::Result<()> {
    let headers = format!(
        "HTTP/1.1 {status}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n",
        body.len()
    );
    stream.write_all(headers.as_bytes())?;
    stream.write_all(body.as_bytes())?;
    stream.flush()
}
