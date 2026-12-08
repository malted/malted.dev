use crate::server::TextPageDetails;
use std::io::Write;
use tiny_http::{Request, Response};

pub use text::{paper_page, replace_emojis};

mod text {
    use tiny_http::Header;

    use crate::base::location::LocationInfo;

    use super::*;

    #[allow(private_interfaces)]
    pub async fn paper_page(
        stream: &mut Box<dyn Write + Send>,
        headers: Vec<Header>,
        details: &TextPageDetails,
        status: i32,
    ) {
        let mut line_max = 60;

        let user_agent = headers
            .iter()
            .find(|h| h.field.as_str() == "User-Agent")
            .map(|h| h.value.as_str().to_owned());

        if let Some(ref ua) = user_agent {
            if ua.to_lowercase().contains("mobile") {
                line_max = 38;
            }
        }

        // let mut stream = request.into_writer();
        stream_http(stream, true, status);
        stream_header(stream);

        let title_length = details.title.chars().count();
        let title_px = (line_max - title_length) / 2;

        let mut formatted = String::from("\n\n");

        let descriptors_joined = details.descriptors.join(" ");
        let padding =
            line_max - descriptors_joined.len() - details.date.as_ref().map_or(0, |d| d.len());
        formatted += &descriptors_joined;
        formatted += &" ".repeat(padding);
        if let Some(date) = &details.date {
            formatted += &date
        };
        formatted += "\n\n\n";

        formatted += &" ".repeat(title_px - 2);
        formatted += "┌";
        formatted += &"─".repeat(title_length + 2);
        formatted += "┐\n";
        formatted += &" ".repeat(title_px - 2);
        formatted += "│ ";
        formatted += &details.title;
        formatted += " │\n";
        formatted += &" ".repeat(title_px - 2);
        formatted += "└";
        formatted += &"─".repeat(title_length + 2);
        formatted += "┘";
        formatted += "\n\n";
        formatted += &"═".repeat(line_max);
        formatted += "\n\n";
        formatted += &details.body;
        formatted += "\n\n";

        let broken_lines: String = formatted
            .lines()
            .map(|line| {
                let mut result = String::new();
                let mut remaining = line;

                while !remaining.is_empty() {
                    if remaining.chars().count() <= line_max {
                        result.push_str(remaining);
                        break;
                    }

                    let chars: Vec<char> = remaining.chars().collect();
                    let mut break_point = line_max;
                    for i in (0..line_max).rev() {
                        if chars[i] == ' ' {
                            break_point = i;
                            break;
                        }
                    }

                    let byte_index = remaining
                        .char_indices()
                        .nth(break_point)
                        .map(|(byte_idx, _)| byte_idx)
                        .unwrap_or(remaining.len());

                    let (current_part, rest) = remaining.split_at(byte_index);
                    result.push_str(current_part.trim_end());
                    result.push('\n');
                    remaining = rest.trim_start();
                }

                result.push('\n');
                result
            })
            .collect();

        for (line_idx, line) in broken_lines.lines().enumerate() {
            let margin = format!(" {} |  ", if line_idx % 3 == 1 { "◯" } else { " " });
            let line = margin + line + "\n";

            for c in line.chars() {
                stream_writable(stream, &c.to_string());

                if c != '\n' && c != ' ' {
                    tokio::time::sleep(tokio::time::Duration::from_micros(5_000)).await;
                }
            }
        }

        stream.write_all(b"0\r\n\r\n").unwrap();
        stream.flush().unwrap();
    }

    pub fn stream_writable(stream: &mut Box<dyn Write + Send + 'static>, content: &str) {
        stream
            .write_all(format!("{:x}\r\n{}\r\n", content.len(), content).as_bytes())
            .unwrap();
        stream.flush().unwrap();
    }

    fn stream_header(stream: &mut Box<dyn Write + Send + 'static>) {
        let zero_width_spaces: String = std::iter::repeat('\u{200B}').take(342).collect();
        stream.write_all(b"402\r\n").unwrap();
        stream.write_all(zero_width_spaces.as_bytes()).unwrap();
        stream.write_all(b"\r\n").unwrap();
        stream.flush().unwrap();
    }

