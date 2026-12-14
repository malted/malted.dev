pub mod map;

use std::collections::HashMap;
use std::env;
use tiny_http::{Header, Request, Response};
use url::Url;

use crate::base::location::LocationInfo;

// /api
pub fn api(request: Request, state: std::sync::Arc<parking_lot::RwLock<crate::State>>) {
    let choice = request
        .url()
        .split("/")
        .nth(2)
        .expect("a second url component")
        .split('?')
        .next()
        .unwrap();

    match choice {
        "location" => handle_location(request, state),
        _ => {
            let response = Response::from_string("Endpoint not found").with_status_code(404);
            let _ = request.respond(response);
        }
    }
}

fn handle_location(request: Request, state: std::sync::Arc<parking_lot::RwLock<crate::State>>) {
    let url_string = format!("http://localhost{}", request.url());
    let parsed_url = match Url::parse(&url_string) {
        Ok(url) => url,
        Err(_) => {
            let response = Response::from_string("Invalid URL").with_status_code(400);
            let _ = request.respond(response);
            return;
        }
    };

    // Parse query parameters
    let query_pairs: HashMap<String, String> = parsed_url.query_pairs().into_owned().collect();

    let provided_key = query_pairs.get("key").unwrap_or(&String::new()).clone();

    let secret_key = match env::var("SECRET_KEY") {
        Ok(key) => key,
        Err(_) => {
            let response =
                Response::from_string("Server configuration error").with_status_code(500);
            let _ = request.respond(response);
            return;
        }
    };

    if provided_key != secret_key {
        let response = Response::from_string("Unauthorized").with_status_code(401);
        let _ = request.respond(response);
        return;
    }

    let lat: f64 = match query_pairs.get("lat").and_then(|s| s.parse().ok()) {
        Some(v) => v,
        None => {
            let response = Response::from_string("Missing or invalid lat").with_status_code(400);
            let _ = request.respond(response);
            return;
        }
    };
    let lng: f64 = match query_pairs.get("lng").and_then(|s| s.parse().ok()) {
        Some(v) => v,
        None => {
            let response = Response::from_string("Missing or invalid lng").with_status_code(400);
            let _ = request.respond(response);
            return;
        }
    };
    let city = query_pairs.get("city").cloned().unwrap_or_default();
    let state_name = query_pairs.get("state").cloned().unwrap_or_default();
    let country = query_pairs.get("country").cloned().unwrap_or_default();

    let mut location_info = LocationInfo {
        lat,
        lng,
        city: city.clone(),
        state: state_name.clone(),
        country: country.clone(),
    };

    match env::var("LOCATION_HIDDEN_CITY") {
        Ok(hidden_city) => {
            eprintln!(
                "[location] LOCATION_HIDDEN_CITY={:?}, incoming city={:?}, match={}",
                hidden_city,
                city,
                city.eq_ignore_ascii_case(&hidden_city)
            );
            if city.trim().eq_ignore_ascii_case(&hidden_city.trim()) {
                eprintln!("[location] Hiding location: overriding to London");
                location_info = LocationInfo {
                    lat: 51.5074,
                    lng: -0.1278,
                    city: "London".into(),
                    state: "England".into(),
                    country: "United Kingdom".into(),
                };
            }
        }
        Err(e) => {
            eprintln!("[location] LOCATION_HIDDEN_CITY not set: {e}");
        }
    }

    eprintln!(
        "[location] Saving: lat={lat}, lng={lng}, city={city:?}, state={state_name:?}, country={country:?}"
    );

    if let (Ok(s), Some(tx)) = (
        serde_json::to_string(&location_info),
        crate::LOCATION_TX.get(),
    ) {
        let _ = tx.send(s);
    }

    let gh_city = location_info.city.clone();
    tokio::spawn(async move {
        crate::base::github::update_github_location(&gh_city).await;
    });

    {
        let mut state = state.write();
        state.location = Some(location_info);
    }

    let response_body = format!(
        "Location saved: lat={}, lng={}, city={}, state={}, country={}",
        lat, lng, city, state_name, country
    );
    let response = Response::from_string(response_body)
        .with_header(Header::from_bytes(&b"Content-Type"[..], &b"text/plain"[..]).unwrap());

    let _ = request.respond(response);
}
