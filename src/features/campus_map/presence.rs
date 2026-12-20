//! Friends on the map, through the Supabase RPCs in
//! who is in which zone (`friends_presence`,
//! `set_my_zone`), invite codes (`create_invite`, `redeem_invite`),
//! `remove_friend` and ghost mode (`profiles.sharing`).
//!
//! Every call takes the app's `AccountState`, the one owner of the session:
//! Supabase rotates refresh tokens, so a second copy refreshed elsewhere would
//! leave the first holding a dead token. Tokens are never logged.

use std::cmp::Reverse;

use serde::Deserialize;

use crate::core::supabase::{http, SupabaseConfig};
use crate::features::account::model::Session;
use crate::features::account::state::AccountState;

/// How often the map polls `friends_presence` while open.
pub const POLL_SECS: u64 = 30;
/// Re-send the current zone at least this often (the server expires it at 30 min).
pub const HEARTBEAT_SECS: u64 = 600;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FriendPresence {
    pub id: String,
    pub name: String,
    pub avatar_url: Option<String>,
    pub zone_id: Option<String>,
    /// Unix seconds.
    pub updated_at: Option<i64>,
    /// The friend turned sharing off (ghost mode): no place, on purpose.
    pub ghost: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PresenceError {
    NotConfigured,
    SignedOut,
    Network(String),
    Server(String),
    /// A refusal the server explains with a stable `hint` (see `message`).
    Refused {
        hint: String,
        message: String,
    },
}

impl PresenceError {
    pub fn message(&self) -> String {
        match self {
            Self::NotConfigured => "This build has no Supabase project.".to_owned(),
            Self::SignedOut => "Sign in to see your friends.".to_owned(),
            // The detail (a URL and a transport error) goes to the log, not the screen.
            Self::Network(_) => "Could not reach the server. Check your connection.".to_owned(),
            Self::Server(m) => format!("Server error: {m}"),
            Self::Refused { hint, message } => match hint.as_str() {
                "invite_limit" => "You already have 5 open invite codes. Use one first.".to_owned(),
                "invite_own" => "That's your own code. Send it to a friend instead.".to_owned(),
                "already_friends" => "You're already friends.".to_owned(),
                "invite_rate_limited" => "Too many wrong codes. Try again in an hour.".to_owned(),
                _ => message.clone(),
            },
        }
    }
}

#[derive(Deserialize)]
struct Row {
    friend_id: String,
    display_name: Option<String>,
    avatar_url: Option<String>,
    zone_id: Option<String>,
    updated_at: Option<String>,
    /// Missing before the `map_friends_ghost` migration: not ghost.
    #[serde(default)]
    ghost: bool,
}

/// Parses the `friends_presence` response body.
pub fn parse(body: &str) -> Result<Vec<FriendPresence>, String> {
    let rows: Vec<Row> = serde_json::from_str(body).map_err(|e| e.to_string())?;
    Ok(rows
        .into_iter()
        .map(|r| FriendPresence {
            id: r.friend_id,
            name: r.display_name.unwrap_or_default(),
            avatar_url: r.avatar_url,
            zone_id: r.zone_id,
            updated_at: r
                .updated_at
                .and_then(|t| chrono::DateTime::parse_from_rfc3339(&t).ok())
                .map(|t| t.timestamp()),
            ghost: r.ghost,
        })
        .collect())
}

/// Friends with a known zone first, ghosts last, then most recently
/// updated, then by name.
pub fn sorted(mut v: Vec<FriendPresence>) -> Vec<FriendPresence> {
    v.sort_by(|a, b| {
        (
            a.zone_id.is_none(),
            a.ghost,
            Reverse(a.updated_at),
            a.name.to_lowercase(),
        )
            .cmp(&(
                b.zone_id.is_none(),
                b.ghost,
                Reverse(b.updated_at),
                b.name.to_lowercase(),
            ))
    });
    v
}

/// What a friend row says when there is no place to show.
pub fn no_place_label(friend: &FriendPresence) -> &'static str {
    if friend.ghost {
        "Ghost mode · location hidden"
    } else {
        "Not on campus right now"
    }
}

/// "just now", "5 min ago", "1 h ago".
pub fn ago(updated_at: i64, now: i64) -> String {
    let secs = (now - updated_at).max(0);
    if secs < 60 {
        "just now".to_owned()
    } else if secs < 3600 {
        format!("{} min ago", secs / 60)
    } else {
        format!("{} h ago", secs / 3600)
    }
}

