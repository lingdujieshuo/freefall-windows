//! Find LocModel (locmodel.com) on this computer: its llama.cpp server
//! answers the OpenAI API on 127.0.0.1:8686 by default (the next free port
//! when that one is taken), Strata on 18080 and Magnitude on 10100.
//! Loopback only, plain HTTP, no dependencies.

use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::time::Duration;

use serde::Serialize;

/// Whether the model llama.cpp serves at `base_url` can see images
/// (`/props` → `modalities.vision`). None when the server does not say.
pub fn vision(base_url: &str) -> Option<bool> {
    let rest = base_url.strip_prefix("http://")?;
    let authority = rest.split('/').next()?;
    let addr: SocketAddr = authority.replace("localhost", "127.0.0.1").parse().ok()?;
    if !addr.ip().is_loopback() {
        return None;
    }
    let body = http_get(addr, "/props", Duration::from_millis(800)).ok()?;
    vision_of(&body)
}

pub fn vision_of(props: &str) -> Option<bool> {
    let v: serde_json::Value = serde_json::from_str(props).ok()?;
    v.get("modalities")?.get("vision")?.as_bool()
}

#[derive(Serialize, Debug, Clone, PartialEq)]
pub struct Found {
    /// What answered: llama.cpp, Strata or Magnitude.
    pub engine: &'static str,
    /// OpenAI-compatible base URL, e.g. http://127.0.0.1:8686/v1
    pub base_url: String,
    /// Model ids from /models (the running model first).
    pub models: Vec<String>,
    /// The model can see images (llama.cpp's /props); None: not reported.
    pub vision: Option<bool>,
}

/// Where LocModel's engines listen, in the order they are tried.
pub fn candidates() -> Vec<(&'static str, u16, &'static str)> {
    let mut c: Vec<(&'static str, u16, &'static str)> = (8686..=8695).map(|p| ("llama.cpp", p, "/v1")).collect();
    c.push(("Strata", 18080, "/v1"));
    c.push(("Magnitude", 10100, "/inference/v1"));
    c
}

/// Every LocModel engine that answers now.
pub fn detect() -> Vec<Found> {
    let handles: Vec<_> = candidates()
        .into_iter()
        .map(|(engine, port, prefix)| {
            std::thread::spawn(move || {
                let addr = SocketAddr::from(([127, 0, 0, 1], port));
                let body = http_get(addr, &format!("{prefix}/models"), Duration::from_millis(800)).ok()?;
                let models = model_ids(&body)?;
                let base_url = format!("http://127.0.0.1:{port}{prefix}");
                let vision = if engine == "llama.cpp" { vision(&base_url) } else { None };
                Some(Found {
                    engine,
                    base_url,
                    models,
                    vision,
                })
            })
        })
        .collect();
    handles.into_iter().filter_map(|h| h.join().ok().flatten()).collect()
}

/// `{"data":[{"id":...}]}` (OpenAI) or `{"models":[{"name"|"model":...}]}` (llama.cpp).
pub fn model_ids(body: &str) -> Option<Vec<String>> {
    let v: serde_json::Value = serde_json::from_str(body).ok()?;
    let mut ids = Vec::new();
    for key in ["data", "models"] {
        for m in v.get(key).and_then(|d| d.as_array()).into_iter().flatten() {
            for field in ["id", "model", "name"] {
                if let Some(id) = m.get(field).and_then(|x| x.as_str())
                    && !id.is_empty()
                {
                    if !ids.iter().any(|x| x == id) {
                        ids.push(id.to_string());
                    }
                    break;
                }
            }
        }
    }
    (v.get("data").is_some() || v.get("models").is_some()).then_some(ids)
}

fn http_get(addr: SocketAddr, path: &str, timeout: Duration) -> Result<String, String> {
    let mut s = TcpStream::connect_timeout(&addr, timeout).map_err(|e| e.to_string())?;
    s.set_read_timeout(Some(timeout * 2)).map_err(|e| e.to_string())?;
    s.set_write_timeout(Some(timeout)).map_err(|e| e.to_string())?;
    let request = format!("GET {path} HTTP/1.1\r\nHost: {addr}\r\nAccept: application/json\r\nConnection: close\r\n\r\n");
    s.write_all(request.as_bytes()).map_err(|e| e.to_string())?;
    let mut raw = Vec::new();
    s.take(4 << 20).read_to_end(&mut raw).map_err(|e| e.to_string())?;
    parse_response(&raw)
}

