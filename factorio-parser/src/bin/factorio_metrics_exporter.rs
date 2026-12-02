//! Factorio Metrics Exporter.
//!
//! Watches a Factorio save file and serves the parsed save's metrics in the
//! Prometheus text exposition format. A background thread accepts TCP
//! connections on the configured port and answers `GET /metrics` with the
//! most recent rendering; the main loop polls the save file's metadata and
//! re-parses only when the file's modification time or length changed.
//!
//! When `--otlp-endpoint http://host[:port]/path` is given, each successful
//! re-parse additionally pushes the same metric families to that URL as an
//! OTLP/HTTP JSON `POST` (built from the rendered Prometheus text, so the
//! pushed values are exactly the values served on `/metrics`).

use std::collections::BTreeMap;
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

    /// Optional OTLP/HTTP JSON endpoint (http://host[:port]/path) that
    /// receives an OTLP metrics push after each successful save re-parse.
    #[arg(long)]
    otlp_endpoint: Option<String>,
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

/// A parsed `http://` OTLP endpoint: host, port and request path.
#[derive(Debug, Clone, PartialEq, Eq)]
struct OtlpEndpoint {
    host: String,
    port: u16,
    path: String,
}

impl OtlpEndpoint {
    /// Renders the endpoint back to the canonical `http://host:port/path`
    /// form used in log lines.
    fn display_url(&self) -> String {
        format!("http://{}:{}{}", self.host, self.port, self.path)
    }
}

/// Errors raised while parsing an `--otlp-endpoint` URL.
#[derive(Debug, Clone, PartialEq, Eq)]
enum OtlpEndpointError {
    /// The URL did not start with `http://`.
    MissingScheme,
    /// A non-plain-HTTP scheme was given (the std-only push has no TLS).
    UnsupportedScheme(String),
    /// The URL carried no host component.
    MissingHost,
    /// The port component was not a valid number.
    InvalidPort(String),
}

impl std::fmt::Display for OtlpEndpointError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            OtlpEndpointError::MissingScheme => {
                write!(f, "URL must start with http:// (got no recognised scheme)")
            }
            OtlpEndpointError::UnsupportedScheme(scheme) => {
                write!(f, "scheme {scheme:?} is not supported by the std-only push")
            }
            OtlpEndpointError::MissingHost => write!(f, "URL has no host component"),
            OtlpEndpointError::InvalidPort(p) => write!(f, "invalid port {p:?}"),
        }
    }
}

impl std::error::Error for OtlpEndpointError {}

/// Parses `http://host[:port][/path]` into host, port (default 80) and path
/// (default "/"). `https://` is rejected because the std-only push cannot do
/// TLS; any other URL is rejected as well.
fn parse_otlp_endpoint(url: &str) -> Result<OtlpEndpoint, OtlpEndpointError> {
    if url.starts_with("https://") {
        return Err(OtlpEndpointError::UnsupportedScheme("https".to_string()));
    }
    let rest = url
        .strip_prefix("http://")
        .ok_or(OtlpEndpointError::MissingScheme)?;
    let (authority, path) = match rest.find('/') {
        Some(i) => (&rest[..i], &rest[i..]),
        None => (rest, "/"),
    };
    let (host, port) = match authority.rfind(':') {
        Some(i) => {
            let host = &authority[..i];
            let port_text = &authority[i + 1..];
            let port: u16 = port_text
                .parse()
                .map_err(|_| OtlpEndpointError::InvalidPort(port_text.to_string()))?;
            (host.to_string(), port)
        }
        None => (authority.to_string(), 80),
    };
    if host.is_empty() {
        return Err(OtlpEndpointError::MissingHost);
    }
    Ok(OtlpEndpoint {
        host,
        port,
        path: path.to_string(),
    })
}

/// One metric family collected from Prometheus exposition lines: its HELP
/// description, its declared type, and its sample lines.
#[derive(Debug, Clone)]
struct OtlpMetric {
    name: String,
    description: String,
    /// Prometheus `# TYPE` value ("gauge", "counter", ...), empty when the
    /// exposition text carried no type comment.
    prom_type: String,
    samples: Vec<OtlpSample>,
}

/// One sample line: the label pairs and the raw value token.
#[derive(Debug, Clone)]
struct OtlpSample {
    labels: Vec<(String, String)>,
    value: String,
}

