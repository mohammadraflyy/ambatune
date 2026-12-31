//! Google sign-in for sync: the installed-app OAuth flow (PKCE S256, the system browser and a
//! one-shot loopback redirect on 127.0.0.1) asking only for `openid email profile drive.appdata`.
//! Each account's refresh token lives in Windows Credential Manager (on Linux the desktop's keyring)
//! under its own name, the access token only in memory. Google tokens never go to the local server or to yt-dlp.

use std::io::{Read, Write};
use std::net::{Ipv4Addr, TcpListener};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use reqwest::blocking::Client;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::api::enc;
use crate::sync::SyncError;

pub const DRIVE_SCOPE: &str = "https://www.googleapis.com/auth/drive.appdata";
/// Ambatune 2.3 kept its one account here; 2.4 adds "/<sub>" per account.
const CREDENTIAL: &str = "Ambatune/Google sync";
/// How long the browser has to come back before sign-in gives up.
const SIGN_IN_TIMEOUT: Duration = Duration::from_secs(300);

pub struct OAuth {
    pub client_id: String,
    pub client_secret: String,
    pub auth_url: String,
    pub token_url: String,
    pub revoke_url: String,
    pub userinfo_url: String,
}

impl OAuth {
    /// The client baked in at build time (AMBATUNE_GOOGLE_CLIENT_ID/SECRET); None in builds
    /// without it, which show sync as unavailable.
    pub fn google() -> Option<OAuth> {
        let id = option_env!("AMBATUNE_GOOGLE_CLIENT_ID").filter(|v| !v.is_empty())?;
        let secret = option_env!("AMBATUNE_GOOGLE_CLIENT_SECRET").filter(|v| !v.is_empty())?;
        Some(OAuth {
            client_id: id.into(),
            client_secret: secret.into(),
            auth_url: "https://accounts.google.com/o/oauth2/v2/auth".into(),
            token_url: "https://oauth2.googleapis.com/token".into(),
            revoke_url: "https://oauth2.googleapis.com/revoke".into(),
            userinfo_url: "https://openidconnect.googleapis.com/v1/userinfo".into(),
        })
    }

    pub fn consent_url(&self, redirect: &str, challenge: &str, state: &str) -> String {
        let scope = format!("openid email profile {DRIVE_SCOPE}");
        // consent: Google only hands out a refresh token on a consent screen. select_account: the
        // chooser shows even when the browser is signed in, so another account can be added.
        format!(
            "{}?client_id={}&redirect_uri={}&response_type=code&scope={}&code_challenge={challenge}&code_challenge_method=S256&state={state}&access_type=offline&prompt=select_account%20consent",
            self.auth_url,
            enc(&self.client_id),
            enc(redirect),
            enc(&scope)
        )
    }

    fn token(&self, http: &Client, form: &[(&str, &str)]) -> Result<Tokens, TokenError> {
        let mut body: Vec<(&str, &str)> = vec![("client_id", &self.client_id), ("client_secret", &self.client_secret)];
        body.extend_from_slice(form);
        let res = http.post(&self.token_url).form(&body).send().map_err(|_| TokenError::Offline)?;
        let ok = res.status().is_success();
        let json: serde_json::Value = res.json().map_err(|e| TokenError::Other(e.to_string()))?;
        if !ok {
            let code = json["error"].as_str().unwrap_or("unknown").to_string();
            return Err(if code == "invalid_grant" { TokenError::Revoked } else { TokenError::Other(code) });
        }
        let text = |k: &str| json[k].as_str().map(String::from);
        Ok(Tokens {
            access: text("access_token").ok_or_else(|| TokenError::Other("no access token".into()))?,
            expires_in: json["expires_in"].as_u64().unwrap_or(3600),
            refresh: text("refresh_token"),
            id_token: text("id_token"),
            scope: text("scope").unwrap_or_default(),
        })
    }

    pub fn revoke(&self, http: &Client, token: &str) -> Result<(), String> {
        let res = http.post(&self.revoke_url).form(&[("token", token)]).send().map_err(|e| e.to_string())?;
        // 400 means the token was already invalid, which is what signing out wants anyway.
        if res.status().is_success() || res.status().as_u16() == 400 { Ok(()) } else { Err(format!("status {}", res.status().as_u16())) }
    }
}

