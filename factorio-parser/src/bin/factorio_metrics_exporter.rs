//! Factorio Metrics Exporter.
//!
//! Watches a Factorio save file and serves the parsed save's metrics in the
//! Prometheus text exposition format. A background thread accepts TCP
//! connections on the configured port and answers `GET /metrics` with the
//! most recent rendering; the main loop polls the save file's metadata and
//! re-parses only when the file's modification time or length changed.

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};

use clap::Parser;
use factorio_metrics::FactorioMetricsCollector;
use factorio_parser::FactorioParser;

#[derive(Parser, Debug)]
#[command(name = "factorio-metrics-exporter")]
#[command(about = "Exports Factorio save file metrics to Prometheus", long_about = None)]
struct Args {
    /// Path to the factorio save file to watch
    #[arg(long, default_value = "/opt/factorio/saves/_autosave1.zip")]
    save_path: String,

    /// Prometheus port for the /metrics endpoint
    #[arg(long, default_value = "9105")]
    prom_port: u16,

    /// Polling interval in seconds
    #[arg(long, default_value = "15")]
    interval: u64,
}

/// Tracks the on-disk state of one file so the main loop can tell when the
/// save file was rewritten (Factorio rewrites autosaves in place).
struct FileTracker {
    path: PathBuf,
    last_modified: Option<SystemTime>,
    last_size: Option<u64>,
}

impl FileTracker {
    fn new(path: PathBuf) -> Self {
        Self {
            path,
            last_modified: None,
            last_size: None,
        }
    }

    /// Compares the file's current modification time and length against the
    /// previously observed state. Returns `true` on the first call and
    /// whenever the modification time or length changed; the observed state
    /// is refreshed whenever a change is reported.
    fn has_changed(&mut self) -> std::io::Result<bool> {
        let meta = std::fs::metadata(&self.path)?;
        let modified = meta.modified().ok();
        let size = meta.len();
        let changed = match (self.last_modified, self.last_size) {
            (None, None) => true,
            (prev_modified, prev_size) => modified != prev_modified || Some(size) != prev_size,
        };
        if changed {
            self.last_modified = modified;
            self.last_size = Some(size);
        }
        Ok(changed)
    }
}

/// Builds the HTTP/1.1 200 response carrying `body` in the Prometheus text
/// exposition format.
fn build_metrics_response(body: &str) -> String {
    format!(
        "HTTP/1.1 200 OK\r\nContent-Type: text/plain; version=0.0.4; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
        body.len(),
        body
    )
}

/// Builds the HTTP/1.1 404 response served for any path other than /metrics.
fn build_not_found_response() -> String {
    const BODY: &str = "404 page not found\n";
    format!(
        "HTTP/1.1 404 Not Found\r\nContent-Type: text/plain; version=0.0.4; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
        BODY.len(),
        BODY
    )
}

/// Serves HTTP on `listener` for the lifetime of the process. One request
/// per connection (`Connection: close`), handled synchronously, which is
/// sufficient for Prometheus scrapers.
fn serve_metrics(listener: TcpListener, metrics_text: Arc<Mutex<String>>) {
    for stream in listener.incoming() {
        let stream = match stream {
            Ok(stream) => stream,
            Err(e) => {
                eprintln!("accept error: {e}");
                continue;
            }
        };
        handle_connection(stream, &metrics_text);
    }
}

/// Reads the request line of one connection and writes the matching
/// response: 200 with the shared metrics text for `GET /metrics`, 404
/// otherwise.
fn handle_connection(mut stream: TcpStream, metrics_text: &Arc<Mutex<String>>) {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
    let mut buf = [0u8; 8192];
    let n = match stream.read(&mut buf) {
        Ok(n) if n > 0 => n,
        _ => return,
    };
    let request = String::from_utf8_lossy(&buf[..n]);
    let first_line = request.lines().next().unwrap_or_default();
    let mut parts = first_line.split_whitespace();
    let method = parts.next().unwrap_or_default();
    let target = parts.next().unwrap_or_default();

    let response = if method == "GET" && target == "/metrics" {
        let body = metrics_text
            .lock()
            .map(|guard| guard.clone())
            .unwrap_or_default();
        build_metrics_response(&body)
    } else {
        build_not_found_response()
    };
    let _ = stream.write_all(response.as_bytes());
    let _ = stream.flush();
}