/// First letter of the name, uppercased (`?` when empty).
pub fn initial(name: &str) -> String {
    name.trim()
        .chars()
        .next()
        .map_or_else(|| "?".to_owned(), |c| c.to_uppercase().collect())
}

/// A fresh session from the app's account state.
async fn session(account: AccountState) -> Result<(SupabaseConfig, Session), PresenceError> {
    let cfg = SupabaseConfig::from_build_env().ok_or(PresenceError::NotConfigured)?;
    let s = account
        .fresh_session()
        .await
        .ok_or(PresenceError::SignedOut)?;
    Ok((cfg, s))
}

/// The error for a failed response: `Refused` when the body carries a `hint`.
fn error_from(status: reqwest::StatusCode, body: &str) -> PresenceError {
    if status == reqwest::StatusCode::UNAUTHORIZED {
        return PresenceError::SignedOut;
    }
    let v = serde_json::from_str::<serde_json::Value>(body).ok();
    let field = |k: &str| {
        v.as_ref()
            .and_then(|v| v.get(k)?.as_str().map(str::to_owned))
            .filter(|s| !s.is_empty())
    };
    let message = field("message").unwrap_or_else(|| format!("status {status}"));
    match field("hint") {
        Some(hint) => PresenceError::Refused { hint, message },
        None => PresenceError::Server(message),
    }
}

/// Sends a request built from the session and returns the response body.
async fn send(
    account: AccountState,
    retry: Retry,
    build: impl FnOnce(&SupabaseConfig, &Session) -> reqwest::RequestBuilder,
) -> Result<String, PresenceError> {
    let (cfg, s) = session(account).await?;
    send_with(&cfg, &s, retry, build).await
}

/// Whether a call may be sent twice.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Retry {
    /// A read, or a write that lands the same way twice.
    Safe,
    /// Redeeming or creating a code: a repeat could act twice.
    Never,
}

/// [`send`] with an explicit session (the background job has no app state).
async fn send_with(
    cfg: &SupabaseConfig,
    s: &Session,
    retry: Retry,
    build: impl FnOnce(&SupabaseConfig, &Session) -> reqwest::RequestBuilder,
) -> Result<String, PresenceError> {
    let request = build(cfg, s)
        .header("apikey", &cfg.anon_key)
        .bearer_auth(&s.access_token);
    // One retry when the request never got through: a pooled connection the
    // network had silently dropped fails like this, and a fresh one works.
    let again = (retry == Retry::Safe)
        .then(|| request.try_clone())
        .flatten();
    let response = match request.send().await {
        Ok(r) => r,
        Err(e) if is_dead_connection(&e) && again.is_some() => {
            log::info!("presence: retrying after {e}");
            again
                .expect("checked")
                .send()
                .await
                .map_err(network_error)?
        }
        Err(e) => return Err(network_error(e)),
    };
    let status = response.status();
    let body = response.text().await.map_err(network_error)?;
    if status.is_success() {
        Ok(body)
    } else {
        Err(error_from(status, &body))
    }
}

/// A request that failed before any answer came back (not a timeout: the
/// server may have acted on a slow one).
fn is_dead_connection(e: &reqwest::Error) -> bool {
    (e.is_connect() || e.is_request()) && !e.is_timeout()
}

#[allow(clippy::needless_pass_by_value)] // used as `map_err(network_error)`
fn network_error(e: reqwest::Error) -> PresenceError {
    log::warn!("presence: {e}");
    PresenceError::Network(e.to_string())
}

/// Calls an RPC and returns the response body.
async fn rpc(
    account: AccountState,
    name: &str,
    args: serde_json::Value,
) -> Result<String, PresenceError> {
    let retry = match name {
        "friends_presence" | "set_my_zone" | "remove_friend" => Retry::Safe,
        _ => Retry::Never,
    };
    send(account, retry, |cfg, _| {
        http()
            .post(format!("{}/rest/v1/rpc/{name}", cfg.url))
            .json(&args)
    })
    .await
}

fn unexpected(e: impl std::fmt::Display) -> PresenceError {
    PresenceError::Server(format!("unexpected answer: {e}"))
}

pub async fn friends(account: AccountState) -> Result<Vec<FriendPresence>, PresenceError> {
    let body = rpc(account, "friends_presence", serde_json::json!({})).await?;
    parse(&body).map_err(unexpected)
}

pub async fn set_my_zone(account: AccountState, zone: Option<&str>) -> Result<(), PresenceError> {
    rpc(
        account,
        "set_my_zone",
        serde_json::json!({ "p_zone": zone }),
    )
    .await
    .map(drop)
}