struct Tokens {
    access: String,
    expires_in: u64,
    refresh: Option<String>,
    id_token: Option<String>,
    scope: String,
}

enum TokenError {
    Offline,
    /// invalid_grant: the refresh token was revoked or expired, or the code was already used.
    Revoked,
    Other(String),
}

/// Why sign-in stopped; each maps to a plain sentence in the UI.
#[derive(Debug, PartialEq)]
pub enum SignInError {
    Cancelled,
    /// The user said no on Google's page (or the account may not use this app yet).
    Denied,
    TimedOut,
    /// The Drive box was unticked on the consent screen.
    NoDriveAccess,
    Offline,
    Google(String),
}

#[cfg(windows)]
pub fn random_bytes<const N: usize>() -> [u8; N] {
    use windows_sys::Win32::Security::Cryptography::{BCRYPT_USE_SYSTEM_PREFERRED_RNG, BCryptGenRandom};
    let mut buf = [0u8; N];
    // SAFETY: the buffer outlives the call and its length is passed.
    let status = unsafe { BCryptGenRandom(std::ptr::null_mut(), buf.as_mut_ptr(), N as u32, BCRYPT_USE_SYSTEM_PREFERRED_RNG) };
    assert_eq!(status, 0, "BCryptGenRandom failed");
    buf
}

#[cfg(target_os = "linux")]
pub fn random_bytes<const N: usize>() -> [u8; N] {
    let mut buf = [0u8; N];
    std::fs::File::open("/dev/urandom").and_then(|mut f| f.read_exact(&mut buf)).expect("read /dev/urandom");
    buf
}

/// (verifier, S256 challenge).
pub fn pkce() -> (String, String) {
    let verifier = URL_SAFE_NO_PAD.encode(random_bytes::<32>());
    let challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()));
    (verifier, challenge)
}

/// Who a Google account is. `sub` is Google's stable id for it (an email can change); it names
/// the account's folder and credential.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Identity {
    pub sub: String,
    pub email: String,
    pub name: String,
    /// Profile picture URL.
    pub picture: String,
}

impl Identity {
    /// From id_token claims or a userinfo reply, which use the same names.
    fn from_claims(c: &serde_json::Value) -> Option<Identity> {
        let text = |k: &str| c[k].as_str().unwrap_or_default().to_string();
        let sub = text("sub");
        valid_sub(&sub).then(|| Identity { sub, email: text("email"), name: text("name"), picture: text("picture") })
    }
}

/// Google's subs are decimal digits; anything else must not become a folder or credential name.
pub fn valid_sub(sub: &str) -> bool {
    !sub.is_empty() && sub.len() <= 64 && sub.bytes().all(|b| b.is_ascii_alphanumeric())
}

fn credential_name(sub: &str) -> String {
    format!("{CREDENTIAL}/{sub}")
}

/// The account in an id_token that came straight from Google's token endpoint over TLS, which
/// Google says needs no signature check.
pub fn identity_from_id_token(id_token: &str) -> Option<Identity> {
    let payload = URL_SAFE_NO_PAD.decode(id_token.split('.').nth(1)?.trim_end_matches('=')).ok()?;
    Identity::from_claims(&serde_json::from_slice(&payload).ok()?)
}

const PAGE: &str = "<!doctype html><html><head><meta charset=\"utf-8\"><title>Ambatune</title></head><body style=\"font-family:Segoe UI,sans-serif;background:#121212;color:#fff;display:grid;place-items:center;height:90vh;margin:0\"><div style=\"text-align:center;max-width:28em\"><h1 style=\"font-size:22px\">{title}</h1><p style=\"color:#b3b3b3\">You can close this tab and return to Ambatune.</p></div></body></html>";

