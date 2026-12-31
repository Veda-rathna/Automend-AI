//! "Sign in with ChatGPT": lets people use the plan they already pay for.
//!
//! Follows OpenAI's guide for open-source apps:
//! https://developers.openai.com/siwc/token-sharing-open-source
//! The password is typed on OpenAI's page in the browser, never here.

use crate::pc::Stop;
use base64::{prelude::BASE64_URL_SAFE_NO_PAD as B64, Engine as _};
use chacha20poly1305::{aead::Aead, KeyInit, XChaCha20Poly1305};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::Mutex;
use std::time::{Duration, Instant};

const API: &str = "https://api.openai.com/v1";
const SCOPES: &str =
    "openid profile email offline_access resource.invoke chatgpt.tokens.use.direct";
const PATH: &str = "/auth/callback";
const AGAIN: &str = "Your ChatGPT sign-in has ended. Please sign in again under Settings.";

/// Where to talk to. Only the tests use another place.
#[derive(Clone)]
pub struct Servers {
    pub auth: String,
    pub api: String,
}

impl Default for Servers {
    fn default() -> Self {
        Self {
            auth: "https://auth.openai.com".into(),
            api: API.into(),
        }
    }
}

/// Belongs in the system's password store. Never logged or shown.
#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub struct Account {
    pub client_id: String,
    pub sub: String,
    pub email: String,
    access: String,
    refresh: String,
    /// Seconds since 1970.
    expires: u64,
    not_before: u64,
}

impl Account {
    /// Locks the account with a key that lives in the password store. The
    /// tokens themselves can be too long for that store on Windows.
    pub fn seal(&self, key: &[u8; 32]) -> Result<Vec<u8>, String> {
        let mut out = vec![0u8; 24];
        getrandom::fill(&mut out).map_err(|e| e.to_string())?;
        let nonce: [u8; 24] = out[..].try_into().map_err(|_| "random numbers failed")?;
        let plain = serde_json::to_vec(self).map_err(|e| e.to_string())?;
        let data = XChaCha20Poly1305::new(key.into())
            .encrypt(&nonce.into(), &plain[..])
            .map_err(|e| e.to_string())?;
        out.extend(data);
        Ok(out)
    }

    pub fn unseal(file: &[u8], key: &[u8; 32]) -> Option<Self> {
        let (nonce, data) = file.split_at_checked(24)?;
        let nonce: [u8; 24] = nonce.try_into().ok()?;
        let plain = XChaCha20Poly1305::new(key.into())
            .decrypt(&nonce.into(), data)
            .ok()?;
        serde_json::from_slice(&plain).ok()
    }
}

/// A random name for this installation. It says nothing about the user.
pub fn new_host() -> Result<String, String> {
    let mut b = [0u8; 16];
    getrandom::fill(&mut b).map_err(|e| e.to_string())?;
    b[6] = b[6] & 0x0f | 0x40;
    b[8] = b[8] & 0x3f | 0x80;
    let h: String = b.iter().map(|x| format!("{x:02x}")).collect();
    Ok(format!(
        "urn:uuid:{}-{}-{}-{}-{}",
        &h[..8],
        &h[8..12],
        &h[12..16],
        &h[16..20],
        &h[20..]
    ))
}

fn now() -> u64 {
    crate::now_ms() / 1000
}

fn random() -> Result<String, String> {
    let mut b = [0u8; 32];
    getrandom::fill(&mut b).map_err(|e| e.to_string())?;
    Ok(B64.encode(b))
}

fn encode(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => {
                (b as char).to_string()
            }
            _ => format!("%{b:02X}"),
        })
        .collect()
}

