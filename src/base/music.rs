use chrono::{DateTime, Datelike, Utc};
use chrono_humanize::HumanTime;
use serde_json::Value;

type Error = Box<dyn std::error::Error + Send + Sync>;

#[derive(Debug)]
pub struct SongInfo {
    pub now_playing: bool,
    pub track: String,
    pub artist: String,
    pub ago: Option<String>,
    pub month_artist: Option<String>,
}

static KOITO_URL_BASE: &str = "https://music.malted.dev/apis/web/v1";

pub async fn now_playing() -> Result<SongInfo, Error> {
    let now = Utc::now();
    let (playing_now, last_listen, month_artist) = tokio::join!(
        get("now-playing".to_string()),
        // Koito returns nothing without a timeframe.
        get("listens?limit=1&period=all_time".to_string()),
        get(format!("top/artists?limit=1&year={}&month={}", now.year(), now.month())),
    );

    let (now_playing, track, ago) = match playing_now? {
        np if np["currently_playing"].as_bool() == Some(true) => (true, np["track"].clone(), None),
        _ => {
            // Most recent first.
            let listen = last_listen?.pointer("/items/0").cloned().ok_or("no listens")?;
            let ago = listen["time"]
                .as_str()
                .and_then(|t| DateTime::parse_from_rfc3339(t).ok())
                .map(|t| HumanTime::from(t).to_string());
            (false, listen["track"].clone(), ago)
        }
    };

    let str_at = |v: &Value, p: &str| v.pointer(p).and_then(Value::as_str).map(str::to_string);

    Ok(SongInfo {
        now_playing,
        track: str_at(&track, "/title").ok_or("track not a valid str")?,
        artist: str_at(&track, "/artists/0/name").ok_or("artist not a valid str")?,
        ago,
        month_artist: month_artist
            .map(|v| str_at(&v, "/items/0/item/name"))
            .unwrap_or_else(|e| {
                eprintln!("koito month artist: {e}");
                None
            }),
    })
}

async fn get(path: String) -> Result<Value, Error> {
    Ok(reqwest::get(format!("{KOITO_URL_BASE}/{path}"))
        .await?
        .error_for_status()?
        .json()
        .await?)
}