/// Waits on `listener` for Google's redirect, answers the browser with a short page and returns
/// the authorization code. Other requests (a favicon) get the same page and are otherwise ignored.
pub fn wait_for_code(listener: &TcpListener, state: &str, cancel: &AtomicBool, timeout: Duration) -> Result<String, SignInError> {
    listener.set_nonblocking(true).map_err(|e| SignInError::Google(e.to_string()))?;
    let deadline = Instant::now() + timeout;
    loop {
        if cancel.load(Ordering::Relaxed) {
            return Err(SignInError::Cancelled);
        }
        if Instant::now() >= deadline {
            return Err(SignInError::TimedOut);
        }
        let mut stream = match listener.accept() {
            Ok((s, _)) => s,
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                std::thread::sleep(Duration::from_millis(100));
                continue;
            }
            Err(e) => return Err(SignInError::Google(e.to_string())),
        };
        stream.set_nonblocking(false).ok();
        stream.set_read_timeout(Some(Duration::from_secs(5))).ok();
        // A request can arrive in pieces; read to the end of the headers, or the query is missed and
        // closing with unread bytes resets the browser's connection.
        let mut buf = [0u8; 8192];
        let mut n = 0;
        while n < buf.len() && !buf[..n].windows(4).any(|w| w == b"\r\n\r\n") {
            match stream.read(&mut buf[n..]) {
                Ok(0) | Err(_) => break,
                Ok(k) => n += k,
            }
        }
        let head = String::from_utf8_lossy(&buf[..n]);
        let target = head.split_whitespace().nth(1).unwrap_or("");
        let query = target.split_once('?').map_or("", |(_, q)| q);
        let param = |key: &str| query.split('&').find_map(|kv| kv.strip_prefix(key)?.strip_prefix('=')).map(decode);
        let result = match (param("code"), param("error")) {
            _ if param("state").as_deref() != Some(state) => None,
            (Some(code), _) => Some(Ok(code)),
            (_, Some(e)) if e == "access_denied" => Some(Err(SignInError::Denied)),
            (_, Some(e)) => Some(Err(SignInError::Google(e))),
            _ => None,
        };
        let title = match &result {
            Some(Ok(_)) => "You're signed in to Ambatune",
            Some(Err(_)) => "Sign-in didn't finish",
            None => "Ambatune",
        };
        let page = PAGE.replace("{title}", title);
        let reply = format!("HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{page}", page.len());
        stream.write_all(reply.as_bytes()).ok();
        if let Some(r) = result {
            return r;
        }
    }
}