/// Parses one sample line of the Prometheus text format (`name value` or
/// `name{k="v",...} value [timestamp]`) into its name, labels and value.
/// Returns `None` when the line carries no value token.
fn parse_sample_line(line: &str) -> Option<(String, OtlpSample)> {
    match line.find('{') {
        Some(open) => {
            let name = line[..open].trim().to_string();
            let close = line[open..].find('}')? + open;
            let mut labels = Vec::new();
            for part in line[open + 1..close].split(',').map(str::trim) {
                if part.is_empty() {
                    continue;
                }
                let (key, value) = part.split_once('=')?;
                labels.push((
                    key.trim().to_string(),
                    value.trim().trim_matches('"').to_string(),
                ));
            }
            let remainder = &line[close + 1..];
            let value = remainder.split_whitespace().next()?.to_string();
            Some((name, OtlpSample { labels, value }))
        }
        None => {
            let mut parts = line.split_whitespace();
            let name = parts.next()?.to_string();
            let value = parts.next()?.to_string();
            Some((name, OtlpSample {
                labels: Vec::new(),
                value,
            }))
        }
    }
}

/// Converts rendered Prometheus exposition text into OTLP metric families,
/// preserving HELP descriptions, `# TYPE` declarations, label pairs and raw
/// value tokens.
fn otlp_metrics_from_prometheus(text: &str) -> Vec<OtlpMetric> {
    let mut families: BTreeMap<String, OtlpMetric> = BTreeMap::new();
    for raw_line in text.lines() {
        let line = raw_line.trim();
        if line.is_empty() {
            continue;
        }
        if let Some(remaining) = line.strip_prefix("# HELP ") {
            let mut parts = remaining.splitn(2, ' ');
            let name = parts.next().unwrap_or_default();
            let description = parts.next().unwrap_or_default();
            let family = families.entry(name.to_string()).or_insert_with(|| OtlpMetric {
                name: name.to_string(),
                description: String::new(),
                prom_type: String::new(),
                samples: Vec::new(),
            });
            family.description = description.to_string();
        } else if let Some(remaining) = line.strip_prefix("# TYPE ") {
            let mut parts = remaining.split_whitespace();
            let name = parts.next().unwrap_or_default();
            let prom_type = parts.next().unwrap_or_default();
            let family = families.entry(name.to_string()).or_insert_with(|| OtlpMetric {
                name: name.to_string(),
                description: String::new(),
                prom_type: String::new(),
                samples: Vec::new(),
            });
            family.prom_type = prom_type.to_string();
        } else if let Some((name, sample)) = parse_sample_line(line) {
            let family = families.entry(name.clone()).or_insert_with(|| OtlpMetric {
                name: name.clone(),
                description: String::new(),
                prom_type: String::new(),
                samples: Vec::new(),
            });
            family.samples.push(sample);
        }
    }
    families.into_values().collect()
}

/// Escapes a string for inclusion inside a JSON double-quoted token.
fn json_escape(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for c in input.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out
}

/// Renders one OTLP data point value token: integral values become
/// `"asInt":"<n>"`, everything else that parses as a finite float becomes
/// `"doubleValue":<n>`; unparseable tokens fall back to `"doubleValue":0`
/// rather than emitting invalid JSON.
fn otlp_value_field(value: &str) -> String {
    let trimmed = value.trim();
    if let Ok(int) = trimmed.parse::<i64>() {
        return format!("\"asInt\":\"{int}\"");
    }
    match trimmed.parse::<f64>() {
        Ok(double) if double.is_finite() => format!("\"doubleValue\":{}", double),
        _ => "\"doubleValue\":0".to_string(),
    }
}