/// The body of a 200 response (Content-Length, chunked or close-delimited).
pub fn parse_response(raw: &[u8]) -> Result<String, String> {
    let split = raw.windows(4).position(|w| w == b"\r\n\r\n").ok_or("no HTTP header")?;
    let head = String::from_utf8_lossy(&raw[..split]).to_ascii_lowercase();
    let body = &raw[split + 4..];
    if !head.starts_with("http/1.1 200") && !head.starts_with("http/1.0 200") {
        return Err(head.lines().next().unwrap_or_default().to_string());
    }
    let body = if head.contains("transfer-encoding: chunked") {
        dechunk(body)?
    } else {
        body.to_vec()
    };
    String::from_utf8(body).map_err(|e| e.to_string())
}

fn dechunk(mut b: &[u8]) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    loop {
        let eol = b.windows(2).position(|w| w == b"\r\n").ok_or("bad chunk")?;
        let size_text = String::from_utf8_lossy(&b[..eol]);
        let size = usize::from_str_radix(size_text.split(';').next().unwrap_or("").trim(), 16)
            .map_err(|_| "bad chunk size")?;
        b = &b[eol + 2..];
        if size == 0 {
            return Ok(out);
        }
        if b.len() < size {
            return Err("short chunk".into());
        }
        out.extend_from_slice(&b[..size]);
        b = b.get(size + 2..).unwrap_or(&[]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_model_lists_of_both_shapes() {
        let openai = r#"{"object":"list","data":[{"id":"Qwen3.6-27B-Q4_K_M.gguf","object":"model"}]}"#;
        assert_eq!(model_ids(openai), Some(vec!["Qwen3.6-27B-Q4_K_M.gguf".to_string()]));
        let llama = r#"{"models":[{"name":"gemma-4","model":"gemma-4"}],"data":[{"id":"gemma-4"}]}"#;
        assert_eq!(model_ids(llama), Some(vec!["gemma-4".to_string()]));
        assert_eq!(model_ids(r#"{"error":"x"}"#), None);
    }

    #[test]
    fn reads_whether_the_model_sees_images() {
        assert_eq!(vision_of(r#"{"modalities":{"vision":true,"audio":false}}"#), Some(true));
        assert_eq!(vision_of(r#"{"modalities":{"vision":false}}"#), Some(false));
        assert_eq!(vision_of(r#"{"default_generation_settings":{}}"#), None);
        assert_eq!(vision("http://10.0.0.2:8686/v1"), None, "loopback only");
    }

    #[test]
    fn parses_plain_and_chunked_responses() {
        let plain = b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\n{}";
        assert_eq!(parse_response(plain).unwrap(), "{}");
        let chunked = b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n4\r\n{\"a\"\r\n3\r\n:1}\r\n0\r\n\r\n";
        assert_eq!(parse_response(chunked).unwrap(), "{\"a\":1}");
        assert!(parse_response(b"HTTP/1.1 404 Not Found\r\n\r\n").is_err());
    }

    #[test]
    fn finds_a_server_on_a_locmodel_port() {
        use std::net::TcpListener;
        // Only if 8695 (the last llama.cpp candidate) is free here.
        let Ok(l) = TcpListener::bind("127.0.0.1:8695") else { return };
        let t = std::thread::spawn(move || {
            for _ in 0..2 {
                if let Ok((mut c, _)) = l.accept() {
                    let mut req = Vec::new();
                    let mut buf = [0u8; 1024];
                    while !req.windows(4).any(|w| w == b"\r\n\r\n") {
                        let n = c.read(&mut buf).unwrap_or(0);
                        if n == 0 {
                            break;
                        }
                        req.extend_from_slice(&buf[..n]);
                    }
                    let body = if String::from_utf8_lossy(&req).starts_with("GET /props") {
                        r#"{"modalities":{"vision":true}}"#
                    } else {
                        r#"{"data":[{"id":"qwen3.6-vl"}]}"#
                    };
                    let _ = write!(c, "HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n{body}", body.len());
                }
            }
        });
        let found = detect();
        t.join().unwrap();
        assert!(
            found
                .iter()
                .any(|f| f.base_url == "http://127.0.0.1:8695/v1" && f.models == ["qwen3.6-vl"] && f.vision == Some(true)),
            "{found:?}"
        );
    }
}