/// Percent-decoding for query values (`+` is a space in forms).
fn decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        let hex = (b[i] == b'%')
            .then(|| s.get(i + 1..i + 3))
            .flatten()
            .filter(|h| h.bytes().all(|c| c.is_ascii_hexdigit()))
            .and_then(|h| u8::from_str_radix(h, 16).ok());
        match (hex, b[i]) {
            (Some(v), _) => {
                out.push(v);
                i += 3;
            }
            (None, c) => {
                out.push(if c == b'+' { b' ' } else { c });
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// A signed-in Google account: the refresh token and a cached access token.
pub struct Account {
    pub sub: String,
    refresh: String,
    access: Mutex<Option<(String, Instant)>>,
}

impl Account {
    /// The account `sub` as saved by an earlier sign-in, if it is still signed in here.
    pub fn load(sub: &str) -> Option<Account> {
        let (_, refresh) = credential::read(&credential_name(sub))?;
        Some(Account { sub: sub.to_string(), refresh, access: Mutex::new(None) })
    }

    /// A valid access token, refreshed when it is about to expire.
    pub fn access_token(&self, oauth: &OAuth, http: &Client) -> Result<String, SyncError> {
        let mut cached = self.access.lock().unwrap();
        if let Some((token, until)) = cached.as_ref()
            && Instant::now() < *until
        {
            return Ok(token.clone());
        }
        let t = oauth.token(http, &[("grant_type", "refresh_token"), ("refresh_token", &self.refresh)]).map_err(|e| match e {
            TokenError::Offline => SyncError::Offline,
            TokenError::Revoked => SyncError::SignedOut,
            TokenError::Other(e) => SyncError::Failed(format!("Google sign-in: {e}")),
        })?;
        let until = Instant::now() + Duration::from_secs(t.expires_in.saturating_sub(60));
        *cached = Some((t.access.clone(), until));
        Ok(t.access)
    }

    /// Forgets the access token after Google rejected it.
    pub fn invalidate(&self) {
        *self.access.lock().unwrap() = None;
    }

    fn userinfo(&self, oauth: &OAuth, http: &Client) -> Result<Identity, SyncError> {
        let token = self.access_token(oauth, http)?;
        let res = http.get(&oauth.userinfo_url).bearer_auth(token).send().map_err(|_| SyncError::Offline)?;
        if !res.status().is_success() {
            return Err(SyncError::Failed(format!("Google userinfo answered {}", res.status().as_u16())));
        }
        let v: serde_json::Value = res.json().map_err(|e| SyncError::Failed(e.to_string()))?;
        Identity::from_claims(&v).ok_or_else(|| SyncError::Failed("Google userinfo without an account id".into()))
    }
}

/// Ambatune 2.3's one saved sign-in, moved under its account's own name. Asks Google once for
/// the account's id; `Ok(None)` when there is nothing to move.
pub fn take_legacy(oauth: &OAuth, http: &Client) -> Result<Option<Identity>, SyncError> {
    take_legacy_from(CREDENTIAL, oauth, http)
}

fn take_legacy_from(target: &str, oauth: &OAuth, http: &Client) -> Result<Option<Identity>, SyncError> {
    let Some((_, refresh)) = credential::read(target) else { return Ok(None) };
    let account = Account { sub: String::new(), refresh, access: Mutex::new(None) };
    let id = account.userinfo(oauth, http)?;
    credential::write(&credential_name(&id.sub), &id.email, &account.refresh).map_err(SyncError::Failed)?;
    credential::delete(target);
    Ok(Some(id))
}

/// The whole sign-in: listener, consent page in the browser (`open`), code exchange, and the
/// refresh token saved to Credential Manager under the account's name.
pub fn sign_in(oauth: &OAuth, http: &Client, cancel: &AtomicBool, open: impl FnOnce(&str) -> Result<(), String>) -> Result<(Account, Identity), SignInError> {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).map_err(|e| SignInError::Google(e.to_string()))?;
    let port = listener.local_addr().map_err(|e| SignInError::Google(e.to_string()))?.port();
    let redirect = format!("http://127.0.0.1:{port}/");
    let (verifier, challenge) = pkce();
    let state = URL_SAFE_NO_PAD.encode(random_bytes::<16>());
    open(&oauth.consent_url(&redirect, &challenge, &state)).map_err(SignInError::Google)?;
    let code = wait_for_code(&listener, &state, cancel, SIGN_IN_TIMEOUT)?;
    let t = oauth
        .token(http, &[("grant_type", "authorization_code"), ("code", &code), ("code_verifier", &verifier), ("redirect_uri", &redirect)])
        .map_err(|e| match e {
            TokenError::Offline => SignInError::Offline,
            TokenError::Revoked => SignInError::Google("invalid_grant".into()),
            TokenError::Other(e) => SignInError::Google(e),
        })?;
    if !t.scope.split(' ').any(|s| s == DRIVE_SCOPE) {
        oauth.revoke(http, t.refresh.as_deref().unwrap_or(&t.access)).ok();
        return Err(SignInError::NoDriveAccess);
    }
    let refresh = t.refresh.ok_or_else(|| SignInError::Google("no refresh token".into()))?;
    let id = t.id_token.as_deref().and_then(identity_from_id_token).ok_or_else(|| SignInError::Google("no account id".into()))?;
    credential::write(&credential_name(&id.sub), &id.email, &refresh).map_err(SignInError::Google)?;
    let until = Instant::now() + Duration::from_secs(t.expires_in.saturating_sub(60));
    Ok((Account { sub: id.sub.clone(), refresh, access: Mutex::new(Some((t.access, until))) }, id))
}

/// Revokes the grant at Google (best effort: offline still signs out here) and deletes the
/// saved credential.
pub fn sign_out(oauth: &OAuth, http: &Client, account: &Account) {
    if let Err(e) = oauth.revoke(http, &account.refresh) {
        eprintln!("google revoke: {e}");
    }
    credential::delete(&credential_name(&account.sub));
}

#[cfg(target_os = "linux")]
#[path = "credential_linux.rs"]
mod credential;

/// Windows Credential Manager, generic credentials of this user.
#[cfg(windows)]
mod credential {
    use windows_sys::Win32::Foundation::FILETIME;
    use windows_sys::Win32::Security::Credentials::{CRED_PERSIST_LOCAL_MACHINE, CRED_TYPE_GENERIC, CREDENTIALW, CredDeleteW, CredFree, CredReadW, CredWriteW};

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(Some(0)).collect()
    }

    pub fn write(target: &str, user: &str, secret: &str) -> Result<(), String> {
        let (mut target, mut user) = (wide(target), wide(user));
        let mut blob = secret.as_bytes().to_vec();
        let cred = CREDENTIALW {
            Flags: 0,
            Type: CRED_TYPE_GENERIC,
            TargetName: target.as_mut_ptr(),
            Comment: std::ptr::null_mut(),
            LastWritten: FILETIME { dwLowDateTime: 0, dwHighDateTime: 0 },
            CredentialBlobSize: blob.len() as u32,
            CredentialBlob: blob.as_mut_ptr(),
            Persist: CRED_PERSIST_LOCAL_MACHINE,
            AttributeCount: 0,
            Attributes: std::ptr::null_mut(),
            TargetAlias: std::ptr::null_mut(),
            UserName: user.as_mut_ptr(),
        };
        // SAFETY: every pointer in `cred` points into a buffer that outlives the call.
        if unsafe { CredWriteW(&cred, 0) } == 0 { Err(format!("Credential Manager error {}", std::io::Error::last_os_error())) } else { Ok(()) }
    }

    /// (user name, secret).
    pub fn read(target: &str) -> Option<(String, String)> {
        let target = wide(target);
        let mut cred: *mut CREDENTIALW = std::ptr::null_mut();
        // SAFETY: `target` is NUL-terminated; on success `cred` is freed with CredFree below.
        if unsafe { CredReadW(target.as_ptr(), CRED_TYPE_GENERIC, 0, &mut cred) } == 0 {
            return None;
        }
        // SAFETY: CredReadW succeeded, so `cred` points to a valid CREDENTIALW until CredFree.
        let out = unsafe {
            let c = &*cred;
            let secret = std::slice::from_raw_parts(c.CredentialBlob, c.CredentialBlobSize as usize);
            let mut len = 0;
            while !c.UserName.is_null() && *c.UserName.add(len) != 0 {
                len += 1;
            }
            let user = if c.UserName.is_null() { String::new() } else { String::from_utf16_lossy(std::slice::from_raw_parts(c.UserName, len)) };
            (user, String::from_utf8_lossy(secret).into_owned())
        };
        // SAFETY: `cred` came from CredReadW.
        unsafe { CredFree(cred.cast()) };
        Some(out)
    }

    pub fn delete(target: &str) {
        let target = wide(target);
        // SAFETY: `target` is NUL-terminated. A missing credential is fine.
        unsafe { CredDeleteW(target.as_ptr(), CRED_TYPE_GENERIC, 0) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpStream;
    use std::sync::Arc;

    /// Tests that use the credential store take turns: a read racing another thread's write in this
    /// process came back empty now and then.
    static STORE: Mutex<()> = Mutex::new(());

    /// None, with the reason printed, on a Linux machine without a keyring.
    fn store_turn() -> Option<std::sync::MutexGuard<'static, ()>> {
        #[cfg(target_os = "linux")]
        if let Err(e) = credential::connect() {
            eprintln!("skipped, no Secret Service: {e}");
            return None;
        }
        Some(STORE.lock().unwrap_or_else(|e| e.into_inner()))
    }

    #[test]
    fn credentials_round_trip_and_delete() {
        let Some(_turn) = store_turn() else { return };
        let target = format!("Ambatune/test-{}", std::process::id());
        credential::write(&target, "me@example.com", "1//secret").unwrap();
        assert_eq!(credential::read(&target), Some(("me@example.com".into(), "1//secret".into())));
        credential::write(&target, "renamed@example.com", "1//new").unwrap();
        assert_eq!(credential::read(&target), Some(("renamed@example.com".into(), "1//new".into())), "one entry per target");
        credential::delete(&target);
        assert_eq!(credential::read(&target), None);
    }

    fn mock() -> OAuth {
        OAuth {
            client_id: "client-123.apps.googleusercontent.com".into(),
            client_secret: "not-a-secret".into(),
            auth_url: "https://accounts.google.com/o/oauth2/v2/auth".into(),
            token_url: String::new(),
            revoke_url: String::new(),
            userinfo_url: String::new(),
        }
    }

    fn params(url: &str) -> Vec<(String, String)> {
        url.split_once('?').unwrap().1.split('&').map(|kv| kv.split_once('=').unwrap()).map(|(k, v)| (k.to_string(), decode(v))).collect()
    }

    fn get<'a>(p: &'a [(String, String)], k: &str) -> &'a str {
        p.iter().find(|x| x.0 == k).map(|x| x.1.as_str()).unwrap_or("")
    }

    #[test]
    fn consent_url_asks_for_pkce_loopback_and_drive_appdata_only() {
        let (verifier, challenge) = pkce();
        assert!((43..=128).contains(&verifier.len()));
        assert_eq!(challenge, URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes())));
        let url = mock().consent_url("http://127.0.0.1:50123/", &challenge, "st");
        assert!(url.starts_with("https://accounts.google.com/o/oauth2/v2/auth?"));
        let p = params(&url);
        assert_eq!(get(&p, "client_id"), "client-123.apps.googleusercontent.com");
        assert_eq!(get(&p, "redirect_uri"), "http://127.0.0.1:50123/");
        assert_eq!(get(&p, "code_challenge_method"), "S256");
        assert_eq!(get(&p, "code_challenge"), challenge);
        assert_eq!(get(&p, "response_type"), "code");
        assert_eq!(get(&p, "scope"), "openid email profile https://www.googleapis.com/auth/drive.appdata");
        assert_eq!(get(&p, "prompt"), "select_account consent", "the chooser shows, and a refresh token comes back");
        assert!(!url.contains("youtube"));
    }

    /// Runs only in builds with the real client baked in; never prints its values.
    #[test]
    fn built_in_client_makes_a_valid_consent_url() {
        let Some(oauth) = OAuth::google() else {
            eprintln!("no Google client in this build; skipped");
            return;
        };
        let (_, challenge) = pkce();
        let p = params(&oauth.consent_url("http://127.0.0.1:1/", &challenge, "st"));
        let id = get(&p, "client_id");
        assert!(id.ends_with(".apps.googleusercontent.com"), "client id shape");
        assert!(!oauth.client_secret.is_empty());
        assert_eq!(get(&p, "code_challenge_method"), "S256");
    }

    /// Asks Google whether it accepts the built-in client with a loopback redirect, without
    /// signing in: scripts/with-google-oauth.ps1 cargo test -p app google_accepts -- --ignored
    #[test]
    #[ignore]
    fn google_accepts_the_built_in_client() {
        let oauth = OAuth::google().expect("built without the Google client");
        let (_, challenge) = pkce();
        let url = oauth.consent_url("http://127.0.0.1:53682/", &challenge, "st");
        let http = Client::builder().redirect(reqwest::redirect::Policy::none()).build().unwrap();
        let res = http.get(&url).send().unwrap();
        let status = res.status().as_u16();
        let to = res.headers().get("location").and_then(|v| v.to_str().ok()).unwrap_or_default().to_string();
        assert!(status == 302 || status == 200, "consent page answered {status}");
        assert!(!to.contains("/error") && !to.contains("authError"), "Google rejected the client or the redirect");
        eprintln!("consent page: {status}, redirects to {}", to.split('?').next().unwrap_or_default());
    }

    fn browser(port: u16, path: &str) -> String {
        let mut s = TcpStream::connect((Ipv4Addr::LOCALHOST, port)).unwrap();
        s.set_nodelay(true).unwrap();
        // In two pieces, as a browser's request may arrive; the pause outlasts the accept poll.
        s.write_all(b"GET ").unwrap();
        std::thread::sleep(Duration::from_millis(200));
        write!(s, "{path} HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n").unwrap();
        let mut out = String::new();
        s.read_to_string(&mut out).unwrap();
        out
    }

    #[test]
    fn loopback_returns_the_code_and_a_friendly_page() {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let port = listener.local_addr().unwrap().port();
        let waiter = std::thread::spawn(move || wait_for_code(&listener, "st8", &AtomicBool::new(false), Duration::from_secs(10)));
        assert!(browser(port, "/favicon.ico").contains("200 OK"));
        assert!(browser(port, "/?state=wrong&code=evil").contains("200 OK"), "other state is ignored");
        let page = browser(port, "/?state=st8&code=4%2F0Ab-x_y&scope=email");
        assert!(page.contains("return to Ambatune"));
        assert_eq!(waiter.join().unwrap(), Ok("4/0Ab-x_y".to_string()));
    }

    #[test]
    fn loopback_reports_denied_and_cancel() {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let port = listener.local_addr().unwrap().port();
        let waiter = std::thread::spawn(move || wait_for_code(&listener, "s", &AtomicBool::new(false), Duration::from_secs(10)));
        assert!(browser(port, "/?error=access_denied&state=s").contains("didn't finish"));
        assert_eq!(waiter.join().unwrap(), Err(SignInError::Denied));

        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let cancel = Arc::new(AtomicBool::new(false));
        let c = cancel.clone();
        let waiter = std::thread::spawn(move || wait_for_code(&listener, "s", &c, Duration::from_secs(10)));
        cancel.store(true, Ordering::Relaxed);
        assert_eq!(waiter.join().unwrap(), Err(SignInError::Cancelled));
    }

    /// A fake token endpoint answering `replies` in order; returns its URL and the request bodies.
    fn token_server(replies: Vec<(u16, String)>) -> (String, std::thread::JoinHandle<Vec<String>>) {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let url = format!("http://127.0.0.1:{}/token", listener.local_addr().unwrap().port());
        let handle = std::thread::spawn(move || {
            let mut bodies = Vec::new();
            for (status, body) in replies {
                let (mut s, _) = listener.accept().unwrap();
                let mut req = Vec::new();
                let mut buf = [0u8; 4096];
                // Read headers, then the Content-Length body.
                let body_start = loop {
                    let n = s.read(&mut buf).unwrap();
                    req.extend_from_slice(&buf[..n]);
                    if let Some(i) = req.windows(4).position(|w| w == b"\r\n\r\n") {
                        break i + 4;
                    }
                };
                let head = String::from_utf8_lossy(&req[..body_start]).to_lowercase();
                let len: usize = head.lines().find_map(|l| l.strip_prefix("content-length:")).map_or(0, |v| v.trim().parse().unwrap());
                while req.len() < body_start + len {
                    let n = s.read(&mut buf).unwrap();
                    req.extend_from_slice(&buf[..n]);
                }
                bodies.push(String::from_utf8_lossy(&req[body_start..]).into_owned());
                write!(s, "HTTP/1.1 {status} X\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).unwrap();
            }
            bodies
        });
        (url, handle)
    }

    fn id_token(email: &str) -> String {
        let claims = URL_SAFE_NO_PAD.encode(format!("{{\"email\":\"{email}\",\"sub\":\"1\",\"name\":\"Me\",\"picture\":\"https://lh3.googleusercontent.com/a/x=s96-c\"}}"));
        format!("eyJhbGciOiJSUzI1NiJ9.{claims}.sig")
    }

    #[test]
    fn exchanges_the_code_with_pkce_and_refreshes() {
        let ok = format!(
            "{{\"access_token\":\"ya29.a\",\"expires_in\":3599,\"refresh_token\":\"1//r\",\"scope\":\"openid {DRIVE_SCOPE} https://www.googleapis.com/auth/userinfo.email\",\"id_token\":\"{}\"}}",
            id_token("me@example.com")
        );
        let (url, server) = token_server(vec![(200, ok), (200, "{\"access_token\":\"ya29.b\",\"expires_in\":3599}".into()), (400, "{\"error\":\"invalid_grant\"}".into())]);
        let oauth = OAuth { token_url: url, ..mock() };
        let http = Client::new();
        let t = oauth
            .token(&http, &[("grant_type", "authorization_code"), ("code", "4/c"), ("code_verifier", "v"), ("redirect_uri", "http://127.0.0.1:9/")])
            .ok()
            .unwrap();
        assert_eq!((t.access.as_str(), t.refresh.as_deref()), ("ya29.a", Some("1//r")));
        let id = identity_from_id_token(t.id_token.as_deref().unwrap()).unwrap();
        assert_eq!((id.sub.as_str(), id.email.as_str(), id.name.as_str()), ("1", "me@example.com", "Me"));
        assert!(id.picture.starts_with("https://lh3.googleusercontent.com/"));
        let account = Account { sub: "1".into(), refresh: "1//r".into(), access: Mutex::new(None) };
        assert_eq!(account.access_token(&oauth, &http).unwrap(), "ya29.b");
        assert_eq!(account.access_token(&oauth, &http).unwrap(), "ya29.b", "cached");
        account.invalidate();
        assert!(matches!(account.access_token(&oauth, &http), Err(SyncError::SignedOut)));
        let bodies = server.join().unwrap();
        assert!(bodies[0].contains("code_verifier=v") && bodies[0].contains("grant_type=authorization_code"));
        assert!(bodies[0].contains("redirect_uri=http%3A%2F%2F127.0.0.1%3A9%2F"));
        assert!(bodies[1].contains("grant_type=refresh_token") && bodies[1].contains("refresh_token=1%2F%2Fr"));
    }

    #[test]
    fn refuses_subs_that_could_leave_their_folder() {
        assert!(valid_sub("110248495921238986420"));
        for bad in ["", "..", "a/b", "a\\b", "1 2", &"9".repeat(65)] {
            assert!(!valid_sub(bad), "{bad:?}");
        }
        assert_eq!(Identity::from_claims(&serde_json::json!({ "sub": "../x", "email": "e" })), None);
    }

    /// Each account keeps its own refresh token; signing one out leaves the other, and 2.3's
    /// single sign-in moves under its account's name.
    #[test]
    fn tokens_are_stored_per_account() {
        let Some(_turn) = store_turn() else { return };
        let (a, b) = (format!("9{}1", std::process::id()), format!("9{}2", std::process::id()));
        credential::write(&credential_name(&a), "a@example.com", "1//a").unwrap();
        credential::write(&credential_name(&b), "b@example.com", "1//b").unwrap();
        let (acc_a, acc_b) = (Account::load(&a).unwrap(), Account::load(&b).unwrap());
        assert_eq!((acc_a.refresh.as_str(), acc_b.refresh.as_str()), ("1//a", "1//b"));
        let (url, server) = token_server(vec![(200, String::new())]);
        let oauth = OAuth { revoke_url: url, ..mock() };
        sign_out(&oauth, &Client::new(), &acc_a);
        server.join().unwrap();
        assert!(Account::load(&a).is_none());
        assert_eq!(Account::load(&b).unwrap().refresh, "1//b");
        credential::delete(&credential_name(&b));

        // 2.3's credential: a token refresh, then userinfo names the account.
        let legacy = format!("Ambatune/test-legacy-{}", std::process::id());
        credential::write(&legacy, "old@example.com", "1//old").unwrap();
        let sub = format!("7{}", std::process::id());
        let info = format!("{{\"sub\":\"{sub}\",\"email\":\"new@example.com\",\"name\":\"N\"}}");
        let (url, server) = token_server(vec![(200, "{\"access_token\":\"ya29.l\",\"expires_in\":3599}".into()), (200, info)]);
        let oauth = OAuth { token_url: url.clone(), userinfo_url: url, ..mock() };
        let id = take_legacy_from(&legacy, &oauth, &Client::new()).unwrap().unwrap();
        server.join().unwrap();
        assert_eq!((id.sub.as_str(), id.email.as_str()), (sub.as_str(), "new@example.com"));
        assert_eq!(credential::read(&legacy), None, "the old entry is gone");
        assert_eq!(Account::load(&sub).unwrap().refresh, "1//old");
        assert!(take_legacy_from(&legacy, &oauth, &Client::new()).unwrap().is_none());
        credential::delete(&credential_name(&sub));
    }

    #[test]
    fn decodes_query_values() {
        assert_eq!(decode("a%2Fb+c%zz%4"), "a/b c%zz%4");
    }
}