/// `set_my_zone` from the background job: uses (and refreshes) the stored
/// session directly, since there is no app state in that process.
pub async fn set_my_zone_stored(zone: Option<&str>) -> Result<(), PresenceError> {
    use crate::features::account::service::{fresh, load_session, TokenError};
    let cfg = SupabaseConfig::from_build_env().ok_or(PresenceError::NotConfigured)?;
    let stored = load_session().ok_or(PresenceError::SignedOut)?;
    let s = fresh(&stored).await.map_err(|e| match e {
        TokenError::Rejected(_) => PresenceError::SignedOut,
        TokenError::Unreachable(m) => PresenceError::Network(m),
    })?;
    send_with(&cfg, &s, Retry::Safe, |cfg, _| {
        http()
            .post(format!("{}/rest/v1/rpc/set_my_zone", cfg.url))
            .json(&serde_json::json!({ "p_zone": zone }))
    })
    .await
    .map(drop)
}

/// A fresh invite code for friends to redeem (single use, 24 h).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Invite {
    pub code: String,
    /// Unix seconds.
    pub expires_at: i64,
}

#[derive(Deserialize)]
struct InviteRow {
    code: String,
    expires_at: String,
}

pub async fn create_invite(account: AccountState) -> Result<Invite, PresenceError> {
    let body = rpc(account, "create_invite", serde_json::json!({})).await?;
    let rows: Vec<InviteRow> = serde_json::from_str(&body).map_err(unexpected)?;
    let row = rows
        .into_iter()
        .next()
        .ok_or_else(|| unexpected("no code"))?;
    let expires_at = chrono::DateTime::parse_from_rfc3339(&row.expires_at)
        .map_err(unexpected)?
        .timestamp();
    Ok(Invite {
        code: row.code,
        expires_at,
    })
}

#[derive(Deserialize)]
struct RedeemRow {
    display_name: Option<String>,
}

/// Redeems a friend's code. `Ok(None)` = wrong, used or expired code;
/// `Ok(Some(name))` = you're now friends with `name`.
pub async fn redeem_invite(
    account: AccountState,
    code: &str,
) -> Result<Option<String>, PresenceError> {
    let body = rpc(
        account,
        "redeem_invite",
        serde_json::json!({ "p_code": code }),
    )
    .await?;
    let rows: Vec<RedeemRow> = serde_json::from_str(&body).map_err(unexpected)?;
    Ok(rows
        .into_iter()
        .next()
        .map(|r| r.display_name.unwrap_or_default()))
}

/// Unfriends `friend_id` in both directions.
pub async fn remove_friend(account: AccountState, friend_id: &str) -> Result<(), PresenceError> {
    rpc(
        account,
        "remove_friend",
        serde_json::json!({ "p_friend": friend_id }),
    )
    .await
    .map(drop)
}

/// Ghost mode off (`true`) or on (`false`). Turning sharing off also makes
/// the server forget your current zone.
pub async fn set_sharing(account: AccountState, sharing: bool) -> Result<(), PresenceError> {
    send(account, Retry::Safe, |cfg, s| {
        http()
            .patch(format!("{}/rest/v1/profiles", cfg.url))
            .query(&[("id", format!("eq.{}", s.user.id))])
            .json(&serde_json::json!({ "sharing": sharing }))
    })
    .await
    .map(drop)
}

/// The invite code in `input`, normalised: accepts lowercase, spaces or dashes
/// ("k7qx-2m9p") and a pasted `opennet://friend/<code>` link. `None` unless it is
/// 8 characters from the code alphabet (no 0/O/1/I).
pub fn normalize_code(input: &str) -> Option<String> {
    const ABC: &str = "23456789ABCDEFGHJKLMNPQRSTUVWXYZ";
    let raw = input.trim();
    let raw = raw.rsplit('/').next().unwrap_or(raw);
    let code: String = raw
        .chars()
        .filter(|c| !c.is_whitespace() && *c != '-')
        .map(|c| c.to_ascii_uppercase())
        .collect();
    (code.len() == 8 && code.chars().all(|c| ABC.contains(c))).then_some(code)
}

/// "K7QX 2M9P": easier to read out and type.
pub fn display_code(code: &str) -> String {
    if code.len() == 8 && code.is_ascii() {
        format!("{} {}", &code[..4], &code[4..])
    } else {
        code.to_owned()
    }
}

