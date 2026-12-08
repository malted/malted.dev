use parking_lot::RwLock;
use rand::prelude::IndexedRandom;
use serde::Deserialize;
use std::io::Read;
use std::sync::mpsc::Sender;
use std::sync::{Arc, OnceLock};
use tiny_http::{Method, Request, Response};
use tokio::time::Duration;
use url::Url;

use crate::base::location::LocationInfo;
use crate::base::music::SongInfo;
use crate::base::{clash, music};
use crate::server::router::handle_catchall_request;

mod api;
mod base;
mod server;

#[derive(Deserialize, Debug, Clone)]
struct ReadingListItem {
    date_added: Option<String>,
    title: Option<String>,
    url: String,
}

#[derive(Debug)]
struct State {
    song_info: Option<SongInfo>,
    reading_list: Vec<ReadingListItem>,
    last_clash_battle: Option<crate::base::clash::ClashBattle>,
    location: Option<LocationInfo>,
}

pub static LOCATION_TX: OnceLock<Sender<String>> = OnceLock::new();

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    dotenv::dotenv().ok();

    tokio::spawn(async {
        let mut term =
            tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()).unwrap();
        tokio::select! { _ = term.recv() => {}, _ = tokio::signal::ctrl_c() => {} }
        std::process::exit(0);
    });

    let db_path = std::env::var("DB_PATH").unwrap_or_else(|_| "db.sqlite".into());
    crate::server::db::start(&db_path);

    let state = Arc::new(RwLock::new(State {
        song_info: None,
        reading_list: vec![],
        last_clash_battle: None,
        location: None,
    }));

    start_jobs(state.clone());

    let port = std::env::var("PORT").unwrap_or("3000".to_string());

    let server = tiny_http::Server::http(format!("0.0.0.0:{port}")).unwrap();
    println!("Started at http://localhost:{port}");

    for request in server.incoming_requests() {
        let url_string = format!("http://localhost{}", request.url());
        let parsed = match Url::parse(&url_string) {
            Ok(u) => u,
            Err(_) => {
                let _ = request.respond(Response::empty(400));
                continue;
            }
        };

        let service: String = parsed
            .path_segments()
            .and_then(|mut seg| seg.next())
            .map(str::to_owned)
            .unwrap_or_default();

        let state_clone = state.clone();
        tokio::spawn(async move {
            if request.url() == "/???" {
                return;
            }

            match service.as_str() {
                "location" => crate::base::location::location(request, state_clone),
                "api" => api::api(request, state_clone),
                _ => handle_catchall_request(request, state_clone).await.unwrap(),
            }
        });
    }

    Ok(())
}

fn start_jobs(state: Arc<RwLock<State>>) {
    tokio::spawn(async move {
        loop {
            match music::now_playing().await {
                Ok(info) => state.write().song_info = Some(info),
                Err(e) => eprintln!("failed to fetch now playing: {e}"),
            }

            match clash::last_battles().await {
                Ok(battles) => {
                    // Find the first ladder game (there are so many party modes now...tsk)
                    let last_ladder_game = battles.iter().find(|b| {
                        let my_tag = std::env::var("CLASH_ROYALE_TAG")
                            .expect("an env var named CLASH_ROYALE_TAG");
                        b.team
                            .iter()
                            .find(|t| t.tag.replace("#", "%23") == my_tag)
                            .map(|m| m.trophy_change.is_some())
                            .unwrap_or(false)
                    });
                    state.write().last_clash_battle = last_ladder_game.cloned();
                }
                Err(e) => eprintln!("failed to fetch clash battles: {e}"),
            }

            tokio::time::sleep(Duration::from_secs(60)).await;
        }
    });
}