fn main() {
    let args = Args::parse();

    let listener = match TcpListener::bind(("0.0.0.0", args.prom_port)) {
        Ok(listener) => listener,
        Err(e) => {
            eprintln!("failed to bind to 0.0.0.0:{}: {e}", args.prom_port);
            return;
        }
    };

    println!("Starting Factorio Metrics Exporter");
    println!("Save path: {}", args.save_path);
    println!("Prometheus port: {}", args.prom_port);
    println!("Interval: {} seconds", args.interval);

    let metrics_text: Arc<Mutex<String>> = Arc::new(Mutex::new(String::new()));
    let server_state = Arc::clone(&metrics_text);
    std::thread::Builder::new()
        .name("metrics-http".into())
        .spawn(move || serve_metrics(listener, server_state))
        .expect("spawn the metrics HTTP thread");

    let mut tracker = FileTracker::new(PathBuf::from(args.save_path.clone()));
    let collector = FactorioMetricsCollector::new();

    loop {
        if matches!(tracker.has_changed(), Ok(true)) {
            match FactorioParser::parse(&args.save_path) {
                Ok(save_state) => match collector.export_metrics(&save_state) {
                    Ok(text) => {
                        let exported_len = text.len();
                        let mut guard =
                            metrics_text.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
                        *guard = text;
                        println!(
                            "Exported {} bytes of metrics from {}",
                            exported_len,
                            args.save_path
                        );
                    }
                    Err(e) => eprintln!("metrics export failed: {e}"),
                },
                Err(e) => eprintln!("save parse failed for {}: {e}", args.save_path),
            }
        }
        std::thread::sleep(Duration::from_secs(args.interval));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Unique temp file per test so parallel tests in this binary do not
    /// collide.
    fn temp_path(name: &str) -> PathBuf {
        let mut path = std::env::temp_dir();
        path.push(format!("factorio-metrics-exporter-{}-{name}", std::process::id()));
        path
    }

    #[test]
    fn file_tracker_reports_first_read_as_changed() {
        let path = temp_path("first.zip");
        std::fs::write(&path, b"save").unwrap();
        let mut tracker = FileTracker::new(path.clone());
        assert!(tracker.has_changed().unwrap());
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn file_tracker_reports_unchanged_file_as_not_changed() {
        let path = temp_path("unchanged.zip");
        std::fs::write(&path, b"save data").unwrap();
        let mut tracker = FileTracker::new(path.clone());
        assert!(tracker.has_changed().unwrap());
        assert!(!tracker.has_changed().unwrap());
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn file_tracker_detects_modified_file() {
        let path = temp_path("modified.zip");
        std::fs::write(&path, b"save").unwrap();
        let mut tracker = FileTracker::new(path.clone());
        assert!(tracker.has_changed().unwrap());
        // Rewrite with a different length: the size change must be seen
        // even if the filesystem's mtime granularity hid the timestamp
        // change.
        std::fs::write(&path, b"rewritten save with a different length").unwrap();
        assert!(tracker.has_changed().unwrap());
        assert!(!tracker.has_changed().unwrap());
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn file_tracker_missing_file_is_an_error() {
        let path = temp_path("missing.zip");
        let _ = std::fs::remove_file(&path);
        let mut tracker = FileTracker::new(path);
        assert!(tracker.has_changed().is_err());
    }

    #[test]
    fn metrics_response_has_prometheus_headers_and_body() {
        let body = "# HELP factorio_current_tick Current tick\nfactorio_current_tick 12345\n";
        let response = build_metrics_response(body);
        assert!(response.starts_with("HTTP/1.1 200 OK\r\n"));
        assert!(response.contains(
            "Content-Type: text/plain; version=0.0.4; charset=utf-8\r\n"
        ));
        assert!(response.contains(&format!("Content-Length: {}\r\n", body.len())));
        assert!(response.contains("Connection: close\r\n\r\n"));
        assert!(response.ends_with(body));
        // The Content-Length header must equal the served body length.
        let header_end = response.find("\r\n\r\n").unwrap() + 4;
        assert_eq!(response[header_end..].len(), body.len());
    }

    #[test]
    fn not_found_response_for_other_paths() {
        let body = "404 page not found\n";
        let response = build_not_found_response();
        assert!(response.starts_with("HTTP/1.1 404 Not Found\r\n"));
        assert!(response.contains(&format!("Content-Length: {}\r\n", body.len())));
        assert!(response.contains("Connection: close\r\n\r\n"));
        assert!(response.ends_with(body));
        let header_end = response.find("\r\n\r\n").unwrap() + 4;
        assert_eq!(response[header_end..].len(), body.len());
    }
}
