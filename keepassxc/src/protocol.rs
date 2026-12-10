//! The KeePassXC browser-integration protocol, spoken through `keepassxc-proxy`.
//!
//! The proxy is started as a child process and relays messages to the running KeePassXC.
//! Framing is the browser native-messaging one: a 4-byte little-endian length, then JSON.
//!
//! Every session starts with `change-public-keys` (fresh X25519 key pairs on both sides); all
//! later messages are NaCl `crypto_box` (X25519 + XSalsa20-Poly1305) encrypted JSON, with a
//! random 24-byte nonce that KeePassXC answers incremented. An *association* (approved once by
//! the user in KeePassXC) is a long-lived identification key pair plus the id the user gave
//! it; `test-associate` proves it at the start of each session.

use base64::{engine::general_purpose::STANDARD as B64, Engine};
use crypto_box::aead::{Aead, AeadCore, OsRng};
use crypto_box::{PublicKey, SalsaBox, SecretKey};
use serde_json::{json, Value};
use std::io::{Read, Write};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};

/// A stored association: the id KeePassXC knows it by and the identification key pair.
pub struct Association {
    pub id: String,
    pub id_key: SecretKey,
}

impl Association {
    pub fn id_public_b64(&self) -> String {
        B64.encode(self.id_key.public_key().as_bytes())
    }

    pub fn secret_b64(&self) -> String {
        B64.encode(self.id_key.to_bytes())
    }

    pub fn from_parts(id: &str, secret_b64: &str) -> Result<Self, String> {
        let bytes: [u8; 32] = B64
            .decode(secret_b64)
            .map_err(|e| format!("bad association key: {e}"))?
            .try_into()
            .map_err(|_| "bad association key length".to_string())?;
        Ok(Association { id: id.to_string(), id_key: SecretKey::from(bytes) })
    }
}

/// One entry as `get-database-entries` lists it: no secrets.
#[derive(Debug, Clone, serde::Deserialize)]
pub struct ListedEntry {
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub uuid: String,
    #[serde(default)]
    pub url: String,
}

pub struct Session {
    child: Child,
    stdin: ChildStdin,
    stdout: ChildStdout,
    client_id: String,
    client_key: SecretKey,
    host: SalsaBox,
}

fn random_b64() -> String {
    B64.encode(SalsaBox::generate_nonce(&mut OsRng))
}

fn error_of(v: &Value) -> Option<String> {
    let code = v.get("errorCode")?;
    let text = v.get("error").and_then(Value::as_str).unwrap_or("no error text");
    Some(format!("KeePassXC error {code}: {text}"))
}

impl Session {
    /// Start the proxy and exchange public keys with KeePassXC.
    pub fn connect(proxy: &str) -> Result<Self, String> {
        let mut cmd = Command::new(proxy);
        cmd.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
        }
        let mut child = cmd.spawn().map_err(|e| format!("could not start {proxy}: {e}"))?;
        let stdin = child.stdin.take().ok_or("no proxy stdin")?;
        let stdout = child.stdout.take().ok_or("no proxy stdout")?;
        let client_key = SecretKey::generate(&mut OsRng);
        let client_id = random_b64();
        // Placeholder box until the host key is known; replaced right below.
        let host = SalsaBox::new(&client_key.public_key(), &client_key);
        let mut s = Session { child, stdin, stdout, client_id, client_key, host };

