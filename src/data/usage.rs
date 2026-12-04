//! Plan usage limits (5-hour and weekly).
//!
//! Sources, first that works:
//! 1. Claude Code Usage Monitor's cache, when that taskbar app runs (no extra requests).
//! 2. Pulse's own cache, shared by its processes, refreshed at most every 5 minutes
//!    from Anthropic's OAuth usage endpoint with the token Claude Code stores in
//!    `~/.claude/.credentials.json`. The token is sent only to api.anthropic.com
//!    and never written anywhere. Turned off with `usage_polling: false`.

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use serde_json::Value;

const USAGE_URL: &str = "https://api.anthropic.com/api/oauth/usage";
const POLL_EVERY: u64 = 5 * 60;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Limit {
    pub label: &'static str,
    pub percent: f32,
    pub resets_in: Option<Duration>,
}

/// Pulse's cache file (`usage.json`).
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
struct Cache {
    /// Unix seconds of the last attempt and of the last success.
    tried: u64,
    ok: u64,
    /// Consecutive failures, for backoff.
    failures: u32,
    error: String,
    session: Option<(f32, u64)>,
    weekly: Option<(f32, u64)>,
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

fn cache_path() -> std::path::PathBuf {
    crate::paths::app_dir().join("usage.json")
}

fn limits_from(session: Option<(f32, u64)>, weekly: Option<(f32, u64)>) -> Vec<Limit> {
    let left = |at: u64| (at > now()).then(|| Duration::from_secs(at - now()));
    let mut out = Vec::new();
    if let Some((p, at)) = session {
        out.push(Limit { label: "5h", percent: p, resets_in: left(at) });
    }
    if let Some((p, at)) = weekly {
        out.push(Limit { label: "Week", percent: p, resets_in: left(at) });
    }
    out
}

/// The taskbar monitor's cache, if it is fresh.
fn from_taskbar_monitor() -> Option<Vec<Limit>> {
    let path = crate::paths::roaming().join("ClaudeCodeUsageMonitor").join("usage-cache.json");
    let v: Value = serde_json::from_slice(&std::fs::read(path).ok()?).ok()?;
    if now().saturating_sub(v["updated_unix"].as_u64()?) > 10 * 60 {
        return None;
    }
    let bucket = |b: &Value| -> Option<(f32, u64)> {
        (b["available"].as_bool() == Some(true)).then(|| (b["percentage"].as_f64().unwrap_or(0.0) as f32, b["resets_at"]["secs_since_epoch"].as_u64().unwrap_or(0)))
    };
    let data = &v["data"]["claude_code"];
    let out = limits_from(bucket(&data["session"]), bucket(&data["weekly"]));
    (!out.is_empty()).then_some(out)
}

fn token() -> Option<String> {
    let path = crate::paths::claude_home().join(".credentials.json");
    let v: Value = serde_json::from_slice(&std::fs::read(path).ok()?).ok()?;
    let oauth = &v["claudeAiOauth"];
    let token = oauth["accessToken"].as_str()?.to_string();
    let expired = oauth["expiresAt"].as_i64().is_some_and(|ms| ms > 0 && (ms / 1000) < now() as i64);
    (!token.is_empty() && !expired).then_some(token)
}

fn agent() -> ureq::Agent {
    let tls = ureq::tls::TlsConfig::builder().provider(ureq::tls::TlsProvider::NativeTls).root_certs(ureq::tls::RootCerts::PlatformVerifier).build();
    ureq::Agent::config_builder().https_only(true).timeout_global(Some(Duration::from_secs(20))).tls_config(tls).build().into()
}

/// An ISO timestamp's unix seconds.
fn iso_secs(s: Option<&str>) -> u64 {
    s.and_then(super::transcript::iso_ms).map_or(0, |ms| ms / 1000)
}

fn fetch() -> Result<(Option<(f32, u64)>, Option<(f32, u64)>), String> {
    let token = token().ok_or("Sign in to Claude Code to see plan usage")?;
    let mut resp = agent()
        .get(USAGE_URL)
        .header("Authorization", &format!("Bearer {token}"))
        .header("anthropic-beta", "oauth-2025-04-20")
        .call()
        .map_err(|e| match e {
            ureq::Error::StatusCode(429) => "Usage server busy, retrying".to_string(),
            ureq::Error::StatusCode(401 | 403) => "Sign in to Claude Code again".to_string(),
            other => format!("Usage unavailable ({other})"),
        })?;
    let v: Value = resp.body_mut().read_json().map_err(|_| "Unexpected usage response".to_string())?;
    let bucket = |b: &Value| (!b.is_null()).then(|| (b["utilization"].as_f64().unwrap_or(0.0) as f32, iso_secs(b["resets_at"].as_str())));
    Ok((bucket(&v["five_hour"]), bucket(&v["seven_day"])))
}

/// Current limits and, when there are none, why. May make one request
/// (every 5 minutes at most, backing off after failures).
pub fn limits(polling: bool) -> (Vec<Limit>, String) {
    if let Some(out) = from_taskbar_monitor() {
        return (out, String::new());
    }
    let mut cache: Cache = std::fs::read(cache_path()).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    let wait = POLL_EVERY * 2u64.pow(cache.failures.min(4));
    if polling && now().saturating_sub(cache.tried) >= wait {
        cache.tried = now();
        // Claim the slot before the request so other Pulse processes don't race it.
        let _ = crate::paths::write_json_atomic(&cache_path(), &cache);
        match fetch() {
            Ok((session, weekly)) => {
                cache = Cache { tried: cache.tried, ok: now(), failures: 0, error: String::new(), session, weekly };
            }
            Err(error) => {
                cache.failures += 1;
                cache.error = error;
            }
        }
        let _ = crate::paths::write_json_atomic(&cache_path(), &cache);
    }
    let out = if now().saturating_sub(cache.ok) < 6 * 3600 { limits_from(cache.session, cache.weekly) } else { Vec::new() };
    let note = if !polling {
        "Usage polling is off".to_string()
    } else if !cache.error.is_empty() {
        cache.error.clone()
    } else {
        "No usage data yet".to_string()
    };
    (out, note)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_limits_with_reset_times() {
        let later = now() + 3600;
        let out = limits_from(Some((42.0, later)), Some((80.0, 0)));
        assert_eq!(out.len(), 2);
        assert_eq!(out[0].label, "5h");
        assert!(out[0].resets_in.unwrap().as_secs() > 3500);
        assert_eq!(out[1].resets_in, None, "a past reset shows no countdown");
    }
}