/// Builds the OTLP/HTTP JSON payload (resourceMetrics -> scopeMetrics ->
/// metrics) for the given metric families, tagged with this exporter's
/// service name.
fn build_otlp_payload(metrics: &[OtlpMetric]) -> String {
    const SERVICE: &str = "factorio-metrics-exporter";
    let mut out = String::new();
    out.push_str("{\"resourceMetrics\":[{\"resource\":{\"attributes\":[{\"key\":\"service.name\",\"value\":{\"stringValue\":\"");
    out.push_str(&json_escape(SERVICE));
    out.push_str("\"}}]}");
    out.push_str(",\"scopeMetrics\":[{\"scope\":{\"name\":\"");
    out.push_str(&json_escape(SERVICE));
    out.push_str("\"},\"metrics\":[");
    for (i, metric) in metrics.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        out.push_str("{\"name\":\"");
        out.push_str(&json_escape(&metric.name));
        out.push('"');
        if !metric.description.is_empty() {
            out.push_str(",\"description\":\"");
            out.push_str(&json_escape(&metric.description));
            out.push('"');
        }
        let is_counter = metric.prom_type == "counter" || metric.name.ends_with("_total");
        out.push_str(if is_counter {
            ",\"counter\":{\"dataPoints\":["
        } else {
            ",\"gauge\":{\"dataPoints\":["
        });
        for (j, sample) in metric.samples.iter().enumerate() {
            if j > 0 {
                out.push(',');
            }
            out.push('{');
            if !sample.labels.is_empty() {
                out.push_str("\"labels\":[");
                for (k, (key, value)) in sample.labels.iter().enumerate() {
                    if k > 0 {
                        out.push(',');
                    }
                    out.push_str("{\"key\":\"");
                    out.push_str(&json_escape(key));
                    out.push_str("\",\"value\":{\"stringValue\":\"");
                    out.push_str(&json_escape(value));
                    out.push_str("\"}}");
                }
                out.push_str("],");
            }
            out.push_str(&otlp_value_field(&sample.value));
            out.push('}');
        }
        out.push_str("]}}");
    }
    out.push_str("]}]}]}");
    out
}

/// Writes a single-request HTTP/1.1 `POST` of `body` to `endpoint` and
/// returns the server's full response text. One connection per push,
/// `Connection: close`, which is sufficient for OTLP receivers.
fn post_otlp_json(endpoint: &OtlpEndpoint, body: &str) -> std::io::Result<String> {
    let addr = format!("{}:{}", endpoint.host, endpoint.port);
    let mut stream = TcpStream::connect(&addr)?;
    stream.set_write_timeout(Some(Duration::from_secs(10)))?;
    stream.set_read_timeout(Some(Duration::from_secs(10)))?;
    let host_header = if endpoint.port == 80 {
        endpoint.host.clone()
    } else {
        format!("{}:{}", endpoint.host, endpoint.port)
    };
    let request = format!(
        "POST {} HTTP/1.1\r\nHost: {}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
        endpoint.path, host_header, body.len(), body
    );
    stream.write_all(request.as_bytes())?;
    stream.flush()?;
    let mut response = Vec::new();
    stream.read_to_end(&mut response)?;
    Ok(String::from_utf8_lossy(&response).into_owned())
}

/// Converts `prometheus_text` into an OTLP/HTTP JSON payload and POSTs it to
/// `endpoint`. Returns the receiver's HTTP status line.
fn push_otlp_to_endpoint(
    endpoint: &OtlpEndpoint,
    prometheus_text: &str,
) -> Result<String, Box<dyn std::error::Error>> {
    let body = build_otlp_payload(&otlp_metrics_from_prometheus(prometheus_text));
    let response = post_otlp_json(endpoint, &body)?;
    Ok(response.lines().next().unwrap_or_default().to_string())
}

