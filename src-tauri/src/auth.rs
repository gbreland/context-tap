use std::fs;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use jsonwebtoken::{decode, Algorithm, DecodingKey, Validation};
use tauri::Emitter;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

use crate::files;

const AUTH_URL: &str = "https://auth.openai.com/api/accounts/authorize";
const TOKEN_URL: &str = "https://auth.openai.com/api/accounts/oauth/token";
const RESOURCE: &str = "https://api.openai.com/v1";
const SCOPE: &str = "openid profile email offline_access resource.invoke chatgpt.tokens.use.direct";
const SUCCESS_PAGE: &str = "<!DOCTYPE html><html lang=\"en\"><head><meta charset=\"utf-8\"><title>Context Tap</title></head><body><main><h1>Login received</h1><p>You can close this window and return to Context Tap.</p></main></body></html>";

#[derive(Clone, Serialize, Deserialize, Default)]
pub struct Session {
    #[serde(default)]
    pub email: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub issuer: String,
    #[serde(default)]
    pub subject: String,
    #[serde(default)]
    pub client_id: String,
    #[serde(default)]
    pub ext_agent_host_id: String,
    #[serde(default)]
    pub id_token: String,
    #[serde(default)]
    pub access_token: String,
    #[serde(default)]
    pub refresh_token: String,
    #[serde(default)]
    pub token_type: String,
    #[serde(default)]
    pub expires_at: i64,
    #[serde(default)]
    pub scopes: Vec<String>,
    #[serde(default)]
    pub saved_at: String,
    #[serde(default)]
    pub reply_url: String,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Profile {
    pub signed_in: bool,
    pub email: String,
    pub name: String,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelRow {
    pub slug: String,
    pub display_name: String,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Usage {
    pub text: String,
    pub input: i64,
    pub output: i64,
    pub cached: Option<i64>,
    pub cache_write: Option<i64>,
}

pub struct Auth {
    session: Option<Session>,
    http: reqwest::blocking::Client,
}

impl Auth {
    pub fn load() -> Self {
        let http = reqwest::blocking::Client::builder()
            .timeout(Duration::from_secs(120))
            .build()
            .expect("HTTP client");
        let session = fs::read_to_string(auth_path())
            .ok()
            .and_then(|text| serde_json::from_str(&text).ok());
        Self { session, http }
    }

    pub fn profile(&self) -> Profile {
        match &self.session {
            Some(session) if !session.access_token.is_empty() => Profile {
                signed_in: true,
                email: session.email.clone(),
                name: if session.name.is_empty() { "Signed in".into() } else { session.name.clone() },
            },
            _ => Profile { signed_in: false, email: String::new(), name: String::new() },
        }
    }

    pub fn sign_out(&mut self) {
        self.session = None;
        let _ = fs::remove_file(auth_path());
    }

    pub fn start_sign_in(&mut self) -> Result<(String, PendingLogin), String> {
        let verifier = random_url(32);
        let state = random_url(24);
        let nonce = random_url(24);
        let listener = TcpListener::bind("127.0.0.1:0").map_err(|err| err.to_string())?;
        listener.set_nonblocking(false).map_err(|err| err.to_string())?;
        let port = listener.local_addr().map_err(|err| err.to_string())?.port();
        let redirect = format!("http://127.0.0.1:{port}/auth/callback");
        let client_id = self
            .session
            .as_ref()
            .map(|s| s.client_id.clone())
            .filter(|id| !id.is_empty())
            .unwrap_or_else(|| "dynamic_agent_client".into());
        let mut pairs = vec![
            ("client_id", client_id.clone()),
            ("response_type", "code".into()),
            ("redirect_uri", redirect.clone()),
            ("scope", SCOPE.into()),
            ("resource", RESOURCE.into()),
            ("state", state.clone()),
            ("nonce", nonce.clone()),
            ("code_challenge_method", "S256".into()),
            ("code_challenge", sha256_url(&verifier)),
            ("ext_agent_host_id", host_id()),
        ];
        if client_id == "dynamic_agent_client" {
            pairs.push(("agent_name_hint", "Context Tap".into()));
        } else if let Some(session) = &self.session {
            if !session.id_token.is_empty() {
                pairs.push(("id_token_hint", session.id_token.clone()));
            }
        }
        let url = format!("{AUTH_URL}?{}", form_encode(&pairs));
        Ok((url, PendingLogin { listener, verifier, state, nonce, redirect, client_id }))
    }

    pub fn finish_sign_in(&mut self, login: LoginCode) -> Result<Profile, String> {
        let LoginCode { verifier, state, nonce, redirect, client_id, callback } = login;
        if !callback.error.is_empty() {
            return Err(callback.error);
        }
        if callback.code.is_empty() {
            return Err("ChatGPT did not return a login code.".into());
        }
        if callback.state != state {
            return Err("ChatGPT login state did not match.".into());
        }
        let exchange_id = if callback.client_id.is_empty() {
            client_id
        } else {
            callback.client_id.clone()
        };
        let token: Value = self.post_form(TOKEN_URL, &[
            ("grant_type", "authorization_code".into()),
            ("client_id", exchange_id.clone()),
            ("code", callback.code),
            ("code_verifier", verifier),
            ("redirect_uri", redirect),
            ("resource", RESOURCE.into()),
        ], None)?;
        let id_token = token["id_token"].as_str().unwrap_or("").to_string();
        let identity = verify_id_token(&self.http, &id_token, &exchange_id, &nonce)?;
        let aud = identity["aud"].as_str().unwrap_or("");
        let issued = if !callback.client_id.is_empty() {
            callback.client_id
        } else if !aud.is_empty() && aud != "dynamic_agent_client" {
            aud.to_string()
        } else {
            exchange_id
        };
        self.session = Some(Session {
            email: identity["email"].as_str().unwrap_or("").to_string(),
            name: profile_name(&identity),
            issuer: identity["iss"].as_str().unwrap_or("").to_string(),
            subject: identity["sub"].as_str().unwrap_or("").to_string(),
            client_id: issued,
            ext_agent_host_id: host_id(),
            id_token,
            access_token: token["access_token"].as_str().unwrap_or("").to_string(),
            refresh_token: token["refresh_token"].as_str().unwrap_or("").to_string(),
            token_type: token["token_type"].as_str().unwrap_or("").to_string(),
            expires_at: now_secs() + token["expires_in"].as_i64().unwrap_or(3600),
            scopes: token["scope"].as_str().unwrap_or("").split_whitespace().map(str::to_string).collect(),
            saved_at: chrono_stamp(),
            reply_url: String::new(),
        });
        self.save()?;
        Ok(self.profile())
    }

    pub fn list_models(&mut self) -> Result<Vec<ModelRow>, String> {
        let token = self.access_token()?;
        let body = self.send("GET", "https://api.openai.com/v1/models", None, Some(&token))?;
        let rows = body["models"].as_array().or_else(|| body["data"].as_array()).cloned().unwrap_or_default();
        Ok(rows.iter().filter(|row| {
            row["visibility"].as_str().map(|v| v == "list").unwrap_or(true)
        }).filter_map(|row| {
            let slug = row["slug"].as_str().or_else(|| row["id"].as_str())?.to_string();
            if slug.is_empty() {
                return None;
            }
            let display_name = row["display_name"].as_str().unwrap_or(&slug).to_string();
            Some(ModelRow { slug, display_name })
        }).collect())
    }

    pub fn stream_reply(
        &mut self,
        app: &tauri::AppHandle,
        model: &str,
        input: Value,
        cache_key: &str,
    ) -> Result<Usage, String> {
        let mut body = json!({
            "model": model,
            "input": input,
            "store": false,
            "stream": true,
        });
        if !cache_key.is_empty() {
            body["prompt_cache_key"] = json!(cache_key);
        }
        let saved = self.session.as_ref().map(|s| s.reply_url.clone()).unwrap_or_default();
        let urls: Vec<String> = if saved.is_empty() {
            vec![
                "https://chatgpt.com/backend-api/codex/responses".into(),
                "https://api.openai.com/v1/responses".into(),
            ]
        } else {
            vec![saved]
        };
        let mut last = String::from("ChatGPT did not answer.");
        for (index, url) in urls.iter().enumerate() {
            match self.post_reply(app, url, &body, cache_key) {
                Ok(usage) => {
                    if let Some(session) = &mut self.session {
                        session.reply_url = url.clone();
                        let _ = self.save();
                    }
                    return Ok(usage);
                }
                Err(err) => {
                    let wrong = err.starts_with("HTTP 400") || err.starts_with("HTTP 401")
                        || err.starts_with("HTTP 403") || err.starts_with("HTTP 404")
                        || err.starts_with("HTTP 405") || !err.starts_with("HTTP ");
                    last = err;
                    if !wrong || index + 1 == urls.len() {
                        return Err(last);
                    }
                }
            }
        }
        Err(last)
    }

    fn post_reply(&mut self, app: &tauri::AppHandle, url: &str, body: &Value, cache_key: &str) -> Result<Usage, String> {
        let token = self.access_token()?;
        let mut request = self.http.post(url)
            .header("Authorization", format!("Bearer {token}"))
            .header("Accept", "text/event-stream")
            .header("originator", "context-tap")
            .json(body);
        if !cache_key.is_empty() {
            request = request.header("session-id", cache_key);
        }
        let response = request.send().map_err(|err| err.to_string())?;
        let status = response.status();
        if !status.is_success() {
            let text = response.text().unwrap_or_default();
            return Err(http_error(&text, status.as_u16()));
        }
        let mut response = response;
        let mut pending = String::new();
        let mut text = String::new();
        let mut completed = false;
        let mut usage = None;
        let mut buf = [0_u8; 8192];
        loop {
            let count = response.read(&mut buf).map_err(|err| err.to_string())?;
            if count == 0 {
                break;
            }
            pending.push_str(&String::from_utf8_lossy(&buf[..count]));
            while let Some(split) = pending.find("\n\n") {
                let block = pending[..split].to_string();
                pending = pending[split + 2..].to_string();
                let mut data = String::new();
                for line in block.lines() {
                    if let Some(rest) = line.strip_prefix("data:") {
                        data.push_str(rest.trim());
                    }
                }
                if data.is_empty() || data == "[DONE]" {
                    continue;
                }
                let event: Value = serde_json::from_str(&data).map_err(|err| err.to_string())?;
                match event["type"].as_str().unwrap_or("") {
                    "response.output_text.delta" => {
                        if let Some(delta) = event["delta"].as_str() {
                            text.push_str(delta);
                            let _ = app.emit("chat-delta", &text);
                        }
                    }
                    "response.completed" => {
                        completed = true;
                        usage = usage_from(&event["response"]["usage"]);
                    }
                    "response.failed" => {
                        let message = event["response"]["error"]["message"].as_str().unwrap_or("ChatGPT request failed.");
                        return Err(message.to_string());
                    }
                    _ => {}
                }
            }
        }
        if !completed {
            return Err("ChatGPT ended the reply before it was complete.".into());
        }
        let usage = usage.unwrap_or(Usage { text: text.clone(), input: 0, output: 0, cached: None, cache_write: None });
        Ok(Usage { text, ..usage })
    }

    fn access_token(&mut self) -> Result<String, String> {
        let session = self.session.as_ref().ok_or("Sign in with ChatGPT first.")?;
        if session.access_token.is_empty() {
            return Err("Sign in with ChatGPT first.".into());
        }
        if session.expires_at > now_secs() + 60 {
            return Ok(session.access_token.clone());
        }
        let client_id = session.client_id.clone();
        let refresh = session.refresh_token.clone();
        let token: Value = self.post_form(TOKEN_URL, &[
            ("grant_type", "refresh_token".into()),
            ("client_id", client_id),
            ("refresh_token", refresh),
            ("resource", RESOURCE.into()),
        ], None)?;
        let session = self.session.as_mut().ok_or("Sign in with ChatGPT first.")?;
        session.access_token = token["access_token"].as_str().unwrap_or("").to_string();
        if let Some(refresh) = token["refresh_token"].as_str() {
            session.refresh_token = refresh.to_string();
        }
        session.expires_at = now_secs() + token["expires_in"].as_i64().unwrap_or(3600);
        if let Some(scope) = token["scope"].as_str() {
            session.scopes = scope.split_whitespace().map(str::to_string).collect();
        }
        let access = session.access_token.clone();
        self.save()?;
        Ok(access)
    }

    fn post_form(&self, url: &str, fields: &[(&str, String)], token: Option<&str>) -> Result<Value, String> {
        self.send("POST", url, Some(form_encode(fields)), token)
    }

    fn send(&self, method: &str, url: &str, body: Option<String>, token: Option<&str>) -> Result<Value, String> {
        let mut request = match method {
            "GET" => self.http.get(url),
            _ => self.http.post(url),
        };
        if let Some(token) = token {
            request = request.header("Authorization", format!("Bearer {token}"));
        }
        if let Some(body) = body {
            let content = if body.starts_with('{') { "application/json" } else { "application/x-www-form-urlencoded" };
            request = request.header("Content-Type", content).body(body);
        }
        let response = request.send().map_err(|err| err.to_string())?;
        let status = response.status();
        let text = response.text().unwrap_or_default();
        if !status.is_success() {
            return Err(http_error(&text, status.as_u16()));
        }
        if text.trim().starts_with('{') || text.trim().starts_with('[') {
            serde_json::from_str(&text).map_err(|err| err.to_string())
        } else {
            Ok(Value::String(text))
        }
    }

    fn save(&self) -> Result<(), String> {
        let Some(session) = &self.session else { return Ok(()) };
        let dir = files::data_dir();
        fs::create_dir_all(&dir).map_err(|err| err.to_string())?;
        let text = serde_json::to_string_pretty(session).map_err(|err| err.to_string())?;
        fs::write(auth_path(), text).map_err(|err| err.to_string())
    }
}

fn auth_path() -> std::path::PathBuf {
    files::data_dir().join("chatgpt-auth.json")
}

fn now_secs() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

fn chrono_stamp() -> String {
    now_secs().to_string()
}

fn random_url(size: usize) -> String {
    let mut bytes = vec![0_u8; size];
    getrandom::getrandom(&mut bytes).expect("random");
    URL_SAFE_NO_PAD.encode(bytes)
}

fn sha256_url(text: &str) -> String {
    let digest = Sha256::digest(text.as_bytes());
    URL_SAFE_NO_PAD.encode(digest)
}

fn form_encode(fields: &[(&str, String)]) -> String {
    fields.iter().map(|(key, value)| {
        format!("{}={}", encode(key), encode(value))
    }).collect::<Vec<_>>().join("&")
}

fn encode(text: &str) -> String {
    let mut out = String::new();
    for byte in text.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => out.push(byte as char),
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}

pub struct PendingLogin {
    listener: TcpListener,
    verifier: String,
    state: String,
    nonce: String,
    redirect: String,
    client_id: String,
}

pub struct LoginCode {
    verifier: String,
    state: String,
    nonce: String,
    redirect: String,
    client_id: String,
    callback: Callback,
}

impl PendingLogin {
    pub fn wait(self) -> Result<LoginCode, String> {
        let PendingLogin { listener, verifier, state, nonce, redirect, client_id } = self;
        let callback = wait_for_code(listener)?;
        Ok(LoginCode { verifier, state, nonce, redirect, client_id, callback })
    }
}

struct Callback {
    code: String,
    state: String,
    client_id: String,
    error: String,
}

fn wait_for_code(listener: TcpListener) -> Result<Callback, String> {
    listener.set_nonblocking(true).map_err(|err| err.to_string())?;
    let deadline = SystemTime::now() + Duration::from_secs(180);
    loop {
        if SystemTime::now() > deadline {
            return Err("ChatGPT login timed out.".into());
        }
        match listener.accept() {
            Ok((mut stream, _)) => {
                stream.set_read_timeout(Some(Duration::from_secs(5))).ok();
                let mut buf = Vec::new();
                let mut tmp = [0_u8; 2048];
                loop {
                    match stream.read(&mut tmp) {
                        Ok(0) => break,
                        Ok(n) => {
                            buf.extend_from_slice(&tmp[..n]);
                            if buf.windows(4).any(|w| w == b"\r\n\r\n") {
                                break;
                            }
                        }
                        Err(_) => break,
                    }
                }
                let text = String::from_utf8_lossy(&buf);
                let start = text.lines().next().unwrap_or("");
                let target = start.split(' ').nth(1).unwrap_or("/");
                let (path, query) = target.split_once('?').unwrap_or((target, ""));
                let page = if path.starts_with("/auth/callback") { SUCCESS_PAGE } else { "" };
                let header = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{page}",
                    page.len()
                );
                let _ = stream.write_all(header.as_bytes());
                if path.starts_with("/auth/callback") {
                    let params = form_decode(query);
                    return Ok(Callback {
                        code: params.get("code").cloned().unwrap_or_default(),
                        state: params.get("state").cloned().unwrap_or_default(),
                        client_id: params.get("client_id").cloned().unwrap_or_default(),
                        error: params.get("error").cloned().unwrap_or_default(),
                    });
                }
            }
            Err(err) if err.kind() == std::io::ErrorKind::WouldBlock => {
                std::thread::sleep(Duration::from_millis(50));
            }
            Err(err) => return Err(err.to_string()),
        }
    }
}

fn form_decode(query: &str) -> std::collections::HashMap<String, String> {
    let mut map = std::collections::HashMap::new();
    for part in query.split('&') {
        if part.is_empty() {
            continue;
        }
        let (raw_key, raw_value) = part.split_once('=').unwrap_or((part, ""));
        map.insert(percent_decode(raw_key), percent_decode(raw_value));
    }
    map
}

fn percent_decode(text: &str) -> String {
    let text = text.replace('+', " ");
    let bytes = text.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(value) = u8::from_str_radix(std::str::from_utf8(&bytes[i + 1..i + 3]).unwrap_or(""), 16) {
                out.push(value);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn host_id() -> String {
    let path = files::data_dir().join("host.json");
    if let Ok(text) = fs::read_to_string(&path) {
        if let Ok(value) = serde_json::from_str::<Value>(&text) {
            if let Some(id) = value["ext_agent_host_id"].as_str() {
                if !id.is_empty() {
                    return id.to_string();
                }
            }
        }
    }
    let id = format!("urn:uuid:{}", uuid_v4());
    let _ = fs::create_dir_all(files::data_dir());
    let _ = fs::write(path, serde_json::to_string(&json!({ "ext_agent_host_id": id })).unwrap_or_default());
    id
}

fn uuid_v4() -> String {
    let mut bytes = [0_u8; 16];
    getrandom::getrandom(&mut bytes).expect("random");
    bytes[6] = (bytes[6] & 0x0f) | 0x40;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    format!(
        "{:02x}{:02x}{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}{:02x}{:02x}{:02x}{:02x}",
        bytes[0], bytes[1], bytes[2], bytes[3], bytes[4], bytes[5], bytes[6], bytes[7],
        bytes[8], bytes[9], bytes[10], bytes[11], bytes[12], bytes[13], bytes[14], bytes[15]
    )
}

fn verify_id_token(http: &reqwest::blocking::Client, token: &str, client_id: &str, nonce: &str) -> Result<Value, String> {
    let header = jsonwebtoken::decode_header(token).map_err(|_| "ChatGPT did not return a verifiable identity.".to_string())?;
    if header.alg != Algorithm::RS256 {
        return Err("ChatGPT identity used an unsupported algorithm.".into());
    }
    let kid = header.kid.unwrap_or_default();
    let config: Value = http.get("https://auth.openai.com/.well-known/openid-configuration")
        .send().map_err(|err| err.to_string())?
        .json().map_err(|err| err.to_string())?;
    let jwks_uri = config["jwks_uri"].as_str().unwrap_or("");
    let jwks: Value = http.get(jwks_uri).send().map_err(|err| err.to_string())?.json().map_err(|err| err.to_string())?;
    let key = jwks["keys"].as_array().and_then(|keys| {
        keys.iter().find(|item| item["kid"].as_str() == Some(kid.as_str()) && item["kty"].as_str() == Some("RSA"))
    }).ok_or("ChatGPT identity key was not found.")?;
    let n = key["n"].as_str().unwrap_or("");
    let e = key["e"].as_str().unwrap_or("");
    let decoding = DecodingKey::from_rsa_components(n, e).map_err(|_| "ChatGPT identity key was not found.".to_string())?;
    let mut validation = Validation::new(Algorithm::RS256);
    validation.set_issuer(&["https://auth.openai.com"]);
    validation.validate_aud = false;
    let data = decode::<Value>(token, &decoding, &validation).map_err(|_| "ChatGPT identity signature was rejected.".to_string())?;
    let payload = data.claims;
    if !audience_ok(&payload["aud"], client_id) {
        return Err(format!("ChatGPT identity audience was rejected: {}.", payload["aud"]));
    }
    if payload["nonce"].as_str() != Some(nonce) {
        return Err("ChatGPT identity nonce was rejected.".into());
    }
    Ok(payload)
}

fn audience_ok(aud: &Value, client_id: &str) -> bool {
    let mut allowed = vec!["dynamic_agent_client".to_string(), RESOURCE.to_string()];
    if !client_id.is_empty() {
        allowed.push(client_id.to_string());
    }
    let got: Vec<String> = if let Some(list) = aud.as_array() {
        list.iter().filter_map(|v| v.as_str().map(str::to_string)).collect()
    } else {
        vec![aud.as_str().unwrap_or("").to_string()]
    };
    got.iter().any(|item| allowed.iter().any(|ok| ok == item))
}

fn profile_name(claims: &Value) -> String {
    let name = claims["name"].as_str().unwrap_or("").trim().to_string();
    if !name.is_empty() {
        return name;
    }
    [claims["given_name"].as_str().unwrap_or(""), claims["family_name"].as_str().unwrap_or("")]
        .into_iter()
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

fn http_error(text: &str, status: u16) -> String {
    if status == 502 || status == 503 || status == 504 {
        return "ChatGPT did not answer. Try sign-in again.".into();
    }
    if let Ok(value) = serde_json::from_str::<Value>(text) {
        let item = &value["error"];
        if item["type"].as_str() == Some("rejected_by_access_enforcement") {
            return "ChatGPT cannot store chats for this sign-in.".into();
        }
        if let Some(message) = item["message"].as_str() {
            if !message.is_empty() {
                return format!("HTTP {status} {message}");
            }
        }
    }
    if text.trim().is_empty() {
        format!("HTTP {status}")
    } else {
        format!("HTTP {status} {}", text.trim())
    }
}

fn usage_from(raw: &Value) -> Option<Usage> {
    if raw.is_null() {
        return None;
    }
    let input = raw["input_tokens"].as_i64().unwrap_or(0);
    let output = raw["output_tokens"].as_i64().unwrap_or(0);
    if raw["input_tokens"].as_i64().is_none() && raw["output_tokens"].as_i64().is_none() {
        return None;
    }
    let details = &raw["input_tokens_details"];
    let cached = details["cached_tokens"].as_i64();
    let cache_write = details["cache_write_tokens"].as_i64().or_else(|| raw["cache_write_tokens"].as_i64());
    Some(Usage { text: String::new(), input, output, cached, cache_write })
}
