pub fn correct_password(request: &tiny_http::Request) -> bool {
    use base64::{Engine, prelude::BASE64_STANDARD};

    let correct_password = request
        .headers()
        .iter()
        .find(|h| h.field.equiv("Authorization"))
        .and_then(|h| h.value.as_str().strip_prefix("Basic "))
        .and_then(|b64| BASE64_STANDARD.decode(b64).ok())
        .and_then(|bytes| String::from_utf8(bytes).ok())
        .is_some_and(|creds| {
            creds.split_once(':').is_some_and(|(_, pass)| {
                pass == std::env::var("PASNET_PASSWORD")
                    .expect("failed to read env var PASNET_PASSWORD")
            })
        });

    return correct_password;
}

pub fn from_tailnet(addr: &std::net::SocketAddr) -> Option<String> {
    let out = match std::process::Command::new("tailscale")
        .args(["whois", "--json", &addr.to_string()])
        .output()
    {
        Ok(out) => out,
        Err(e) => {
            eprintln!("tailscale whois {addr}: failed to run: {e}");
            return None;
        }
    };
    if !out.status.success() {
        eprintln!(
            "tailscale whois {addr}: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        );
        return None;
    }
    let j: serde_json::Value = serde_json::from_slice(&out.stdout).ok()?;
    j["Node"]["ComputedName"].as_str().map(str::to_owned)
}