    fn stream_http(stream: &mut Box<dyn Write + Send + 'static>, finish: bool, status_code: i32) {
        let phrase = tiny_http::StatusCode::from(status_code).default_reason_phrase();
        let status_line = format!("HTTP/1.1 {status_code} {phrase}\r\n");

        stream.write_all(status_line.as_bytes()).unwrap();
        stream.write_all(b"Transfer-Encoding: chunked\r\n").unwrap();
        stream
            .write_all(b"Content-Type: text/plain; charset=utf-8\r\n")
            .unwrap();

        if finish {
            stream.write_all(b"\r\n").unwrap();
        }
    }

    pub async fn replace_emojis(
        raw: String,
        their_ip: Option<std::net::IpAddr>,
        state: std::sync::Arc<parking_lot::RwLock<crate::State>>,
    ) -> String {
        use geo::{Distance, Haversine};

        let their_location = match their_ip {
            Some(ip) => LocationInfo::from_ip(ip.to_string()).await,
            None => None,
        };

        let location_string = match (&state.read().location, their_location) {
            (Some(me_loc), Some(their_loc)) => {
                let me = geo::point!(x: me_loc.lng, y: me_loc.lat);
                let you = geo::point!(x: their_loc.lng, y: their_loc.lat);
                let distance = Haversine.distance(me, you) as isize / 1_000;

                let is_uk = me_loc.country.eq_ignore_ascii_case("UK")
                    || me_loc.country.eq_ignore_ascii_case("United Kingdom")
                    || me_loc.country.eq_ignore_ascii_case("GB");
                // The geoip API returns ISO codes; my updater sends full names.
                let my_code = match me_loc.country.to_ascii_lowercase().as_str() {
                    "united states" | "usa" => "US",
                    "canada" => "CA",
                    "france" => "FR",
                    _ => me_loc.country.as_str(),
                };
                let same_country = my_code.eq_ignore_ascii_case(&their_loc.country);

                let where_i_am = if is_uk {
                    "at home in the UK".to_string()
                } else if same_country {
                    format!("in {}, {}", me_loc.city, me_loc.state)
                } else {
                    format!("in {}, {}", me_loc.city, me_loc.country)
                };

                let visitor_loc = format!(" ({}, {})", their_loc.city, their_loc.state);

                let starter = format!(
                    "Right now I'm {where_i_am}, which is {distance}km away from you{visitor_loc}."
                );

                match distance {
                    d if d < 10 => format!(
                        "I'm {where_i_am} - we're {distance}km apart, practically on top of each other. Let's grab a coffee!"
                    ),
                    d if d < 100 => format!("{starter} It's a doable drive; let's meet up!"),
                    d if d < 500 => format!(
                        "{starter} That's a chonky drive, so let's coordinate & meet up sometime!"
                    ),
                    d if d < 5000 => format!("{starter} When we're closer, let's meet up!"),
                    _ => format!(
                        "{starter} That's like, a whole world away. Why are you so far away? Why am I so far away??"
                    ),
                }
            }
            (Some(me_loc), _) => {
                let is_uk = me_loc.country.eq_ignore_ascii_case("UK")
                    || me_loc.country.eq_ignore_ascii_case("United Kingdom")
                    || me_loc.country.eq_ignore_ascii_case("GB");

                let where_i_am = if is_uk {
                    "at home in the UK".to_string()
                } else {
                    format!("in {}, {}", me_loc.city, me_loc.country)
                };

                format!("I'm {where_i_am}.")
            }
            _ => "I can't tell where either of us are, but I hope to see you soon!".to_string(),
        };

        let song_string = match &state.read().song_info {
            Some(si) => {
                let time = if si.now_playing {
                    "I'm currently"
                } else {
                    if let Some(ago) = &si.ago {
                        &format!("{}{} I was", ago[..1].to_uppercase(), &ago[1..])
                    } else {
                        "A bit ago I was"
                    }
                };

                let month = match &si.month_artist {
                    Some(a) => format!(" This month I've been listening to lots of {a}!!"),
                    None => String::new(),
                };

                format!(
                    "{} listening to {} by {}.{month}",
                    time, si.track, si.artist
                )
            }
            None => "".to_string(),
        };

        let clash_string = match &state.read().last_clash_battle {
            Some(battle) => 'arm: {
                let my_tag =
                    std::env::var("CLASH_ROYALE_TAG").expect("an env var named CLASH_ROYALE_TAG");
                let me = battle
                    .team
                    .iter()
                    .find(|b| b.tag.replace("#", "%23") == my_tag)
                    .expect("the clash api is being funky...no battle tag == my_tag :(");

                let Some(them) = battle.opponent.first() else {
                    break 'arm "".to_string();
                };

                let ago = chrono_humanize::HumanTime::from(battle.battle_time).to_string();

                let (theirs, mine) = (
                    crate::clash::top_cards(&them.cards),
                    crate::clash::top_cards(&me.cards),
                );
                let s = match me.crowns.cmp(&them.crowns) {
                    std::cmp::Ordering::Greater => format!(
                        "\n{ago} I {}-crowned a {theirs} deck using my {mine} deck in Clash Royale.\n",
                        me.crowns,
                    ),
                    std::cmp::Ordering::Less => format!(
                        "\n{ago} I got {}-crowned by a {theirs} deck against my {mine} deck in Clash Royale.\n",
                        them.crowns,
                    ),
                    std::cmp::Ordering::Equal => format!(
                        "\n{ago} I drew {0}-{0} with a {theirs} deck using my {mine} deck in Clash Royale.\n",
                        me.crowns,
                    ),
                };

                let mut s = s.chars();
                s.next().unwrap().to_uppercase().collect::<String>() + s.as_str() // Just capitalising first letter
            }
            None => "".to_string(),
        };