/// Parses `url`, converts `prometheus_text` into an OTLP/HTTP JSON payload
/// and POSTs it. Returns the receiver's HTTP status line. Convenience
/// wrapper used by the integration tests; the main loop validates the URL
/// once and then pushes through [`push_otlp_to_endpoint`] directly.
#[cfg(test)]
fn push_otlp_json(url: &str, prometheus_text: &str) -> Result<String, Box<dyn std::error::Error>> {
    let endpoint = parse_otlp_endpoint(url)?;
    push_otlp_to_endpoint(&endpoint, prometheus_text)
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

    // Resolve the optional OTLP/HTTP JSON push target up front so a
    // malformed --otlp-endpoint fails fast, like a bad Prometheus port.
    let otlp_endpoint = match args.otlp_endpoint.as_deref() {
        Some(url) => match parse_otlp_endpoint(url) {
            Ok(endpoint) => Some(endpoint),
            Err(e) => {
                eprintln!("invalid --otlp-endpoint {url}: {e}");
                return;
            }
        },
        None => None,
    };

    println!("Starting Factorio Metrics Exporter");
    println!("Save path: {}", args.save_path);
    println!("Prometheus port: {}", args.prom_port);
    println!("Interval: {} seconds", args.interval);
    if let Some(endpoint) = &otlp_endpoint {
        println!("OTLP endpoint: {}", endpoint.display_url());
    }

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
                        // Push the freshly rendered families to the OTLP
                        // endpoint (if configured) before the shared text
                        // is replaced, so both surfaces report the same
                        // values from this parse.
                        if let Some(endpoint) = &otlp_endpoint {
                            let endpoint_url = endpoint.display_url();
                            match push_otlp_to_endpoint(endpoint, &text) {
                                Ok(status_line) => {
                                    println!("Pushed OTLP JSON to {endpoint_url}: {status_line}")
                                }
                                Err(e) => {
                                    eprintln!("OTLP push to {endpoint_url} failed: {e}")
                                }
                            }
                        }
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

    #[test]
    fn otlp_endpoint_parses_host_port_and_path() {
        let endpoint = parse_otlp_endpoint("http://127.0.0.1:4318/v1/metrics").unwrap();
        assert_eq!(
            endpoint,
            OtlpEndpoint {
                host: "127.0.0.1".to_string(),
                port: 4318,
                path: "/v1/metrics".to_string(),
            }
        );
    }

    #[test]
    fn otlp_endpoint_defaults_port_and_path() {
        let endpoint = parse_otlp_endpoint("http://collector.internal").unwrap();
        assert_eq!(endpoint.host, "collector.internal");
        assert_eq!(endpoint.port, 80);
        assert_eq!(endpoint.path, "/");
        // The display form must round-trip through the parser.
        let reparsed = parse_otlp_endpoint(&endpoint.display_url()).unwrap();
        assert_eq!(reparsed.port, 80);
        assert_eq!(reparsed.path, "/");
    }

    #[test]
    fn otlp_endpoint_rejects_bad_urls() {
        assert!(matches!(
            parse_otlp_endpoint("https://h:1/v1/metrics"),
            Err(OtlpEndpointError::UnsupportedScheme(_))
        ));
        assert!(matches!(
            parse_otlp_endpoint("ftp://h"),
            Err(OtlpEndpointError::MissingScheme)
        ));
        assert!(matches!(
            parse_otlp_endpoint("not a url"),
            Err(OtlpEndpointError::MissingScheme)
        ));
        assert!(matches!(
            parse_otlp_endpoint("http://host:notaport/v1/metrics"),
            Err(OtlpEndpointError::InvalidPort(_))
        ));
        assert!(matches!(
            parse_otlp_endpoint("http:///v1/metrics"),
            Err(OtlpEndpointError::MissingHost)
        ));
    }

    #[test]
    fn otlp_sample_line_parses_name_labels_and_value() {
        let (name, sample) =
            parse_sample_line("factorio_ticks{surface=\"nauvis\",force=\"player\"} 12345 1700000000")
                .unwrap();
        assert_eq!(name, "factorio_ticks");
        assert_eq!(
            sample.labels,
            vec![
                ("surface".to_string(), "nauvis".to_string()),
                ("force".to_string(), "player".to_string())
            ]
        );
        assert_eq!(sample.value, "12345");

        let (name, sample) = parse_sample_line("factorio_current_tick 9876").unwrap();
        assert_eq!(name, "factorio_current_tick");
        assert!(sample.labels.is_empty());
        assert_eq!(sample.value, "9876");

        // A line with no value token is not a sample.
        assert!(parse_sample_line("just_a_name").is_none());
    }

    #[test]
    fn otlp_payload_from_prometheus_text() {
        let prom = "# HELP factorio_current_tick Current tick\n# TYPE factorio_current_tick gauge\nfactorio_current_tick 12345\n# HELP factorio_saves_parsed_total Total number of saves parsed\n# TYPE factorio_saves_parsed_total counter\nfactorio_saves_parsed_total 2\n";
        let payload = build_otlp_payload(&otlp_metrics_from_prometheus(prom));
        assert!(payload.starts_with("{\"resourceMetrics\":["), "payload: {payload}");
        assert!(payload.contains("\"key\":\"service.name\""));
        assert!(payload.contains("\"name\":\"factorio-metrics-exporter\""));
        assert!(payload.contains("\"name\":\"factorio_current_tick\""));
        assert!(payload.contains("\"description\":\"Current tick\""));
        assert!(payload.contains("\"gauge\":{\"dataPoints\":[{\"asInt\":\"12345\"}]}"));
        assert!(payload.contains("\"counter\":{\"dataPoints\":[{\"asInt\":\"2\"}]}"));
        assert!(payload.contains("factorio_saves_parsed_total"));
    }

    #[test]
    fn otlp_payload_carries_labels_and_double_values() {
        let prom = "factorio_ticks{surface=\"nauvis\"} 42\nfactorio_research 0.5\n";
        let payload = build_otlp_payload(&otlp_metrics_from_prometheus(prom));
        assert!(
            payload.contains(
                "\"labels\":[{\"key\":\"surface\",\"value\":{\"stringValue\":\"nauvis\"}}],\"asInt\":\"42\""
            ),
            "payload: {payload}"
        );
        assert!(payload.contains("\"doubleValue\":0.5"), "payload: {payload}");
    }

    #[test]
    fn otlp_payload_reflects_metric_value_changes() {
        let a =
            build_otlp_payload(&otlp_metrics_from_prometheus("factorio_current_tick 12345\n"));
        let b =
            build_otlp_payload(&otlp_metrics_from_prometheus("factorio_current_tick 99999\n"));
        assert_ne!(a, b);
        assert!(b.contains("\"asInt\":\"99999\""));
        assert!(!b.contains("12345"));
    }

    /// Finds the first occurrence of `needle` inside `haystack`.
    fn find_subsequence(haystack: &[u8], needle: &[u8]) -> Option<usize> {
        haystack.windows(needle.len()).position(|w| w == needle)
    }

    /// Returns the total request length (headers + declared body) once the
    /// `Content-Length` body bytes have all arrived, so the receiver thread
    /// knows when the request is complete.
    fn request_complete_length(bytes: &[u8]) -> Option<usize> {
        let head_end = find_subsequence(bytes, b"\r\n\r\n")?;
        let head = String::from_utf8_lossy(&bytes[..head_end]);
        let content_length = head
            .lines()
            .find_map(|line| {
                let lower = line.to_ascii_lowercase();
                lower
                    .strip_prefix("content-length:")
                    .and_then(|v| v.trim().parse::<usize>().ok())
            })
            .unwrap_or(0);
        let body_start = head_end + 4;
        let needed = body_start + content_length;
        (bytes.len() >= needed).then_some(needed)
    }

    /// Integration test: bind a local TCP listener on 127.0.0.1:0 and verify
    /// that the OTLP push POSTs to the right path with the JSON content type
    /// and a non-empty, well-formed body.
    #[test]
    fn otlp_push_posts_json_to_local_listener() {
        let listener = TcpListener::bind(("127.0.0.1", 0)).expect("bind local listener");
        let addr = listener.local_addr().expect("local addr");
        let received: Arc<Mutex<Vec<u8>>> = Arc::new(Mutex::new(Vec::new()));
        let receiver = Arc::clone(&received);
        let server = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().expect("accept OTLP push");
            let _ = stream.set_read_timeout(Some(Duration::from_secs(10)));
            let mut buf: Vec<u8> = Vec::new();
            let mut chunk = [0u8; 4096];
            loop {
                match stream.read(&mut chunk) {
                    Ok(0) => break,
                    Ok(n) => {
                        buf.extend_from_slice(&chunk[..n]);
                        if let Some(needed) = request_complete_length(&buf) {
                            buf.truncate(needed);
                            break;
                        }
                    }
                    Err(_) => break,
                }
            }
            let mut guard = receiver.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
            *guard = buf;
            let _ = stream
                .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
        });

        let url = format!("http://127.0.0.1:{}/v1/metrics", addr.port());
        let prom =
            "# HELP factorio_current_tick Current tick\n# TYPE factorio_current_tick gauge\nfactorio_current_tick 42\n";
        let status_line = push_otlp_json(&url, prom).expect("OTLP push succeeds");
        assert!(status_line.contains("200"), "unexpected status line: {status_line}");

        let bytes = {
            let guard = received.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
            guard.clone()
        };
        let request = String::from_utf8(bytes).expect("request is UTF-8");
        let (head, body) =
            request.split_once("\r\n\r\n").expect("request splits into head and body");
        let first_line = head.lines().next().unwrap_or_default();
        assert_eq!(first_line, "POST /v1/metrics HTTP/1.1");
        assert!(
            head.contains("Content-Type: application/json\r\n"),
            "head: {head}"
        );
        assert!(head.contains(&format!("Host: 127.0.0.1:{}\r\n", addr.port())));
        assert!(!body.is_empty(), "OTLP body must be non-empty");
        assert!(body.starts_with('{') && body.ends_with('}'));
        assert!(body.contains("\"resourceMetrics\""), "body: {body}");
        assert!(body.contains("\"name\":\"factorio_current_tick\""), "body: {body}");
        assert!(body.contains("\"asInt\":\"42\""), "body: {body}");
        // The declared Content-Length must equal the body actually sent.
        assert!(head.contains(&format!("Content-Length: {}\r\n", body.len())));

        server.join().expect("receiver thread finishes");
    }
}
