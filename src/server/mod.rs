pub mod db;
pub mod protected;
pub mod render;
pub mod router;

use tiny_http::Request;

struct TextPageDetails {
    descriptors: Vec<String>,
    title: String,
    date: Option<String>,
    body: String,
}
impl std::str::FromStr for TextPageDetails {
    type Err = &'static str;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let mut parts = s.splitn(4, '\n');
        let mut next = || parts.next().ok_or("page is missing a header line");
        Ok(Self {
            descriptors: next()?.split_whitespace().map(String::from).collect(),
            title: next()?.to_owned(),
            date: next().ok().map(|s| s.to_owned()),
            body: next()?.to_owned(),
        })
    }
}

pub fn header<'a>(request: &'a Request, name: &'static str) -> Option<&'a str> {
    request
        .headers()
        .iter()
        .find(|h| h.field.equiv(name))
        .map(|h| h.value.as_str())
}

/// The visitor's IP. Behind the reverse proxy `remote_addr` is the proxy's
/// container address, so take the last `X-Forwarded-For` entry (the one the
/// proxy appended). Only trusted when the peer is private, so a direct
/// public request can't spoof it.
pub fn client_ip(request: &Request) -> Option<std::net::IpAddr> {
    let peer = request.remote_addr()?.ip();
    let from_proxy = match peer {
        std::net::IpAddr::V4(v4) => v4.is_private() || v4.is_loopback(),
        std::net::IpAddr::V6(v6) => v6.is_loopback() || v6.is_unique_local(),
    };
    if !from_proxy {
        return Some(peer);
    }
    header(request, "X-Forwarded-For")
        .and_then(|xff| xff.rsplit(',').next())
        .and_then(|ip| ip.trim().parse().ok())
        .or(Some(peer))
}

//
// fn fourohfour(request: Request) {
//     let mut file = ROOT_FILEZ_DIR.open("404.txt").expect("404.txt missing");
//
//     let mut contents = String::new();
//     file.read_to_string(&mut contents)
//         .expect(&format!("Coundn't read file {:?}", file));
//
//     let details = contents
//         .parse::<PageDetails>()
//         .expect("a valid 404.txt file");
//
//     paper_page(request, &details);
// }
//
// pub fn read_filez(request: Request) {
//     let (status, mut file) = match open(request.url()) {
//         Some(f) => (200, f),
//         None => (
//             404,
//             ROOT_FILEZ_DIR.open("404.txt").expect("404.txt missing"),
//         ),
//     };
//
//     let mut contents = String::new();
//     file.read_to_string(&mut contents)
//         .expect(&format!("Coundn't read file {:?}", file));
//
//     let mut details: PageDetails = contents.parse().unwrap();
//
//     {
//         if details.descriptors.len() < 4 || details.descriptors[0] != "MALTEDDEV" {
//             panic!("bad descriptors")
//         }
//         if details.descriptors[2] == "TSCNET" {
//             if let Some(addr) = request.remote_addr()
//                 && let Some(tailnet_name) = from_tailnet(addr)
//             {
//                 details.descriptors[2] = format!("TSCNET:{tailnet_name}");
//             } else {
//                 return fourohfour(request);
//             };
//         }
//     }
//
//     render_gated(request, &details)
// }
