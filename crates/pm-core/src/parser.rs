use crate::models::{ProxyKind, ProxyProtocol};
use serde::{Deserialize, Serialize};
use url::Url;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ParsedProxyLine {
    pub line_number: usize,
    pub raw_redacted: String,
    pub protocol: ProxyProtocol,
    pub kind: ProxyKind,
    pub host: String,
    pub port: u16,
    pub username: Option<String>,
    pub password: Option<String>,
    pub rotation_url: Option<String>,
    pub label: String,
    pub tags: Vec<String>,
    pub fingerprint: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ParseErrorLine {
    pub line_number: usize,
    pub reason: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BulkParseResult {
    pub parsed: Vec<ParsedProxyLine>,
    pub errors: Vec<ParseErrorLine>,
    pub duplicates_in_batch: usize,
}

/// Computes unique dedup fingerprint across `(protocol, host, port, username, password)`
/// so residential proxies sharing a gateway host:port with different sticky credentials stay distinct.
pub fn compute_endpoint_fingerprint(
    protocol: ProxyProtocol,
    host: &str,
    port: u16,
    username: Option<&str>,
    password: Option<&str>,
) -> String {
    let mut hasher = blake3::Hasher::new();
    hasher.update(protocol.as_str().as_bytes());
    hasher.update(b"|");
    hasher.update(host.to_ascii_lowercase().as_bytes());
    hasher.update(b"|");
    hasher.update(port.to_string().as_bytes());
    hasher.update(b"|");
    if let Some(u) = username {
        hasher.update(u.as_bytes());
    }
    hasher.update(b"|");
    if let Some(p) = password {
        hasher.update(p.as_bytes());
    }
    hasher.finalize().to_hex().to_string()
}

/// Strict RFC 3986 percent-encoding for URL userinfo (`%20` instead of `+`, encodes `,;=:@/?#%`).
pub fn percent_encode_userinfo(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for byte in input.bytes() {
        let is_unreserved = byte.is_ascii_alphanumeric()
            || matches!(byte, b'-' | b'.' | b'_' | b'~');
        if is_unreserved {
            out.push(byte as char);
        } else {
            out.push_str(&format!("%{:02X}", byte));
        }
    }
    out
}

pub fn format_proxy_url(
    protocol: ProxyProtocol,
    host: &str,
    port: u16,
    username: Option<&str>,
    password: Option<&str>,
) -> String {
    let host_part = if host.contains(':') && !host.starts_with('[') {
        format!("[{}]", host)
    } else {
        host.to_string()
    };
    match (username, password) {
        (Some(u), Some(p)) if !u.is_empty() => format!(
            "{}://{}:{}@{}:{}",
            protocol.as_str(),
            percent_encode_userinfo(u),
            percent_encode_userinfo(p),
            host_part,
            port
        ),
        (Some(u), None) if !u.is_empty() => format!(
            "{}://{}@{}:{}",
            protocol.as_str(),
            percent_encode_userinfo(u),
            host_part,
            port
        ),
        _ => format!("{}://{}:{}", protocol.as_str(), host_part, port),
    }
}

/// Parses mixed-format proxy lists (anti-detect style):
/// - `socks5://user:pass@host:port` / `socks5h://...` / `http://...` / `https://...`
/// - `user:pass@host:port`
/// - `host:port:user:pass`
/// - `host:port@user:pass`
/// - `host:port`
/// Optional inline suffixes:
/// - `[https://rotate.example/change]` or `|https://rotate.example/change`
/// - `{My Label}` (AdsPower remark syntax)
/// - `#tag1 #tag2`
pub fn parse_bulk_proxies(
    raw: &str,
    default_protocol: ProxyProtocol,
    default_kind: ProxyKind,
    default_tags: &[String],
) -> BulkParseResult {
    let mut parsed = Vec::new();
    let mut errors = Vec::new();
    let mut seen_fingerprints = std::collections::HashSet::new();
    let mut duplicates_in_batch = 0usize;

    for (idx, line) in raw.lines().enumerate() {
        let line_number = idx + 1;
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') || trimmed.starts_with("//") {
            continue;
        }

        match parse_single_line(trimmed, line_number, default_protocol, default_kind, default_tags) {
            Ok(item) => {
                if seen_fingerprints.insert(item.fingerprint.clone()) {
                    parsed.push(item);
                } else {
                    duplicates_in_batch += 1;
                }
            }
            Err(reason) => {
                errors.push(ParseErrorLine { line_number, reason });
            }
        }
    }

    BulkParseResult {
        parsed,
        errors,
        duplicates_in_batch,
    }
}

fn parse_single_line(
    line: &str,
    line_number: usize,
    default_protocol: ProxyProtocol,
    default_kind: ProxyKind,
    default_tags: &[String],
) -> Result<ParsedProxyLine, String> {
    let mut work = line.trim().to_string();
    let mut rotation_url: Option<String> = None;
    let mut label = String::new();
    let mut tags: Vec<String> = default_tags
        .iter()
        .map(|t| t.trim().to_ascii_lowercase())
        .filter(|t| !t.is_empty())
        .collect();

    // Extract AdsPower `{remark}` if present at the end or inline.
    if let (Some(open), Some(close)) = (work.rfind('{'), work.rfind('}')) {
        if close > open {
            let remark = work[open + 1..close].trim().to_string();
            if !remark.is_empty() {
                label = remark;
            }
            work = format!("{}{}", &work[..open], &work[close + 1..]).trim().to_string();
        }
    }

    // Extract ShardBrowser `[rotation_url]` if it starts with http:// or https://.
    if let (Some(open), Some(close)) = (work.rfind('['), work.rfind(']')) {
        if close > open {
            let inside = work[open + 1..close].trim();
            if inside.starts_with("http://") || inside.starts_with("https://") {
                rotation_url = Some(inside.to_string());
                work = format!("{}{}", &work[..open], &work[close + 1..]).trim().to_string();
            }
        }
    }

    // Extract `|https://rotation_url` suffix.
    if rotation_url.is_none() {
        if let Some((left, right)) = work.split_once('|') {
            let candidate = right.trim();
            if candidate.starts_with("http://") || candidate.starts_with("https://") {
                rotation_url = Some(candidate.to_string());
                work = left.trim().to_string();
            }
        }
    }

    // Extract whitespace-separated `#tag` suffixes after the main proxy token.
    let mut tokens = work.split_whitespace();
    let main_token = tokens
        .next()
        .ok_or_else(|| "empty proxy token".to_string())?
        .to_string();
    for extra in tokens {
        if let Some(tag) = extra.strip_prefix('#') {
            let clean = tag.trim().to_ascii_lowercase();
            if !clean.is_empty() && !tags.contains(&clean) {
                tags.push(clean);
            }
        } else if (extra.starts_with("http://") || extra.starts_with("https://"))
            && rotation_url.is_none()
        {
            rotation_url = Some(extra.to_string());
        } else if label.is_empty() {
            label = extra.to_string();
        }
    }

    // Parse protocol prefix if present.
    let (protocol, rest) = if let Some((scheme, after)) = main_token.split_once("://") {
        let proto = match scheme.to_ascii_lowercase().as_str() {
            "http" => ProxyProtocol::Http,
            "https" => ProxyProtocol::Https,
            "socks5" | "socks5h" | "socks" => ProxyProtocol::Socks5,
            other => return Err(format!("unsupported protocol '{other}'")),
        };
        (proto, after)
    } else {
        (default_protocol, main_token.as_str())
    };

    let (host, port, username, password) = parse_endpoint_and_creds(rest, protocol)?;

    let kind = if rotation_url.is_some() {
        ProxyKind::Mobile
    } else {
        default_kind
    };
    let fingerprint = compute_endpoint_fingerprint(
        protocol,
        &host,
        port,
        username.as_deref(),
        password.as_deref(),
    );
    let raw_redacted = format!("{}://{}:{}", protocol.as_str(), host, port);
    if label.is_empty() {
        label = format!("{}:{}", host, port);
    }

    Ok(ParsedProxyLine {
        line_number,
        raw_redacted,
        protocol,
        kind,
        host,
        port,
        username,
        password,
        rotation_url,
        label,
        tags,
        fingerprint,
    })
}

fn parse_endpoint_and_creds(
    rest: &str,
    protocol: ProxyProtocol,
) -> Result<(String, u16, Option<String>, Option<String>), String> {
    // Strip any trailing path slash.
    let clean = rest.trim_end_matches('/');

    // Case 1: contains `@` -> either `user:pass@host:port` OR `host:port@user:pass`.
    if let Some((left, right)) = clean.rsplit_once('@') {
        if let Ok((host, port)) = parse_host_port(right) {
            let (u, p) = split_user_pass(left);
            return Ok((host, port, u, p));
        }
        if let Ok((host, port)) = parse_host_port(left) {
            let (u, p) = split_user_pass(right);
            return Ok((host, port, u, p));
        }
        // Fallback: try standard URL parser (handles percent-encoded userinfo).
        let candidate = format!("{}://{}", protocol.as_str(), clean);
        if let Ok(parsed_url) = Url::parse(&candidate) {
            if let (Some(host), Some(port)) = (parsed_url.host_str(), parsed_url.port()) {
                let u = if parsed_url.username().is_empty() {
                    None
                } else {
                    Some(percent_decode(parsed_url.username()))
                };
                let p = parsed_url.password().map(percent_decode);
                return Ok((host.to_string(), port, u, p));
            }
        }
        return Err("could not parse host:port around '@'".to_string());
    }

    // Case 2: `host:port` (no auth) or `host:port:user:pass` (4+ colon-separated parts; password may contain `:`).
    if let Ok((host, port)) = parse_host_port(clean) {
        return Ok((host, port, None, None));
    }

    // Try `host:port:user:pass` where host is non-IPv6.
    let mut parts = clean.splitn(4, ':');
    let p0 = parts.next();
    let p1 = parts.next();
    let p2 = parts.next();
    let p3 = parts.next();
    if let (Some(h), Some(port_str), Some(u), Some(p)) = (p0, p1, p2, p3) {
        if !h.is_empty() {
            if let Ok(port) = port_str.parse::<u16>() {
                if port > 0 {
                    return Ok((
                        h.to_string(),
                        port,
                        Some(u.to_string()),
                        Some(p.to_string()),
                    ));
                }
            }
        }
    }

    Err("unrecognized proxy format (expected host:port, user:pass@host:port, or host:port:user:pass)".to_string())
}

fn parse_host_port(s: &str) -> Result<(String, u16), String> {
    if let Some(bracketed) = s.strip_prefix('[') {
        let (host, after) = bracketed
            .split_once("]:")
            .ok_or_else(|| "invalid IPv6 host:port".to_string())?;
        let port = after
            .parse::<u16>()
            .map_err(|_| "invalid port".to_string())?;
        if host.is_empty() || port == 0 {
            return Err("empty host or zero port".to_string());
        }
        return Ok((host.to_string(), port));
    }

    let (host, port_str) = s
        .rsplit_once(':')
        .ok_or_else(|| "missing ':port'".to_string())?;
    if host.is_empty() || host.contains(':') || host.contains('@') {
        return Err("invalid host".to_string());
    }
    let port = port_str
        .parse::<u16>()
        .map_err(|_| "invalid port".to_string())?;
    if port == 0 {
        return Err("port must be 1..65535".to_string());
    }
    Ok((host.to_string(), port))
}

fn split_user_pass(s: &str) -> (Option<String>, Option<String>) {
    if s.is_empty() {
        return (None, None);
    }
    match s.split_once(':') {
        Some((u, p)) => (Some(percent_decode(u)), Some(percent_decode(p))),
        None => (Some(percent_decode(s)), None),
    }
}

fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(hex_str) = std::str::from_utf8(&bytes[i + 1..i + 3]) {
                if let Ok(val) = u8::from_str_radix(hex_str, 16) {
                    out.push(val);
                    i += 3;
                    continue;
                }
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8(out).unwrap_or_else(|_| s.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_all_antidetect_formats_and_dedups() {
        let input = r#"
            # comment line
            socks5://user1:pa%20ss@1.2.3.4:1080 #fast-eu #pool-a
            http://10.0.0.1:8080
            5.6.7.8:9000:u2:p2:withcolon {DE ISP #1}
            9.10.11.12:3128@u3:p3 [https://mobile.example/rotate?id=7] #mobile-de
            1.2.3.4:1080:user1:pa ss
            socks5://user1:pa%20ss@1.2.3.4:1080
            bad_line_no_port
        "#;
        let res = parse_bulk_proxies(input, ProxyProtocol::Http, ProxyKind::StaticDc, &[]);
        assert_eq!(res.errors.len(), 1);
        assert_eq!(res.duplicates_in_batch, 1);
        assert_eq!(res.parsed.len(), 5);

        assert_eq!(res.parsed[0].protocol, ProxyProtocol::Socks5);
        assert_eq!(res.parsed[0].password.as_deref(), Some("pa ss"));
        assert_eq!(res.parsed[0].tags, vec!["fast-eu", "pool-a"]);

        assert_eq!(res.parsed[2].password.as_deref(), Some("p2:withcolon"));
        assert_eq!(res.parsed[2].label, "DE ISP #1");

        assert_eq!(res.parsed[3].kind, ProxyKind::Mobile);
        assert_eq!(
            res.parsed[3].rotation_url.as_deref(),
            Some("https://mobile.example/rotate?id=7")
        );
    }

    #[test]
    fn percent_encodes_rfc3986_strictly() {
        assert_eq!(percent_encode_userinfo("a b;c=d,e"), "a%20b%3Bc%3Dd%2Ce");
    }
}