fn decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = vec![];
    let mut i = 0;
    while i < b.len() {
        let hex = b
            .get(i + 1..i + 3)
            .and_then(|h| std::str::from_utf8(h).ok())
            .and_then(|h| u8::from_str_radix(h, 16).ok());
        match (b[i], hex) {
            (b'%', Some(h)) => {
                out.push(h);
                i += 3;
            }
            (b'+', _) => {
                out.push(b' ');
                i += 1;
            }
            (c, _) => {
                out.push(c);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn form(fields: &[(&str, &str)]) -> String {
    fields
        .iter()
        .map(|(k, v)| format!("{k}={}", encode(v)))
        .collect::<Vec<_>>()
        .join("&")
}

fn no_answer(_: ureq::Error) -> String {
    "I can't reach ChatGPT. Please check your internet connection.".into()
}

fn get(url: &str, access: Option<&str>) -> Result<Value, String> {
    let mut r = crate::ai::agent(Duration::from_secs(20)).get(url);
    if let Some(a) = access {
        r = r.header("authorization", format!("Bearer {a}"));
    }
    let mut r = r.call().map_err(no_answer)?;
    let status = r.status().as_u16();
    let v: Value = r.body_mut().read_json().unwrap_or(Value::Null);
    if status == 200 {
        Ok(v)
    } else {
        Err(plain_error(status, &v))
    }
}

fn post_form(url: &str, fields: &[(&str, &str)]) -> Result<(u16, Value), String> {
    let mut r = crate::ai::agent(Duration::from_secs(20))
        .post(url)
        .header("content-type", "application/x-www-form-urlencoded")
        .send(form(fields))
        .map_err(no_answer)?;
    let status = r.status().as_u16();
    Ok((status, r.body_mut().read_json().unwrap_or(Value::Null)))
}

/// Waits for the browser to come back with the answer to this one attempt.
fn wait_for_browser(
    l: &TcpListener,
    state: &str,
    stop: &Stop,
) -> Result<(TcpStream, Vec<(String, String)>), String> {
    l.set_nonblocking(true).map_err(|e| e.to_string())?;
    let end = Instant::now() + Duration::from_secs(300);
    loop {
        if stop.is_set() {
            return Err("Sign-in was stopped.".into());
        }
        if Instant::now() > end {
            return Err("I waited five minutes for the sign-in. Please try again.".into());
        }
        let Ok((mut c, _)) = l.accept() else {
            std::thread::sleep(Duration::from_millis(100));
            continue;
        };
        let q = read_request(&mut c).unwrap_or_default();
        // Anything on this PC can knock here. Only the answer that carries this
        // attempt's secret counts.
        if q.iter().any(|(k, v)| k == "state" && v == state) {
            return Ok((c, q));
        }
        reply(&mut c, "404 Not Found", "", "Nothing here.");
    }
}

fn reply(c: &mut TcpStream, status: &str, header: &str, text: &str) {
    let _ = write!(c, "HTTP/1.1 {status}\r\n{header}Content-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\nCache-Control: no-store\r\n\r\n{text}", text.len());
}

/// Tells the person in the browser how it really ended. Also takes the used
/// code out of the address bar, so that it isn't in a screenshot.
fn show_result(c: &mut TcpStream, r: &Result<Account, String>) {
    let (title, text) = match r {
        Ok(_) => (
            "Signed in",
            "You can close this page and go back to AutoMend.",
        ),
        Err(e) => ("Not signed in", e.as_str()),
    };
    let text = text.replace('&', "&amp;").replace('<', "&lt;");
    reply(c, "200 OK", "", &format!("<!doctype html><meta name=viewport content=\"width=device-width\"><title>AutoMend</title><style>body{{font:18px/1.5 system-ui,sans-serif;max-width:32rem;margin:20vh auto;padding:0 1.5rem;color-scheme:light dark}}</style><h1>{title}</h1><p>{text}</p><script>history.replaceState(null,\"\",\"/\")</script>"));
}

fn read_request(c: &mut TcpStream) -> Option<Vec<(String, String)>> {
    c.set_nonblocking(false).ok()?;
    c.set_read_timeout(Some(Duration::from_secs(3))).ok()?;
    let mut r = BufReader::new(c.take(64 * 1024));
    let mut line = String::new();
    r.read_line(&mut line).ok()?;
    // Read the rest too. Closing with unread data can drop our reply.
    let mut rest = String::new();
    while r.read_line(&mut rest).is_ok_and(|n| n > 2) {}
    let target = line.strip_prefix("GET ")?.split(' ').next()?;
    let (path, query) = target.split_once('?')?;
    (path == PATH).then(|| {
        query
            .split('&')
            .filter_map(|p| p.split_once('='))
            .map(|(k, v)| (decode(k), decode(v)))
            .collect()
    })
}

/// Checks who signed the answer, for whom, and that it belongs to this attempt.
fn check_id(
    token: &str,
    keys: &Value,
    issuer: &str,
    client: &str,
    nonce: &str,
) -> Result<Value, String> {
    let bad =
        |why: &str| format!("ChatGPT's answer could not be verified ({why}). Please try again.");
    let mut p = token.split('.');
    let (Some(h), Some(b), Some(s), None) = (p.next(), p.next(), p.next(), p.next()) else {
        return Err(bad("format"));
    };
    let part = |x: &str| B64.decode(x).map_err(|_| bad("format"));
    let json = |x: &str| -> Result<Value, String> {
        serde_json::from_slice(&part(x)?).map_err(|_| bad("format"))
    };
    let (head, claims) = (json(h)?, json(b)?);
    if head["alg"] != "RS256" {
        return Err(bad("signature type"));
    }
    let key = keys["keys"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|k| k["kid"] == head["kid"] && k["kty"] == "RSA")
        .ok_or_else(|| bad("key"))?;
    let (n, e) = (
        part(key["n"].as_str().unwrap_or(""))?,
        part(key["e"].as_str().unwrap_or(""))?,
    );
    ring::signature::RsaPublicKeyComponents { n: &n, e: &e }
        .verify(
            &ring::signature::RSA_PKCS1_2048_8192_SHA256,
            format!("{h}.{b}").as_bytes(),
            &part(s)?,
        )
        .map_err(|_| bad("signature"))?;
    let audience = claims["aud"] == client
        || claims["aud"]
            .as_array()
            .is_some_and(|a| a.len() == 1 && a[0] == client);
    if claims["iss"] != issuer {
        return Err(bad("sender"));
    }
    if !audience {
        return Err(bad("receiver"));
    }
    if claims["nonce"] != nonce {
        return Err(bad("attempt"));
    }
    if claims["exp"].as_u64().unwrap_or(0) + 60 < now() {
        return Err(bad("time. Is this PC's clock right?"));
    }
    Ok(claims)
}

/// One trip to the browser and back.
struct Attempt<'a> {
    servers: &'a Servers,
    client: Option<&'a str>,
    redirect: &'a str,
    state: String,
    nonce: String,
    verifier: String,
}

enum Failed {
    /// OpenAI issued this client id but refused the code. Its guide says to
    /// start again with that id.
    Refused(String),
    Because(String),
}

impl From<String> for Failed {
    fn from(e: String) -> Self {
        Self::Because(e)
    }
}

impl From<&str> for Failed {
    fn from(e: &str) -> Self {
        Self::Because(e.into())
    }
}

/// OpenAI's own short error name, for example `invalid_grant`. Anything else
/// is left out, because it could hold something private.
fn error_name(v: &Value) -> &str {
    v["error"]
        .as_str()
        .or(v["error"]["code"].as_str())
        .filter(|e| known_shape(e))
        .unwrap_or("no reason given")
}

fn known_shape(e: &str) -> bool {
    (1..=48).contains(&e.len()) && e.bytes().all(|b| b.is_ascii_lowercase() || b == b'_')
}

/// The whole sign-in. `host` is a random name for this installation, and
/// `known` the client id and person of an earlier sign-in.
pub fn sign_in(
    servers: &Servers,
    host: &str,
    known: Option<(&str, &str)>,
    open: impl FnOnce(&str) -> Result<(), String>,
    stop: &Stop,
) -> Result<Account, String> {
    let l = TcpListener::bind("127.0.0.1:0").map_err(|e| e.to_string())?;
    let port = l.local_addr().map_err(|e| e.to_string())?.port();
    let redirect = format!("http://127.0.0.1:{port}{PATH}");

    let first = Attempt::new(servers, known.map(|k| k.0), &redirect)?;
    open(&first.url(host))?;
    let (mut page, back) = wait_for_browser(&l, &first.state, stop)?;
    let mut r = first.finish(&back, known.map(|k| k.1));
    if let Err(Failed::Refused(id)) = &r {
        let id = id.clone();
        let again = Attempt::new(servers, Some(&id), &redirect)?;
        let to = format!("Location: {}\r\n", again.url(host));
        reply(&mut page, "302 Found", &to, "");
        drop(page);
        let (p, back) = wait_for_browser(&l, &again.state, stop)?;
        page = p;
        r = again.finish(&back, known.map(|k| k.1));
    }
    let r = r.map_err(|e| match e {
        Failed::Because(e) => e,
        Failed::Refused(_) => "ChatGPT refused to share this account's plan (invalid_grant). This usually means that the plan doesn't include it. It needs a Go, Plus, Pro or Business plan, and a Free account doesn't work. With a Free account, choose Google Gemini or Ollama instead. In a work account, the workspace may have to allow it.".into(),
    });
    show_result(&mut page, &r);
    r
}

impl<'a> Attempt<'a> {
    fn new(
        servers: &'a Servers,
        client: Option<&'a str>,
        redirect: &'a str,
    ) -> Result<Self, String> {
        Ok(Self {
            servers,
            client,
            redirect,
            state: random()?,
            nonce: random()?,
            verifier: random()?,
        })
    }

    fn url(&self, host: &str) -> String {
        let challenge = B64.encode(Sha256::digest(&self.verifier));
        let mut q = vec![
            ("client_id", self.client.unwrap_or("dynamic_agent_client")),
            ("ext_agent_host_id", host),
            ("response_type", "code"),
            ("redirect_uri", self.redirect),
            ("scope", SCOPES),
            ("resource", API),
            ("state", &self.state),
            ("nonce", &self.nonce),
            ("code_challenge_method", "S256"),
            ("code_challenge", &challenge),
        ];
        if self.client.is_none() {
            q.push(("agent_name_hint", "AutoMend"));
        }
        format!("{}/api/accounts/authorize?{}", self.servers.auth, form(&q))
    }

    /// Turns the browser's answer into an account. `person` is who signed in
    /// before.
    fn finish(&self, back: &[(String, String)], person: Option<&str>) -> Result<Account, Failed> {
        let field = |k: &str| back.iter().find(|(n, _)| n == k).map(|(_, v)| v.as_str());
        match field("error") {
            Some("access_denied") => {
                return Err(
                    "You didn't allow AutoMend to use ChatGPT. Nothing was connected.".into(),
                )
            }
            Some(e) => {
                let e = if known_shape(e) { e } else { "no reason given" };
                return Err(format!(
                    "ChatGPT could not finish the sign-in ({e}). Please try again."
                )
                .into());
            }
            None => {}
        }
        let code = field("code").ok_or("ChatGPT sent no answer. Please try again.")?;
        let client = field("client_id")
            .or(self.client)
            .ok_or("ChatGPT sent no answer. Please try again.")?;
        if self.client.is_some_and(|c| c != client) {
            return Err("ChatGPT's answer could not be verified (app). Please try again.".into());
        }

        let auth = &self.servers.auth;
        let (status, t) = post_form(
            &format!("{auth}/api/accounts/oauth/token"),
            &[
                ("grant_type", "authorization_code"),
                ("client_id", client),
                ("code", code),
                ("code_verifier", &self.verifier),
                ("redirect_uri", self.redirect),
                ("resource", API),
            ],
        )?;
        if status != 200 {
            return Err(match error_name(&t) {
                "invalid_grant" => Failed::Refused(client.into()),
                e => format!(
                    "ChatGPT did not accept the sign-in (error {status}, {e}). Please try again."
                )
                .into(),
            });
        }
        let about = get(&format!("{auth}/.well-known/openid-configuration"), None)?;
        let jwks = about["jwks_uri"].as_str().unwrap_or("");
        if !jwks.starts_with(&format!("{auth}/")) {
            return Err("ChatGPT's answer could not be verified (keys). Please try again.".into());
        }
        let claims = check_id(
            t["id_token"].as_str().unwrap_or(""),
            &get(jwks, None)?,
            auth,
            client,
            &self.nonce,
        )?;
        if person.is_some_and(|sub| claims["sub"] != sub) {
            return Err(
                "That is a different ChatGPT account. Choose \"Use another account\" to switch."
                    .into(),
            );
        }
        let granted = t["scope"].as_str().unwrap_or("");
        if !granted.split(' ').any(|s| s == "chatgpt.tokens.use.direct") {
            return Err("You signed in, but AutoMend may not use your plan. Please sign in again and allow \"Use your ChatGPT plan\". It needs a Go, Plus, Pro or Business plan.".into());
        }
        let mut a = Account {
            client_id: client.into(),
            sub: claims["sub"].as_str().unwrap_or("").into(),
            email: claims["email"].as_str().unwrap_or("").into(),
            access: String::new(),
            refresh: String::new(),
            expires: 0,
            not_before: 0,
        };
        a.take(&t)?;
        Ok(a)
    }
}

impl Account {
    fn take(&mut self, t: &Value) -> Result<(), String> {
        let text = |k: &str| t[k].as_str().filter(|s| !s.is_empty()).map(String::from);
        self.access = text("access_token").ok_or("ChatGPT sent an incomplete answer.")?;
        if let Some(r) = text("refresh_token") {
            self.refresh = r;
        }
        self.expires = now() + t["expires_in"].as_u64().unwrap_or(3600);
        self.not_before = t["earliest_refresh_at"].as_u64().unwrap_or(0);
        Ok(())
    }
}

type Save = dyn Fn(&Account) + Send + Sync;

/// A signed-in account that renews itself.
pub struct Session {
    servers: Servers,
    account: Mutex<Account>,
    save: Box<Save>,
}

impl Session {
    pub fn new(
        servers: Servers,
        account: Account,
        save: impl Fn(&Account) + Send + Sync + 'static,
    ) -> Self {
        Self {
            servers,
            account: Mutex::new(account),
            save: Box::new(save),
        }
    }

    pub fn email(&self) -> String {
        self.lock().email.clone()
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Account> {
        self.account.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// A valid access token. The lock makes sure that a refresh token, which
    /// works only once, is never used twice.
    fn access(&self) -> Result<String, String> {
        let mut a = self.lock();
        if now() + 60 < a.expires || (now() < a.not_before && now() < a.expires) {
            return Ok(a.access.clone());
        }
        let (status, t) = post_form(
            &format!("{}/api/accounts/oauth/token", self.servers.auth),
            &[
                ("grant_type", "refresh_token"),
                ("client_id", &a.client_id),
                ("refresh_token", &a.refresh),
                ("resource", API),
            ],
        )?;
        match status {
            200 => {
                a.take(&t)?;
                (self.save)(&a);
                Ok(a.access.clone())
            }
            400 | 401 => Err(AGAIN.into()),
            _ => Err("ChatGPT has a problem right now. Please try again in a minute.".into()),
        }
    }

    pub fn models(&self) -> Result<Vec<String>, String> {
        let v = get(
            &format!("{}/models", self.servers.api),
            Some(&self.access()?),
        )?;
        Ok(v["models"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|m| m["visibility"] == "list")
            .filter_map(|m| m["slug"].as_str())
            .map(Into::into)
            .collect())
    }

    /// Sends one request and collects the finished output items.
    pub fn respond(&self, body: &Value) -> Result<Value, String> {
        let mut r = crate::ai::agent(Duration::from_secs(600))
            .post(&format!("{}/responses", self.servers.api))
            .header("authorization", format!("Bearer {}", self.access()?))
            .header("accept", "text/event-stream")
            .send_json(body)
            .map_err(no_answer)?;
        let status = r.status().as_u16();
        if status != 200 {
            let v = r.body_mut().read_json().unwrap_or(Value::Null);
            return Err(plain_error(status, &v));
        }
        read_events(BufReader::new(r.body_mut().as_reader()))
    }

    /// Ends the sign-in at OpenAI too. False when OpenAI could not be told.
    pub fn sign_out(&self) -> bool {
        let a = self.lock();
        let Ok(about) = get(
            &format!("{}/.well-known/openid-configuration", self.servers.auth),
            None,
        ) else {
            return false;
        };
        let to = about["revocation_endpoint"].as_str().unwrap_or("");
        to.starts_with(&format!("{}/", self.servers.auth))
            && post_form(
                to,
                &[
                    ("token", &a.refresh),
                    ("token_type_hint", "refresh_token"),
                    ("client_id", &a.client_id),
                ],
            )
            .is_ok_and(|(s, _)| s == 200)
    }
}

/// Reads server-sent events. Only `response.completed` counts as success.
fn read_events(r: impl BufRead) -> Result<Value, String> {
    let mut items = vec![];
    let cut = || "ChatGPT's answer was cut off. Please try again.".to_string();
    for line in r.lines() {
        let line = line.map_err(|_| cut())?;
        let Some(data) = line.strip_prefix("data:") else {
            continue;
        };
        let Ok(v) = serde_json::from_str::<Value>(data.trim()) else {
            continue;
        };
        match v["type"].as_str() {
            Some("response.output_item.done") => items.push(v["item"].clone()),
            Some("response.completed") => {
                if items.is_empty() {
                    items = v["response"]["output"]
                        .as_array()
                        .cloned()
                        .unwrap_or_default();
                }
                return Ok(json!({ "output": items }));
            }
            Some("response.incomplete") => return Err(cut()),
            Some("response.failed") => return Err(plain_error(0, &v["response"])),
            Some("error") => return Err(plain_error(0, &v)),
            _ => {}
        }
    }
    Err(cut())
}

fn plain_error(status: u16, v: &Value) -> String {
    let code = v["error"]["code"]
        .as_str()
        .or(v["code"].as_str())
        .unwrap_or("");
    match (code, status) {
        ("subscription_sharing_user_not_eligible", _) => "This ChatGPT account can't share its plan with apps. It needs a Go, Plus, Pro or Business plan, and a workspace may have to allow it.",
        ("subscription_sharing_usage_limit_exceeded", _) | (_, 429) => "You've reached the limit of your ChatGPT plan, or the limit you set for AutoMend. You can see it in ChatGPT under Settings, Usage.",
        ("subscription_sharing_unsupported_capability", _) => "This ChatGPT model can't be used by AutoMend. Please choose another one in Settings.",
        ("subscription_sharing_usage_unavailable" | "subscription_sharing_user_unavailable", _) => "ChatGPT can't check your plan right now. Please try again in a few minutes.",
        (_, 401) => AGAIN,
        (_, 403) => "ChatGPT does not allow this for your account or country.",
        (_, 404) => "ChatGPT does not know this model. Please choose another one in Settings.",
        _ => "ChatGPT has a problem right now. Please try again in a minute.",
    }
    .into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use ring::signature::{KeyPair, RsaKeyPair, RSA_PKCS1_SHA256};
    use std::sync::Arc;

    /// Made for this test only.
    const KEY: &str = include_str!("../tests/test-key.txt");

    fn key() -> RsaKeyPair {
        use base64::prelude::BASE64_STANDARD;
        RsaKeyPair::from_pkcs8(
            &BASE64_STANDARD
                .decode(KEY.split_whitespace().collect::<String>())
                .unwrap(),
        )
        .unwrap()
    }

    fn id_token(claims: Value) -> String {
        let k = key();
        let text = format!(
            "{}.{}",
            B64.encode(json!({"alg": "RS256", "kid": "t"}).to_string()),
            B64.encode(claims.to_string())
        );
        let mut sig = vec![0; k.public().modulus_len()];
        k.sign(
            &RSA_PKCS1_SHA256,
            &ring::rand::SystemRandom::new(),
            text.as_bytes(),
            &mut sig,
        )
        .unwrap();
        format!("{text}.{}", B64.encode(sig))
    }

    fn jwks() -> Value {
        let p: ring::rsa::PublicKeyComponents<Vec<u8>> = key().public_key().into();
        json!({"keys": [{"kty": "RSA", "kid": "t", "n": B64.encode(p.n), "e": B64.encode(p.e)}]})
    }

    /// A stand-in for OpenAI's servers. Records what it was sent.
    /// Refuses the first `refuse` codes.
    fn server(nonce: Arc<Mutex<String>>, mut refuse: usize) -> (String, Arc<Mutex<Vec<String>>>) {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", l.local_addr().unwrap());
        let seen = Arc::new(Mutex::new(vec![]));
        let (b, log) = (base.clone(), seen.clone());
        std::thread::spawn(move || {
            for c in l.incoming() {
                let mut c = c.unwrap();
                let mut r = BufReader::new(c.try_clone().unwrap());
                let (mut first, mut len, mut auth) = (String::new(), 0, String::new());
                r.read_line(&mut first).unwrap();
                loop {
                    let mut h = String::new();
                    r.read_line(&mut h).unwrap();
                    let low = h.to_lowercase();
                    if let Some(n) = low.strip_prefix("content-length:") {
                        len = n.trim().parse().unwrap();
                    }
                    if low.starts_with("authorization:") {
                        auth = h.trim().into();
                    }
                    if h.trim().is_empty() {
                        break;
                    }
                }
                let mut body = vec![0; len];
                r.read_exact(&mut body).unwrap();
                let body = String::from_utf8(body).unwrap();
                log.lock()
                    .unwrap()
                    .push(format!("{} {auth} {body}", first.trim()));
                if refuse > 0 && first.contains("/oauth/token") {
                    refuse -= 1;
                    let out = r#"{"error":"invalid_grant"}"#;
                    write!(c, "HTTP/1.1 400 Bad Request\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{out}", out.len()).unwrap();
                    continue;
                }
                let out = if first.contains("openid-configuration") {
                    json!({"jwks_uri": format!("{b}/jwks"), "revocation_endpoint": format!("{b}/revoke")}).to_string()
                } else if first.contains("/jwks") {
                    jwks().to_string()
                } else if first.contains("/oauth/token") {
                    let id = id_token(
                        json!({"iss": b, "aud": "oaiapp_1", "nonce": *nonce.lock().unwrap(), "exp": now() + 600, "sub": "u1", "email": "a@example.com"}),
                    );
                    // The first token is already old, so the next call renews it.
                    let (a, e) = if body.contains("grant_type=refresh_token") {
                        ("new", 3600)
                    } else {
                        ("old", 0)
                    };
                    json!({"access_token": a, "refresh_token": format!("r-{a}"), "expires_in": e, "id_token": id, "scope": SCOPES}).to_string()
                } else if first.contains("/models") {
                    json!({"models": [{"slug": "gpt-x", "visibility": "list"}, {"slug": "hidden", "visibility": "hide"}]}).to_string()
                } else if first.contains("/responses") {
                    "event: a\ndata: {\"type\":\"response.output_item.done\",\"item\":{\"type\":\"function_call\",\"call_id\":\"c\",\"name\":\"run_check\",\"arguments\":\"{}\"}}\n\ndata: {\"type\":\"response.completed\",\"response\":{\"output\":[]}}\n\n".into()
                } else {
                    String::new()
                };
                write!(c, "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{out}", out.len()).unwrap();
            }
        });
        (base, seen)
    }

    /// Plays the browser: checks the address and calls back.
    fn browser(url: &str, nonce: &Mutex<String>, answer: &str) {
        let q: Vec<(String, String)> = url
            .split_once('?')
            .unwrap()
            .1
            .split('&')
            .map(|p| p.split_once('=').unwrap())
            .map(|(k, v)| (k.into(), decode(v)))
            .collect();
        let f = |k: &str| q.iter().find(|(n, _)| n == k).unwrap().1.clone();
        assert_eq!(f("client_id"), "dynamic_agent_client");
        assert_eq!(f("agent_name_hint"), "AutoMend");
        assert_eq!(f("scope"), SCOPES);
        *nonce.lock().unwrap() = f("nonce");
        let to = f("redirect_uri");
        let (host, path) = to.strip_prefix("http://").unwrap().split_once('/').unwrap();
        let (host, path, state, answer) = (
            host.to_string(),
            path.to_string(),
            f("state"),
            answer.to_string(),
        );
        std::thread::spawn(move || {
            // Someone else's answer first. It must be ignored.
            for s in ["wrong".to_string(), state] {
                let mut c = TcpStream::connect(&host).unwrap();
                write!(c, "GET /{path}?state={s}&{answer} HTTP/1.1\r\n\r\n").unwrap();
                let mut t = String::new();
                let _ = c.read_to_string(&mut t);
                assert_eq!(t.contains("200 OK"), s != "wrong");
            }
        });
    }

    #[test]
    fn sign_in_use_renew_and_sign_out() {
        let nonce = Arc::new(Mutex::new(String::new()));
        let (base, seen) = server(nonce.clone(), 0);
        let servers = Servers {
            auth: base.clone(),
            api: base,
        };
        let a = sign_in(
            &servers,
            "urn:uuid:x",
            None,
            |u| {
                browser(u, &nonce, "code=abc&client_id=oaiapp_1");
                Ok(())
            },
            &Stop::default(),
        )
        .unwrap();
        assert_eq!(
            (a.client_id.as_str(), a.email.as_str()),
            ("oaiapp_1", "a@example.com")
        );

        let saved = Arc::new(Mutex::new(None));
        let to = saved.clone();
        let file = a.seal(&[7; 32]).unwrap();
        assert!(!String::from_utf8_lossy(&file).contains("r-old"));
        assert!(Account::unseal(&file, &[7; 32]).unwrap() == a);
        assert!(Account::unseal(&file, &[8; 32]).is_none());
        assert_eq!(new_host().unwrap().len(), "urn:uuid:".len() + 36);
        let s = Session::new(servers, a, move |a| *to.lock().unwrap() = Some(a.clone()));
        assert_eq!(s.models().unwrap(), ["gpt-x"]);
        assert_eq!(
            saved.lock().unwrap().as_ref().unwrap().refresh,
            "r-new",
            "the new token is kept"
        );
        let out = s.respond(&json!({"model": "gpt-x"})).unwrap();
        assert_eq!(out["output"][0]["name"], "run_check");
        assert!(s.sign_out());
        let seen = seen.lock().unwrap().join("\n");
        assert_eq!(
            seen.matches("grant_type=refresh_token").count(),
            1,
            "renewed only once"
        );
        assert!(seen.contains("Bearer new"));
        assert!(seen.contains("POST /revoke"));
    }

    #[test]
    fn a_refused_or_forged_sign_in_connects_nothing() {
        let nonce = Arc::new(Mutex::new(String::new()));
        let (base, _) = server(nonce.clone(), 0);
        let servers = Servers {
            auth: base.clone(),
            api: base.clone(),
        };
        let r = sign_in(
            &servers,
            "h",
            None,
            |u| {
                browser(u, &nonce, "error=access_denied");
                Ok(())
            },
            &Stop::default(),
        );
        assert!(r.is_err_and(|e| e.contains("didn't allow")));

        let good = json!({"iss": base, "aud": "c", "nonce": "n", "exp": now() + 600, "sub": "u"});
        let check =
            |t: &str, client: &str, nonce: &str| check_id(t, &jwks(), &base, client, nonce).is_ok();
        let t = id_token(good.clone());
        assert!(check(&t, "c", "n"));
        assert!(!check(&t, "other", "n"));
        assert!(!check(&t, "c", "replayed"));
        let mut p: Vec<_> = t.split('.').map(String::from).collect();
        p[1] = B64.encode(
            json!({"iss": base, "aud": "c", "nonce": "n", "exp": now() + 600, "sub": "admin"})
                .to_string(),
        );
        assert!(!check(&p.join("."), "c", "n"), "changed after signing");
        let mut old = good;
        old["exp"] = json!(now() - 3600);
        assert!(!check(&id_token(old), "c", "n"));
    }

    fn ask(c: &str, path: &str) -> String {
        let mut c = TcpStream::connect(c).unwrap();
        write!(c, "GET {path} HTTP/1.1\r\nHost: x\r\n\r\n").unwrap();
        let mut t = String::new();
        let _ = c.read_to_string(&mut t);
        t
    }

    /// Signs in with a browser that follows redirects. Returns the last page
    /// and every address the browser was sent to.
    fn refused(times: usize) -> (Result<Account, String>, String, Vec<String>) {
        let nonce = Arc::new(Mutex::new(String::new()));
        let (base, _) = server(nonce.clone(), times);
        let servers = Servers {
            auth: base.clone(),
            api: base,
        };
        let mut seen = None;
        let r = sign_in(
            &servers,
            "h",
            None,
            |u| {
                let mut url = u.to_string();
                seen = Some(std::thread::spawn(move || {
                    let mut urls = vec![];
                    loop {
                        let f = |k: &str| {
                            let q = url.split_once('?').unwrap().1;
                            q.split('&')
                                .find_map(|p| p.strip_prefix(&format!("{k}=")).map(decode))
                        };
                        *nonce.lock().unwrap() = f("nonce").unwrap();
                        let to = f("redirect_uri").unwrap();
                        let host = to.strip_prefix("http://").unwrap().split('/').next();
                        let page = ask(
                            host.unwrap(),
                            &format!(
                                "{PATH}?code=abc&client_id=oaiapp_1&state={}",
                                f("state").unwrap()
                            ),
                        );
                        urls.push(url.clone());
                        match page.lines().find_map(|l| l.strip_prefix("Location: ")) {
                            Some(l) => url = l.into(),
                            None => return (page, urls),
                        }
                    }
                }));
                Ok(())
            },
            &Stop::default(),
        );
        let (page, urls) = seen.unwrap().join().unwrap();
        (r, page, urls)
    }

    #[test]
    fn a_refused_code_is_tried_once_more_with_the_issued_id() {
        let (r, page, urls) = refused(1);
        assert_eq!(r.unwrap().client_id, "oaiapp_1");
        assert!(page.contains("<h1>Signed in"));
        assert_eq!(urls.len(), 2);
        assert!(urls[1].contains("client_id=oaiapp_1&"));
        assert!(!urls[1].contains("agent_name_hint"));
        let state = |u: &str| u.split("state=").nth(1).unwrap()[..20].to_string();
        assert_ne!(state(&urls[0]), state(&urls[1]));

        // The browser and the app both tell the real reason, and it ends there.
        let (r, page, urls) = refused(5);
        let e = r.err().unwrap();
        assert!(e.contains("invalid_grant") && e.contains("Free account"));
        assert!(page.contains("<h1>Not signed in") && page.contains("invalid_grant"));
        assert_eq!(urls.len(), 2);
        assert!(!page.contains("abc"));
    }

    #[test]
    fn a_broken_stream_is_not_an_answer() {
        assert!(read_events(
            &b"data: {\"type\":\"response.output_text.delta\",\"delta\":\"x\"}\n"[..]
        )
        .is_err());
        let e = read_events(&b"data: {\"type\":\"response.failed\",\"response\":{\"error\":{\"code\":\"subscription_sharing_usage_limit_exceeded\"}}}\n"[..]);
        assert!(e.is_err_and(|e| e.contains("limit")));
    }
}