/// The message sent with an invite code.
pub fn invite_message(code: &str) -> String {
    format!(
        "Add me as a friend on opennet's campus map: open Map → Friends → Add a friend and \
         enter {}\n(The code works once, for 24 hours. We'll only see which building the other is in.)",
        display_code(code)
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fp(name: &str, zone: Option<&str>, at: Option<i64>) -> FriendPresence {
        FriendPresence {
            id: name.to_owned(),
            name: name.to_owned(),
            avatar_url: None,
            zone_id: zone.map(str::to_owned),
            updated_at: at,
            ghost: false,
        }
    }

    #[test]
    fn parses_body_with_null_zone() {
        let body = r#"[
          {"friend_id":"a","display_name":"Asha","avatar_url":null,
           "zone_id":"w674921391","updated_at":"2026-12-03T10:00:00.123+00:00"},
          {"friend_id":"b","display_name":"Ben","avatar_url":"https://x/y.png",
           "zone_id":null,"updated_at":null}]"#;
        let v = parse(body).unwrap();
        assert_eq!(v.len(), 2);
        assert_eq!(v[0].zone_id.as_deref(), Some("w674921391"));
        assert_eq!(v[0].updated_at, Some(1_796_292_000));
        assert_eq!(v[1].zone_id, None);
        assert_eq!(v[1].avatar_url.as_deref(), Some("https://x/y.png"));
        assert!(parse("not json").is_err());
        assert_eq!(parse("[]").unwrap(), Vec::new());
    }

    #[test]
    fn ghost_friends_are_labelled_and_sorted_last() {
        let body = r#"[
          {"friend_id":"g","display_name":"Gita","avatar_url":null,
           "zone_id":null,"updated_at":null,"ghost":true},
          {"friend_id":"o","display_name":"Om","avatar_url":null,
           "zone_id":null,"updated_at":null}]"#;
        let v = parse(body).unwrap();
        assert!(v[0].ghost && !v[1].ghost, "missing ghost reads as false");
        assert_eq!(no_place_label(&v[0]), "Ghost mode · location hidden");
        assert_eq!(no_place_label(&v[1]), "Not on campus right now");
        let names: Vec<String> = sorted(v).into_iter().map(|f| f.name).collect();
        assert_eq!(names, ["Om", "Gita"]);
    }

    #[test]
    fn ago_text() {
        assert_eq!(ago(100, 130), "just now");
        assert_eq!(ago(100, 100 + 300), "5 min ago");
        assert_eq!(ago(0, 3600), "1 h ago");
        assert_eq!(ago(0, 3 * 3600 + 5), "3 h ago");
        assert_eq!(ago(500, 100), "just now");
    }

    #[test]
    fn invite_codes() {
        assert_eq!(normalize_code("k7qx-2m9p").as_deref(), Some("K7QX2M9P"));
        assert_eq!(normalize_code(" K7QX 2M9P ").as_deref(), Some("K7QX2M9P"));
        assert_eq!(
            normalize_code("opennet://friend/K7QX2M9P").as_deref(),
            Some("K7QX2M9P")
        );
        assert_eq!(normalize_code("K7QX2M9"), None);
        assert_eq!(normalize_code("K7QX2M90"), None); // 0 is not in the alphabet
        assert_eq!(normalize_code(""), None);
        assert_eq!(display_code("K7QX2M9P"), "K7QX 2M9P");
        assert!(invite_message("K7QX2M9P").contains("K7QX 2M9P"));
    }

    #[test]
    fn error_hints() {
        let e = error_from(
            reqwest::StatusCode::BAD_REQUEST,
            r#"{"code":"P0001","message":"already friends","hint":"already_friends"}"#,
        );
        assert_eq!(e.message(), "You're already friends.");
        let e = error_from(
            reqwest::StatusCode::INTERNAL_SERVER_ERROR,
            r#"{"message":"boom","hint":null}"#,
        );
        assert_eq!(e, PresenceError::Server("boom".into()));
        assert_eq!(
            error_from(reqwest::StatusCode::UNAUTHORIZED, ""),
            PresenceError::SignedOut
        );
    }

    #[test]
    fn initials() {
        assert_eq!(initial("  asha k"), "A");
        assert_eq!(initial(""), "?");
    }

    #[test]
    fn sort_order() {
        let v = sorted(vec![
            fp("Zed", None, Some(900)),
            fp("Cy", Some("z"), Some(100)),
            fp("Bo", Some("z"), Some(200)),
            fp("Al", Some("z"), Some(200)),
        ]);
        let names: Vec<_> = v.iter().map(|f| f.name.as_str()).collect();
        assert_eq!(names, ["Al", "Bo", "Cy", "Zed"]);
    }
}
