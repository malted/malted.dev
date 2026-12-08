use std::{error::Error, sync::LazyLock};

use cap_std::{ambient_authority, fs::Dir};
use tiny_http::{Header, Request, Response};

use crate::server::{
    TextPageDetails,
    protected::{self, from_tailnet},
    render::{doc, paper_page},
};

static ROOT_FILEZ_DIR: LazyLock<Dir> = LazyLock::new(|| {
    Dir::open_ambient_dir(
        std::env::var("ROOT_FILEZ_DIR").expect("a ROOT_FILEZ_DIR env var"),
        ambient_authority(),
    )
    .expect("to be able to open a cap_std dir with ambient authority at ROOT_FILEZ_DIR")
});

/// The source of a page, by file extension.
pub enum Page {
    Text(String),
    Typst(String),
    Redirect(String),
}

/// Extensions tried for a path, in priority order.
const PAGE_KINDS: [(&str, fn(String) -> Page); 3] = [
    ("typ", Page::Typst),
    ("txt", Page::Text),
    ("redirect", Page::Redirect),
];

/// Reads the page a request URL points at: `/a/b` is `a/b.{typ,txt}` under
/// ROOT_FILEZ_DIR, and `/` is `index`.
pub fn open(url: &str) -> Option<Page> {
    let path = url.split(['?', '#']).next()?;
    let segs: Vec<&str> = path.split('/').filter(|s| !s.is_empty()).collect();

    let valid = |s: &&str| {
        s.len() <= 64
            && s.bytes()
                .all(|b| matches!(b, b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_'))
    };
    if segs.len() > 8 || !segs.iter().all(valid) {
        return None;
    }

    let stem = if segs.is_empty() {
        "index".to_owned()
    } else {
        segs.join("/")
    };

    PAGE_KINDS.iter().find_map(|(ext, page)| {
        ROOT_FILEZ_DIR
            .read_to_string(format!("{stem}.{ext}"))
            .ok()
            .map(page)
    })
}

fn redirect(request: Request, url: String) -> Result<(), Box<dyn Error>> {
    let mut stream = request.into_writer();
    stream.write_all(b"HTTP/1.1 301 Moved Permanently\r\n")?;
    stream.write_all(format!("Location: {url}\r\n").as_bytes())?;
    stream.write_all(b"Content-Length: 0\r\n")?;
    stream.write_all(b"\r\n")?;
    stream.flush()?;
    Ok(())
}

pub async fn handle_catchall_request(
    request: Request,
    state: std::sync::Arc<parking_lot::RwLock<crate::State>>,
) -> Result<(), Box<dyn Error>> {
    let url = request.url();
    let (status, text) = match open(url) {
        Some(Page::Typst(src)) => return doc::compile(request, src, 200),
        Some(Page::Text(text)) => (200, text),
        Some(Page::Redirect(url)) => return redirect(request, url),
        None => (404, ROOT_FILEZ_DIR.read_to_string("404.txt")?),
    };

    println!("{:?}", crate::server::header(&request, "User-Agent"));
    let their_ip = crate::server::client_ip(&request);
    let text = crate::server::render::replace_emojis(text, their_ip, state).await;

    let mut details: TextPageDetails = text.parse()?;

    if details.descriptors.len() < 3 || details.descriptors[0] != "MALTEDDEV" {
        panic!("{url}: details.descriptors.len() < 3 || details.descriptors[0] != \"MALTEDDEV\"");
    }

    let allowed = match details.descriptors[2].as_str() {
        "PUBNET" => true,
        "PASNET" => {
            if !protected::correct_password(&request) {
                let challenge =
                    Header::from_bytes(&b"WWW-Authenticate"[..], &b"Basic realm=\"Notes\""[..])
                        .unwrap();
                request.respond(Response::empty(401).with_header(challenge))?;
                return Ok(());
            }
            true
        }
        // Caddy sets this only on the tailnet-only listener and strips it on
        // the public one; the app isn't reachable except through Caddy.
        "TSCNET" if crate::server::header(&request, "X-Via-Tailnet") == Some("1") => {
            let name = crate::server::client_ip(&request)
                .and_then(from_tailnet)
                .unwrap_or_else(|| "tailnet".into());
            details.descriptors[2] = format!("TSCNET:{name}");
            true
        }
        "TSCNET" => false,
        n => panic!("Typo in file for request path {url} - unrecognised network: {n}"),
    };

    let headers = request.headers().to_owned();
    let mut stream = request.into_writer();

    if allowed {
        paper_page(&mut stream, headers, &details, status).await;
    } else {
        paper_page(
            &mut stream,
            headers,
            &ROOT_FILEZ_DIR
                .read_to_string("404.txt")?
                .parse::<TextPageDetails>()?,
            404,
        )
        .await;
    }

    //     loop {
    //         tokio::time::sleep(tokio::time::Duration::from_secs(1)).await;
    //
    //         let content = "\t\tGermany";
    //         let chunk = format!("{:x}\r\n{}\r\n", content.len(), content);
    //         if let Err(e) = stream.write_all(chunk.as_bytes()).and_then(|_| stream.flush()) {
    //             println!("client disconnected: {e}");
    //             return Ok(());
    //         }
    //     }

    Ok(())
}