        raw.replace("🎵", &song_string)
            .replace("📌", &location_string)
            .replace("⚔️", &clash_string)
    }
}

pub mod doc {
    use super::*;
    use typst::foundations::{Dict, IntoValue};
    use typst_as_lib::TypstEngine;
    use typst_as_lib::typst_kit_options::TypstKitFontOptions;

    static FONTS: &[&[u8]] = &[
        include_bytes!("../../include/fonts/NewCM08-Book.otf"),
        include_bytes!("../../include/fonts/NewCM08-BookItalic.otf"),
        include_bytes!("../../include/fonts/NewCM10-Bold.otf"),
        include_bytes!("../../include/fonts/NewCM10-BoldItalic.otf"),
    ];

    pub fn compile(
        request: Request,
        src: String,
        status: i32,
    ) -> Result<(), Box<dyn std::error::Error>> {
        let url = url::Url::parse(&format!("http://localhost{}", request.url()))?;

        let email = url
            .query_pairs()
            .find(|(key, _)| key == "email")
            .map(|(_, val)| val.to_string())
            .unwrap_or("malted@malted.dev".to_string());

        let engine = TypstEngine::builder()
            .main_file(src)
            .fonts(FONTS.iter().copied())
            .search_fonts_with(TypstKitFontOptions::default())
            .with_package_file_resolver()
            .build();

        let mut inputs = Dict::new();
        inputs.insert("email".into(), email.into_value());

        let compiled = engine.compile_with_input(inputs);
        for warning in &compiled.warnings {
            eprintln!("Typst warning: {warning:?}");
        }
        let document = compiled.output?;

        let pdf = typst_pdf::pdf(&document, &Default::default())
            .map_err(|e| format!("typst pdf export failed: {e:?}"))?;

        let content_type =
            tiny_http::Header::from_bytes(&b"Content-Type"[..], &b"application/pdf"[..]).unwrap();

        request.respond(
            Response::from_data(pdf)
                .with_header(content_type)
                .with_status_code(status),
        )?;

        Ok(())
    }
}
