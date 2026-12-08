use reqwest::Client;
use serde::Serialize;
use std::{io::Write, sync::LazyLock, time::Duration};
use tiny_http::Request;
use url::Url;

static GEOIP_CLIENT: LazyLock<Client> = LazyLock::new(|| {
    Client::builder()
        .timeout(Duration::from_millis(300))
        .build()
        .unwrap()
});

#[derive(Debug, Serialize)]
pub struct LocationInfo {
    pub lat: f64,
    pub lng: f64,
    pub city: String,
    pub state: String,
    pub country: String,
}
impl LocationInfo {
    pub async fn from_ip(ip: String) -> Option<Self> {
        let base = std::env::var("GEOIP_URL").unwrap_or_else(|_| "http://localhost:8080".into());
        let url = format!("{base}/{ip}");

        let j = GEOIP_CLIENT
            .get(url)
            .send()
            .await
            .ok()?
            .json::<serde_json::Value>()
            .await
            .ok()?;
        let j = j.as_object()?;

        println!("{:?}", j);

        Some(Self {
            lat: j.get("latitude")?.as_str()?.parse().ok()?,
            lng: j.get("longitude")?.as_str()?.parse().ok()?,
            city: j.get("city")?.as_str()?.to_string(),
            state: j.get("stateprov")?.as_str()?.to_string(),
            country: j.get("country")?.as_str()?.to_string(),
        })
    }
}

pub fn location(request: Request, state: std::sync::Arc<parking_lot::RwLock<crate::State>>) {
    let request_url = Url::parse(&format!("http://example.com{}", request.url())).unwrap();

    let last_path_segment = request_url
        .path_segments()
        .and_then(|segments| segments.last());

    let is_dark = match last_path_segment {
        Some("dark") => true,
        Some("light") => false,
        _ => {
            let mut stream = request.into_writer();
            stream
                .write_all(b"HTTP/1.1 400 Bad Request\r\n\r\n")
                .unwrap();
            stream.flush().unwrap();
            return;
        }
    };

    let state = state.read();
    let snapshot_url = crate::api::map::generate_url(&state.location, is_dark);

    let mut stream = request.into_writer();
    stream.write_all(b"HTTP/1.1 302 Found\r\n").unwrap();
    stream
        .write_all(format!("Location: {snapshot_url}\r\n").as_bytes())
        .unwrap();
    stream
        .write_all(b"Cache-Control: no-cache, no-store, must-revalidate\r\n")
        .unwrap();
    stream.write_all(b"Content-Length: 0\r\n").unwrap();
    stream.write_all(b"\r\n").unwrap();
    stream.flush().unwrap();
}