        let nonce = random_b64();
        let reply = s.exchange(&json!({
            "action": "change-public-keys",
            "publicKey": B64.encode(s.client_key.public_key().as_bytes()),
            "nonce": nonce,
            "clientID": s.client_id,
        }))?;
        if let Some(e) = error_of(&reply) {
            return Err(e);
        }
        let host_pk: [u8; 32] = reply
            .get("publicKey")
            .and_then(Value::as_str)
            .ok_or("KeePassXC sent no public key (is browser integration enabled?)")
            .and_then(|k| B64.decode(k).map_err(|_| "bad host key"))?
            .try_into()
            .map_err(|_| "bad host key length")?;
        s.host = SalsaBox::new(&PublicKey::from(host_pk), &s.client_key);
        Ok(s)
    }

    fn write_frame(&mut self, v: &Value) -> Result<(), String> {
        let body = serde_json::to_vec(v).map_err(|e| e.to_string())?;
        let len = u32::try_from(body.len()).map_err(|_| "message too large")?;
        self.stdin.write_all(&len.to_le_bytes()).map_err(|e| format!("proxy write: {e}"))?;
        self.stdin.write_all(&body).map_err(|e| format!("proxy write: {e}"))?;
        self.stdin.flush().map_err(|e| format!("proxy write: {e}"))
    }

    fn read_frame(&mut self) -> Result<Value, String> {
        let mut len = [0u8; 4];
        self.stdout.read_exact(&mut len).map_err(|e| format!("proxy closed ({e}); is KeePassXC running?"))?;
        let len = u32::from_le_bytes(len) as usize;
        if len > 16 * 1024 * 1024 {
            return Err("proxy sent an oversized message".into());
        }
        let mut body = vec![0u8; len];
        self.stdout.read_exact(&mut body).map_err(|e| format!("proxy read: {e}"))?;
        serde_json::from_slice(&body).map_err(|e| format!("proxy sent bad JSON: {e}"))
    }

    /// Send one message and return the reply with the same action (skipping notifications
    /// such as database-locked that KeePassXC may push in between).
    fn exchange(&mut self, msg: &Value) -> Result<Value, String> {
        let action = msg["action"].as_str().unwrap_or_default().to_string();
        self.write_frame(msg)?;
        loop {
            let reply = self.read_frame()?;
            if reply.get("action").and_then(Value::as_str) == Some(action.as_str()) {
                return Ok(reply);
            }
        }
    }

    /// An encrypted request: `payload` gets the action added, is boxed, sent, and the reply
    /// decrypted.
    pub fn request(&mut self, action: &str, mut payload: Value) -> Result<Value, String> {
        payload["action"] = json!(action);
        let nonce = SalsaBox::generate_nonce(&mut OsRng);
        let plain = serde_json::to_vec(&payload).map_err(|e| e.to_string())?;
        let sealed = self.host.encrypt(&nonce, plain.as_slice()).map_err(|_| "encryption failed")?;
        let reply = self.exchange(&json!({
            "action": action,
            "message": B64.encode(sealed),
            "nonce": B64.encode(nonce),
            "clientID": self.client_id,
            // A locked database: KeePassXC brings up its unlock window (the request still fails).
            "triggerUnlock": "true",
        }))?;
        let Some(message) = reply.get("message").and_then(Value::as_str) else {
            return Err(error_of(&reply).unwrap_or_else(|| format!("{action}: reply without message")));
        };
        let rnonce = reply.get("nonce").and_then(Value::as_str).ok_or("reply without nonce")?;
        let rnonce: [u8; 24] = B64
            .decode(rnonce)
            .map_err(|_| "bad reply nonce")?
            .try_into()
            .map_err(|_| "bad reply nonce length")?;
        let opened = self
            .host
            .decrypt(&rnonce.into(), B64.decode(message).map_err(|_| "bad reply")?.as_slice())
            .map_err(|_| "could not decrypt the reply")?;
        let v: Value = serde_json::from_slice(&opened).map_err(|e| format!("bad reply JSON: {e}"))?;
        match error_of(&v) {
            Some(e) => Err(e),
            None => Ok(v),
        }
    }

    /// Ask KeePassXC for a new association; the user names it in a KeePassXC dialog.
    pub fn associate(&mut self) -> Result<Association, String> {
        let id_key = SecretKey::generate(&mut OsRng);
        let reply = self.request(
            "associate",
            json!({
                "key": B64.encode(self.client_key.public_key().as_bytes()),
                "idKey": B64.encode(id_key.public_key().as_bytes()),
            }),
        )?;
        let id = reply.get("id").and_then(Value::as_str).ok_or("association was not accepted")?;
        Ok(Association { id: id.to_string(), id_key })
    }

    pub fn test_associate(&mut self, a: &Association) -> Result<(), String> {
        self.request("test-associate", json!({ "id": a.id, "key": a.id_public_b64() })).map(|_| ())
    }

    /// Title, uuid and url of every entry in the open database (no secrets, no prompt).
    pub fn database_entries(&mut self) -> Result<Vec<ListedEntry>, String> {
        let reply = self.request("get-database-entries", json!({}))?;
        let entries = reply.get("entries").cloned().unwrap_or(Value::Array(Vec::new()));
        serde_json::from_value(entries).map_err(|e| format!("unexpected entry list: {e}"))
    }

    /// Login and password of one entry, by uuid. KeePassXC may ask the user to allow it.
    pub fn login_by_uuid(&mut self, keys: &[Association], uuid: &str) -> Result<(String, String), String> {
        let keys: Vec<Value> = keys.iter().map(|a| json!({ "id": a.id, "key": a.id_public_b64() })).collect();
        let reply = self.request(
            "get-logins",
            json!({ "url": format!("keepassxc://by-uuid/{uuid}"), "keys": keys }),
        )?;
        let entry = reply
            .get("entries")
            .and_then(Value::as_array)
            .and_then(|e| e.first())
            .ok_or("KeePassXC returned no entry (denied, or no such uuid)")?;
        let field = |k: &str| entry.get(k).and_then(Value::as_str).unwrap_or_default().to_string();
        Ok((field("login"), field("password")))
    }
}

impl Session {
    /// Create an entry (`set-login` with no uuid). KeePassXC titles it with the URL's host; it
    /// goes into the default browser group unless `group` gives an existing group's name and uuid.
    pub fn add_login(&mut self, url: &str, login: &str, password: &str, group: Option<(&str, &str)>) -> Result<(), String> {
        let (group, group_uuid) = group.unwrap_or(("", ""));
        self.request(
            "set-login",
            json!({
                "url": url, "submitUrl": url, "login": login, "password": password,
                "uuid": "", "group": group, "groupUuid": group_uuid,
            }),
        )
        .map(|_| ())
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}