fn reading_list(mut request: Request, state: Arc<RwLock<State>>) {
    println!("Reading list");
    match request.method() {
        Method::Post => {
            if request
                .headers()
                .iter()
                .find(|h| h.field.equiv("Authorization"))
                .map(|h| h.value.as_str())
                != Some(&std::env::var("SECRET_KEY").expect("failed to find env var SECRET_KEY"))
            {
                return request.respond(Response::empty(401)).unwrap();
            }

            let limit = 1 << 20; // 1MiB
            let mut buf = Vec::new();
            request
                .as_reader()
                .take(limit + 1)
                .read_to_end(&mut buf)
                .unwrap();
            if buf.len() as u64 > limit {
                return request.respond(Response::empty(413)).unwrap();
            }

            let body: Vec<ReadingListItem> = serde_json::from_slice(&buf).unwrap();
            (*state.write()).reading_list = body;
            println!("updated");

            return request.respond(Response::empty(200)).unwrap();
        }
        Method::Get => {
            let reading_list = (*state.read()).reading_list.to_owned();
            let reading_list_item = match reading_list.choose(&mut rand::rng()) {
                Some(item) => item,
                None => &ReadingListItem {
                    date_added: Some(String::new()),
                    title: Some(String::new()),
                    url: "https://www.wired.com/2000/04/joy-2/".to_string(),
                },
            };

            let header =
                tiny_http::Header::from_bytes(&b"Location"[..], reading_list_item.url.as_bytes())
                    .unwrap();
            return request
                .respond(Response::empty(307).with_header(header))
                .unwrap();
        }
        _ => {
            return request.respond(Response::empty(501)).unwrap();
        }
    }
}

// fn root(request: Request, state: Arc<RwLock<State>>) {
//     let utc_now = chrono::Utc::now();
//     let month_fmt = utc_now.format("%b");
//     let year_fmt = utc_now.format("%Y");
//     let top_right = format!("{month_fmt} {year_fmt}");
//
//     // paper_page(
//     //     request,
//     //     "PROFILE CIRCULAR REV 10",
//     //     &body,
//     //     Some(("MALTED.DEV", &top_right)),
//     // );
// }

// fn root(request: Request, state: Arc<RwLock<State>>) {
//     // let ip = "1.1.1.1"; // Replace with your target IP
//     // let hops = traceroute::Traceroute::new(ip).unwrap().collect::<Vec<_>>();
//     // for hop in hops {
//     //     println!("{:?}", hop);
//     // }

//     let body = BODY_RAW
//         .replace(
//             "🏠",
//             &request
//                 .remote_addr()
//                 .unwrap_or(&SocketAddr::V4(SocketAddrV4::new(
//                     Ipv4Addr::new(127, 0, 0, 1),
//                     8080,
//                 )))
//                 .ip()
//                 .to_string(),
//         )
//         .replace("🎵", &song_string);

//     let is_terminal = if let Some(ua) = &request
//         .headers()
//         .iter()
//         .find(|h| h.field.as_str() == "User-Agent")
//     {
//         ua.value.as_str().contains("crlus")
//     } else {
//         false
//     };

//     let mut stream = request.into_writer();

//     stream_http(&mut stream, false);

//     if is_terminal {
//         let t = std::env::var("SECRET_2").unwrap();
//         let mut bin = "".to_string();
//         for character in t.clone().into_bytes() {
//             bin += &format!("0{:b} ", character);
//         }
//         let bin = bin.replace("0", ":").replace("1", "：");
//         let bin = bin + "\r\n";

//         stream.write_all(bin.as_bytes()).unwrap();
//         stream.write_all(b"\r\n").unwrap(); // End the header section.

//         for c in std::env::var("SECRET_1").unwrap().lines() {
//             stream_writable(&mut stream, "\u{001b}[2J\u{001b}[H");
//             stream_writable(&mut stream, &c.to_string());
//             stream_writable(&mut stream, "\n");
//             thread::sleep(Duration::from_millis(700));
//         }
//     } else {
//         stream.write_all(b"\r\n").unwrap(); // End the header section
//         stream_header(&mut stream);
//         for c in body.chars() {
//             stream_writable(&mut stream, &c.to_string());
//             thread::sleep(Duration::from_micros(1_000));
//         }
//     };

//     stream.write_all(b"0\r\n\r\n").unwrap(); // End
//     stream.flush().unwrap();
// }
