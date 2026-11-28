pub mod protected;
pub mod render;
pub mod router;

use cap_std::{ambient_authority, fs::Dir};
use std::{error::Error, io::Read, sync::LazyLock};
use tiny_http::{Header, Request, Response};

use crate::base::location::LocationInfo;

enum PageType {
    Text(TextPageDetails),
    Typst,
}

struct TextPageDetails {
    descriptors: Vec<String>,
    title: String,
    date: Option<String>,
    body: String,
}
impl TextPageDetails {
    fn descriptors_joined(&self) -> String {
        self.descriptors.join(" ")
    }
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
