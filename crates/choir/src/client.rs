//! COND-04..08: the clearinghouse client. Protocol only: the HTTP itself
//! goes through [`Transport`], which the app implements (ureq) and the
//! tests fake. API: `docs/conductorbird.md`.

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

/// One HTTP exchange.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Request {
    pub method: &'static str,
    /// Full URL.
    pub url: String,
    pub bearer: Option<String>,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
    pub content_type: Option<&'static str>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Response {
    pub status: u16,
    pub body: Vec<u8>,
}

/// Sends requests. Network errors are `Err(message)`; HTTP errors are a
/// [`Response`] with that status.
pub trait Transport {
    fn send(&self, req: Request) -> Result<Response, String>;
}

/// A failed call: `status` 0 means the network, else the HTTP status with
/// the server's error code and message.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ApiError {
    pub status: u16,
    pub code: String,
    pub message: String,
}

impl std::fmt::Display for ApiError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if self.status == 0 {
            write!(f, "no connection: {}", self.message)
        } else {
            write!(f, "{} ({})", self.message, self.status)
        }
    }
}

/// Times come as Unix seconds (the worker) or text; keep them as text.
fn str_or_num<'de, D: serde::Deserializer<'de>>(d: D) -> Result<String, D::Error> {
    Ok(match serde_json::Value::deserialize(d)? {
        serde_json::Value::String(s) => s,
        serde_json::Value::Null => String::new(),
        v => v.to_string(),
    })
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Registered {
    pub conductor_id: String,
    pub key: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Choir {
    pub choir_id: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rehearsal_secret: Option<String>,
    /// COND-10: seconds per rehearsal code (30, 60 or 180); `None` = 30.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub code_step: Option<u64>,
    /// COND-07: a choir with no server, shared only through a folder.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub local: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MemberInfo {
    pub member_id: String,
    pub name: String,
    pub part: String,
    #[serde(default)]
    pub device_name: String,
    #[serde(default, deserialize_with = "str_or_num")]
    pub joined: String,
    #[serde(default)]
    pub revoked: bool,
    /// COND-11: "qr" when the member joined with the room's QR code.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub via: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InviteInfo {
    pub invite_id: String,
    pub name: String,
    pub part: String,
    #[serde(default)]
    pub email: String,
    pub method: String,
    #[serde(default, deserialize_with = "str_or_num")]
    pub expires: String,
    #[serde(default)]
    pub used: bool,
    #[serde(default)]
    pub locked: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Roster {
    pub members: Vec<MemberInfo>,
    pub invites: Vec<InviteInfo>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NewInvite {
    pub name: String,
    pub part: String,
    pub email: String,
    /// `"password"` or `"code"`.
    pub method: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub password: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Invite {
    pub invite_id: String,
    pub token: String,
    /// The invitation code to type ("KQ7M-2XPA").
    #[serde(default)]
    pub code: String,
    pub link: String,
    #[serde(default, deserialize_with = "str_or_num")]
    pub expires: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Joined {
    pub choir_id: String,
    pub choir_name: String,
    pub conductor_name: String,
    pub conductor_key: String,
    pub member_id: String,
    pub name: String,
    pub part: String,
    pub device_key: String,
    /// COND-16: the Ed25519 keys of the conductor's signed-in Macs (any of
    /// them may sign sets). `None` from servers before COND-16.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub conductor_keys: Option<Vec<String>>,
}

/// COND-20: who belongs to a choir, for serving its sets peer to peer.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Peers {
    #[serde(default)]
    pub endpoints: Vec<String>,
    #[serde(default)]
    pub hashes: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SetInfo {
    pub set_id: String,
    pub name: String,
    pub version: u64,
    #[serde(default)]
    pub sha256: String,
    #[serde(default)]
    pub size: u64,
    #[serde(default, deserialize_with = "str_or_num")]
    pub updated: String,
    /// COND-20: BLAKE3 of the bundle when shared peer to peer (empty for
    /// sets uploaded before COND-20).
    #[serde(default)]
    pub blake3: String,
    /// COND-20: endpoint ids of devices that have this version.
    #[serde(default)]
    pub providers: Vec<String>,
    /// COND-21: the conductor deleted the set (a tombstone: no bundle).
    #[serde(default)]
    pub deleted: bool,
    /// COND-21: the conductor's latest signed rename or delete.
    #[serde(default)]
    pub change: Option<crate::sign::SetChange>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Announced {
    pub set_id: String,
    pub version: u64,
    pub blake3: String,
    pub size: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Published {
    pub set_id: String,
    pub version: u64,
    pub sha256: String,
    pub size: u64,
}

/// The clearinghouse at `server` (no trailing slash).
pub struct Client<'a, T: Transport> {
    pub server: String,
    pub transport: &'a T,
}

/// Is `id` safe in a URL path (letters, digits, `-`, `_`; 1..=64)?
pub fn valid_id(id: &str) -> bool {
    (1..=64).contains(&id.len())
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

fn need_id(id: &str) -> Result<(), ApiError> {
    if valid_id(id) {
        Ok(())
    } else {
        Err(ApiError {
            status: 400,
            code: "bad_id".into(),
            message: format!("invalid id {id:?}"),
        })
    }
}

/// Percent-encode for a header value (UTF-8 names such as "Vår").
pub fn uri_encode(s: &str) -> String {
    s.bytes()
        .map(|b| {
            if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) {
                (b as char).to_string()
            } else {
                format!("%{b:02X}")
            }
        })
        .collect()
}

impl<'a, T: Transport> Client<'a, T> {
    pub fn new(server: &str, transport: &'a T) -> Self {
        Client {
            server: server.trim().trim_end_matches('/').to_string(),
            transport,
        }
    }

    fn call(
        &self,
        method: &'static str,
        path: &str,
        bearer: Option<&str>,
        body: Option<Vec<u8>>,
        content_type: Option<&'static str>,
        headers: Vec<(String, String)>,
    ) -> Result<Vec<u8>, ApiError> {
        let res = self
            .transport
            .send(Request {
                method,
                url: format!("{}{path}", self.server),
                bearer: bearer.map(str::to_string),
                headers,
                body: body.unwrap_or_default(),
                content_type,
            })
            .map_err(|m| ApiError {
                status: 0,
                code: "network".into(),
                message: m,
            })?;
        if (200..300).contains(&res.status) {
            return Ok(res.body);
        }
        #[derive(Deserialize)]
        struct E {
            #[serde(default)]
            error: String,
            #[serde(default)]
            message: String,
        }
        let e: Option<E> = serde_json::from_slice(&res.body).ok();
        Err(ApiError {
            status: res.status,
            code: e.as_ref().map(|e| e.error.clone()).unwrap_or_default(),
            message: e
                .map(|e| e.message)
                .filter(|m| !m.is_empty())
                .unwrap_or_else(|| format!("server answered {}", res.status)),
        })
    }

    fn json<R: DeserializeOwned>(
        &self,
        method: &'static str,
        path: &str,
        bearer: Option<&str>,
        body: Option<serde_json::Value>,
    ) -> Result<R, ApiError> {
        let b = body.map(|v| serde_json::to_vec(&v).expect("json"));
        let ct = b.as_ref().map(|_| "application/json");
        let out = self.call(method, path, bearer, b, ct, Vec::new())?;
        serde_json::from_slice(&out).map_err(|e| ApiError {
            status: 502,
            code: "bad_response".into(),
            message: format!("unexpected answer from the server: {e}"),
        })
    }

    /// COND-04: register a conductor.
    pub fn register(
        &self,
        registration_code: &str,
        name: &str,
        email: &str,
        public_key: &str,
    ) -> Result<Registered, ApiError> {
        self.json(
            "POST",
            "/v1/conductors",
            None,
            Some(serde_json::json!({
                "registration_code": registration_code,
                "name": name,
                "email": email,
                "public_key": public_key,
            })),
        )
    }

    /// COND-09: record a bought conductor plan for `email`. Store receipts
    /// are not verified yet: `receipt` "simulated" works for the emails the
    /// operator allows.
    pub fn purchase(&self, email: &str, receipt: &str) -> Result<Plan, ApiError> {
        self.json(
            "POST",
            "/v1/purchases",
            None,
            Some(serde_json::json!({
                "email": email,
                "product": "conductor_year",
                "receipt": receipt,
            })),
        )
    }

    /// COND-09: the calling conductor's plan (`plan` is `None` when it
    /// connected with the operator's registration code).
    pub fn my_plan(&self, key: &str) -> Result<MyPlan, ApiError> {
        self.json("GET", "/v1/plan", Some(key), None)
    }

    /// COND-15: a fresh Stripe Checkout Session URL (Managed Payments) for
    /// `period` ("monthly" or "yearly") and `email`, made for the conductor
    /// with `key`. Short lived: ask again for every purchase. 503
    /// `not_configured` until the operator has set up Stripe.
    pub fn checkout(&self, key: &str, period: &str, email: &str) -> Result<String, ApiError> {
        let c: Checkout = self.json(
            "POST",
            "/v1/checkout",
            Some(key),
            Some(serde_json::json!({ "plan": period, "email": email })),
        )?;
        Ok(c.url)
    }

    /// COND-17: cancel the conductor's subscription. `choice` "offer" keeps
    /// it with 25% of the payment back (once, inside the 30-day grace);
    /// "cancel" ends it now with a refund inside the grace, else at the
    /// period end. 409 `offer_unavailable`, 404 `no_subscription`.
    pub fn cancel(&self, key: &str, choice: &str) -> Result<serde_json::Value, ApiError> {
        self.json(
            "POST",
            "/v1/cancel",
            Some(key),
            Some(serde_json::json!({ "choice": choice })),
        )
    }

    /// COND-15: a Stripe customer portal URL for the conductor's
    /// subscription. 404 `no_subscription` when there is none.
    pub fn billing_portal(&self, key: &str) -> Result<String, ApiError> {
        let c: Checkout = self.json("POST", "/v1/billing-portal", Some(key), None)?;
        Ok(c.url)
    }

    /// COND-16: mail a sign-in link and a 6-digit code to `email`, bound to
    /// this Mac's signing key. The answer is the same for every address.
    pub fn auth_start(
        &self,
        email: &str,
        device_pubkey: &str,
        device_name: &str,
        lang: &str,
    ) -> Result<(), ApiError> {
        self.call(
            "POST",
            "/v1/auth/start",
            None,
            Some(
                serde_json::to_vec(&serde_json::json!({
                    "email": email.trim(),
                    "device_pubkey": device_pubkey,
                    "device_name": device_name,
                    "lang": lang,
                }))
                .expect("json"),
            ),
            Some("application/json"),
            Vec::new(),
        )
        .map(|_| ())
    }

    /// COND-16: finish signing in with the link's token, or with `email`
    /// and the 6-digit code (`token` empty).
    pub fn auth_finish(
        &self,
        token: &str,
        email: &str,
        code: &str,
        device_pubkey: &str,
        device_name: &str,
    ) -> Result<SignedIn, ApiError> {
        let body = if token.is_empty() {
            serde_json::json!({ "email": email.trim(), "code": code.trim(), "device_pubkey": device_pubkey, "device_name": device_name })
        } else {
            serde_json::json!({ "token": token, "device_pubkey": device_pubkey, "device_name": device_name })
        };
        self.json("POST", "/v1/auth/finish", None, Some(body))
    }

    /// COND-16: sign this Mac out (its key stops working).
    pub fn sign_out(&self, key: &str) -> Result<(), ApiError> {
        self.call(
            "POST",
            "/v1/auth/sign-out",
            Some(key),
            None,
            None,
            Vec::new(),
        )
        .map(|_| ())
    }

    /// COND-16: the signed-in Macs of the account.
    pub fn devices(&self, key: &str) -> Result<Vec<Device>, ApiError> {
        self.json("GET", "/v1/devices", Some(key), None)
    }

    /// COND-16: sign another Mac out (owner: any; score admin: their own).
    pub fn revoke_device(&self, key: &str, device: &str) -> Result<(), ApiError> {
        need_id(device)?;
        self.call(
            "DELETE",
            &format!("/v1/devices/{device}"),
            Some(key),
            None,
            None,
            Vec::new(),
        )
        .map(|_| ())
    }

    /// COND-16: seats and score admins of the account.
    pub fn seats(&self, key: &str) -> Result<Seats, ApiError> {
        self.json("GET", "/v1/admins", Some(key), None)
    }

    /// COND-16: the owner adds a score admin (409 `seats_full`).
    pub fn add_admin(&self, key: &str, email: &str) -> Result<Seats, ApiError> {
        self.json(
            "POST",
            "/v1/admins",
            Some(key),
            Some(serde_json::json!({ "email": email.trim() })),
        )
    }

    /// COND-16: the owner removes a score admin; their Macs are signed out.
    pub fn remove_admin(&self, key: &str, email: &str) -> Result<Seats, ApiError> {
        self.json(
            "DELETE",
            &format!("/v1/admins/{}", uri_encode(email.trim())),
            Some(key),
            None,
        )
    }

    /// COND-16: the keys of the conductor's signed-in Macs, for a member
    /// (or the conductor) of `choir`.
    pub fn conductor_keys(&self, key: &str, choir: &str) -> Result<Vec<String>, ApiError> {
        need_id(choir)?;
        #[derive(Deserialize)]
        struct Keys {
            keys: Vec<String>,
        }
        let k: Keys = self.json("GET", &format!("/v1/choirs/{choir}/keys"), Some(key), None)?;
        Ok(k.keys)
    }

    pub fn create_choir(&self, key: &str, name: &str) -> Result<Choir, ApiError> {
        self.json(
            "POST",
            "/v1/choirs",
            Some(key),
            Some(serde_json::json!({ "name": name })),
        )
    }

    pub fn choirs(&self, key: &str) -> Result<Vec<Choir>, ApiError> {
        self.json("GET", "/v1/choirs", Some(key), None)
    }

    pub fn roster(&self, key: &str, choir: &str) -> Result<Roster, ApiError> {
        need_id(choir)?;
        self.json(
            "GET",
            &format!("/v1/choirs/{choir}/members"),
            Some(key),
            None,
        )
    }

    pub fn invite(&self, key: &str, choir: &str, inv: &NewInvite) -> Result<Invite, ApiError> {
        need_id(choir)?;
        self.json(
            "POST",
            &format!("/v1/choirs/{choir}/invites"),
            Some(key),
            Some(serde_json::to_value(inv).expect("json")),
        )
    }

    pub fn delete_invite(&self, key: &str, choir: &str, invite: &str) -> Result<(), ApiError> {
        need_id(choir)?;
        need_id(invite)?;
        self.json::<serde_json::Value>(
            "DELETE",
            &format!("/v1/choirs/{choir}/invites/{invite}"),
            Some(key),
            None,
        )
        .map(|_| ())
    }

    /// COND-08: revoke a member's device key.
    /// COND-13: delete a choir with its members, invites and sets.
    pub fn delete_choir(&self, key: &str, choir: &str) -> Result<(), ApiError> {
        need_id(choir)?;
        self.json::<serde_json::Value>("DELETE", &format!("/v1/choirs/{choir}"), Some(key), None)
            .map(|_| ())
    }

    pub fn revoke(&self, key: &str, choir: &str, member: &str) -> Result<(), ApiError> {
        need_id(choir)?;
        need_id(member)?;
        self.json::<serde_json::Value>(
            "DELETE",
            &format!("/v1/choirs/{choir}/members/{member}"),
            Some(key),
            None,
        )
        .map(|_| ())
    }

    /// COND-05: redeem an invite with its token and the second factor.
    pub fn join(
        &self,
        invite: &str,
        token: &str,
        secret: &str,
        device_name: &str,
    ) -> Result<Joined, ApiError> {
        need_id(invite)?;
        self.json(
            "POST",
            "/v1/join",
            None,
            Some(serde_json::json!({
                "invite_id": invite,
                "token": token,
                "secret": secret.trim(),
                "device_name": device_name,
            })),
        )
    }

    /// COND-05: join with the invitation code instead of the link.
    pub fn redeem(&self, code: &str, secret: &str, device_name: &str) -> Result<Joined, ApiError> {
        self.json(
            "POST",
            "/v1/redeem",
            None,
            Some(serde_json::json!({
                "code": code.trim(),
                "secret": secret.trim(),
                "device_name": device_name,
            })),
        )
    }

    /// COND-10: seconds per rehearsal code for `choir` (30, 60 or 180).
    pub fn set_code_step(&self, key: &str, choir: &str, step: u64) -> Result<(), ApiError> {
        need_id(choir)?;
        self.json::<serde_json::Value>(
            "PUT",
            &format!("/v1/choirs/{choir}/settings"),
            Some(key),
            Some(serde_json::json!({ "code_step": step })),
        )
        .map(|_| ())
    }

    /// COND-19: a new rehearsal secret for `choir` (the old one leaked).
    pub fn new_rehearsal_secret(&self, key: &str, choir: &str) -> Result<String, ApiError> {
        need_id(choir)?;
        #[derive(Deserialize)]
        struct R {
            rehearsal_secret: String,
        }
        let r: R = self.json(
            "POST",
            &format!("/v1/choirs/{choir}/rehearsal-secret"),
            Some(key),
            None,
        )?;
        Ok(r.rehearsal_secret)
    }

    /// COND-19: swap this device's signing key for `public` (the old one
    /// leaked); `signature` is [`crate::sign::ConductorKey::sign_rotation`].
    /// Returns the account's device keys afterwards.
    pub fn rotate_device_key(
        &self,
        key: &str,
        public: &str,
        signature: &str,
    ) -> Result<Vec<String>, ApiError> {
        #[derive(Deserialize)]
        struct R {
            keys: Vec<String>,
        }
        let r: R = self.json(
            "POST",
            "/v1/devices/key",
            Some(key),
            Some(serde_json::json!({ "public_key": public, "signature": signature })),
        )?;
        Ok(r.keys)
    }

    /// COND-11: join with the room's QR pass and the singer's own name.
    pub fn pass_join(
        &self,
        pass: &str,
        name: &str,
        part: &str,
        device_name: &str,
    ) -> Result<Joined, ApiError> {
        self.json(
            "POST",
            "/v1/pass-join",
            None,
            Some(serde_json::json!({
                "pass": pass.trim(),
                "name": name.trim(),
                "part": part.trim(),
                "device_name": device_name,
            })),
        )
    }

    /// COND-06: publish a signed bundle as `version` of set `set`.
    pub fn publish(
        &self,
        key: &str,
        choir: &str,
        set: &str,
        name: &str,
        version: u64,
        bundle: Vec<u8>,
    ) -> Result<Published, ApiError> {
        need_id(choir)?;
        need_id(set)?;
        let out = self.call(
            "PUT",
            &format!("/v1/choirs/{choir}/sets/{set}"),
            Some(key),
            Some(bundle),
            Some("application/zip"),
            vec![
                ("X-Set-Name".into(), uri_encode(name)),
                ("X-Set-Version".into(), version.to_string()),
            ],
        )?;
        serde_json::from_slice(&out).map_err(|e| ApiError {
            status: 502,
            code: "bad_response".into(),
            message: e.to_string(),
        })
    }

    pub fn sets(&self, key: &str, choir: &str) -> Result<Vec<SetInfo>, ApiError> {
        need_id(choir)?;
        // COND-21: with deleted sets (tombstones) and signed changes.
        self.json(
            "GET",
            &format!("/v1/choirs/{choir}/sets?changes=1"),
            Some(key),
            None,
        )
    }

    /// COND-21: send the conductor's signed rename or delete of a set.
    pub fn change(&self, key: &str, c: &crate::sign::SetChange) -> Result<(), ApiError> {
        need_id(&c.choir)?;
        need_id(&c.set)?;
        let _: serde_json::Value = self.json(
            "POST",
            &format!("/v1/choirs/{}/sets/{}/change", c.choir, c.set),
            Some(key),
            Some(serde_json::to_value(c).map_err(|e| ApiError {
                status: 0,
                code: "json".into(),
                message: e.to_string(),
            })?),
        )?;
        Ok(())
    }

    /// COND-20: announce `version` of set `set`, shared peer to peer from
    /// device `endpoint`. Only the hash and size reach the server.
    #[allow(clippy::too_many_arguments)]
    pub fn announce(
        &self,
        key: &str,
        choir: &str,
        set: &str,
        name: &str,
        version: u64,
        blake3: &str,
        size: u64,
        endpoint: &str,
    ) -> Result<Announced, ApiError> {
        need_id(choir)?;
        need_id(set)?;
        self.json(
            "POST",
            &format!("/v1/choirs/{choir}/sets/{set}/announce"),
            Some(key),
            Some(serde_json::json!({
                "name": name, "version": version, "blake3": blake3,
                "size": size, "endpoint": endpoint,
            })),
        )
    }

    /// COND-20: this device (`endpoint`) has `blake3` of set `set` and
    /// serves it to the choir.
    pub fn have(
        &self,
        key: &str,
        choir: &str,
        set: &str,
        blake3: &str,
        endpoint: &str,
    ) -> Result<(), ApiError> {
        need_id(choir)?;
        need_id(set)?;
        self.json::<serde_json::Value>(
            "POST",
            &format!("/v1/choirs/{choir}/sets/{set}/have"),
            Some(key),
            Some(serde_json::json!({ "blake3": blake3, "endpoint": endpoint })),
        )
        .map(|_| ())
    }

    /// COND-20: no device that has set `set` could be reached; asks the
    /// server to wake them with a silent push (ids only). Returns how many
    /// devices were woken.
    pub fn want(&self, key: &str, choir: &str, set: &str, endpoint: &str) -> Result<u32, ApiError> {
        need_id(choir)?;
        need_id(set)?;
        let v: serde_json::Value = self.json(
            "POST",
            &format!("/v1/choirs/{choir}/sets/{set}/want"),
            Some(key),
            Some(serde_json::json!({ "endpoint": endpoint })),
        )?;
        Ok(v["woken"].as_u64().unwrap_or(0) as u32)
    }

    /// COND-20: registers this device's endpoint id with the choir, so the
    /// choir's other devices will serve it.
    pub fn endpoint(&self, key: &str, choir: &str, endpoint: &str) -> Result<(), ApiError> {
        need_id(choir)?;
        self.json::<serde_json::Value>(
            "POST",
            &format!("/v1/choirs/{choir}/endpoint"),
            Some(key),
            Some(serde_json::json!({ "endpoint": endpoint })),
        )
        .map(|_| ())
    }

    /// COND-20: the choir's devices and the hashes of its current sets.
    pub fn peers(&self, key: &str, choir: &str) -> Result<Peers, ApiError> {
        need_id(choir)?;
        self.json("GET", &format!("/v1/choirs/{choir}/peers"), Some(key), None)
    }

    /// COND-20: this device's push token (`platform` is "apns",
    /// "apns-sandbox" or "fcm"), so it can be woken to serve sets.
    pub fn push_token(
        &self,
        key: &str,
        choir: &str,
        endpoint: &str,
        platform: &str,
        token: &str,
    ) -> Result<(), ApiError> {
        need_id(choir)?;
        self.json::<serde_json::Value>(
            "POST",
            &format!("/v1/choirs/{choir}/push"),
            Some(key),
            Some(serde_json::json!({ "endpoint": endpoint, "platform": platform, "token": token })),
        )
        .map(|_| ())
    }

    pub fn download(&self, key: &str, choir: &str, set: &str) -> Result<Vec<u8>, ApiError> {
        need_id(choir)?;
        need_id(set)?;
        self.call(
            "GET",
            &format!("/v1/choirs/{choir}/sets/{set}"),
            Some(key),
            None,
            None,
            Vec::new(),
        )
    }

    pub fn delete_set(&self, key: &str, choir: &str, set: &str) -> Result<(), ApiError> {
        need_id(choir)?;
        need_id(set)?;
        self.json::<serde_json::Value>(
            "DELETE",
            &format!("/v1/choirs/{choir}/sets/{set}"),
            Some(key),
            None,
        )
        .map(|_| ())
    }
}

/// COND-16: a Mac signed in by email. `role` is "owner" or "admin" (a
/// score admin of `account_email`'s account).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SignedIn {
    pub conductor_id: String,
    pub key: String,
    #[serde(default)]
    pub device_id: String,
    pub email: String,
    #[serde(default)]
    pub account_email: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub role: String,
}

/// COND-16: one signed-in Mac of the account.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Device {
    pub device_id: String,
    pub name: String,
    pub email: String,
    #[serde(default, deserialize_with = "str_or_num")]
    pub created: String,
    #[serde(default, deserialize_with = "str_or_num")]
    pub last_seen: String,
    #[serde(default)]
    pub current: bool,
}

/// COND-16: a score admin.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Admin {
    pub email: String,
    #[serde(default, deserialize_with = "str_or_num")]
    pub added: String,
    #[serde(default)]
    pub devices: u64,
}

/// COND-16: seats of the account (`seats` `None` = no limit).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Seats {
    pub owner: String,
    pub role: String,
    pub seats: Option<u64>,
    pub used: u64,
    pub admins: Vec<Admin>,
}

/// COND-16: a sign-in link taken apart:
/// `conductorbird://signin?server=<url>&t=<token>` or `https://<server>/a#<token>`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SignInLink {
    pub server: String,
    pub token: String,
}

pub fn parse_signin_link(s: &str) -> Option<SignInLink> {
    let s: String = s.chars().filter(|c| !c.is_whitespace()).collect();
    let link = if let Some(q) = s.strip_prefix("conductorbird://signin?") {
        SignInLink {
            server: query_param(q, "server")?,
            token: query_param(q, "t")?,
        }
    } else {
        let (base, token) = s.split_once('#')?;
        SignInLink {
            server: base.strip_suffix("/a")?.to_string(),
            token: token.to_string(),
        }
    };
    let server_ok = link.server.starts_with("https://")
        || link.server.starts_with("http://localhost")
        || link.server.starts_with("http://127.0.0.1");
    let t = &link.token;
    let token_ok = (20..=100).contains(&t.len())
        && t.chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
    (server_ok && token_ok).then_some(link)
}

/// COND-09: a conductor plan. `expires` is Unix seconds, `None` = never.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Plan {
    pub plan: String,
    pub source: String,
    pub expires: Option<i64>,
}

/// COND-09: the plan of a connected conductor.
/// COND-14: `source` "trial"; COND-15: or "stripe", with `period`
/// monthly/yearly, `status` the Stripe subscription status,
/// `cancel_at_period_end`, `manage` (a Stripe customer exists, so the
/// billing portal works). `simulation`: the server accepts the test
/// purchase for this email.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MyPlan {
    pub email: Option<String>,
    pub plan: Option<String>,
    pub source: String,
    pub expires: Option<i64>,
    #[serde(default)]
    pub period: Option<String>,
    #[serde(default)]
    pub status: Option<String>,
    #[serde(default)]
    pub cancel_at_period_end: bool,
    #[serde(default)]
    pub manage: bool,
    /// COND-17: end of the 30-day grace after the first purchase (only
    /// while it runs), and whether the one-time 25% offer is open.
    #[serde(default)]
    pub grace_until: Option<i64>,
    #[serde(default)]
    pub offer: bool,
    #[serde(default)]
    pub simulation: bool,
    /// COND-16: who is signed in on this Mac, and "owner" or "admin".
    #[serde(default)]
    pub signed_in_as: Option<String>,
    #[serde(default)]
    pub role: Option<String>,
}

#[derive(Deserialize)]
struct Checkout {
    url: String,
}

/// An invite link taken apart: `https://<server>/j/<invite>#<token>` or
/// `choirbird://join?server=<url>&invite=<id>&token=<token>`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct InviteLink {
    pub server: String,
    pub invite: String,
    pub token: String,
}

fn query_param(q: &str, key: &str) -> Option<String> {
    q.split('&').find_map(|kv| {
        let (k, v) = kv.split_once('=')?;
        (k == key).then(|| percent_decode(v))
    })
}

fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            if let Some(v) = std::str::from_utf8(&b[i + 1..i + 3])
                .ok()
                .and_then(|h| u8::from_str_radix(h, 16).ok())
            {
                out.push(v);
                i += 3;
                continue;
            }
        }
        out.push(if b[i] == b'+' { b' ' } else { b[i] });
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Parse a pasted or opened invite link. Whitespace (mail programs wrap
/// lines) is removed.
/// The ChoirBird clearinghouse. Invitation codes are redeemed here; a
/// conductor can still use another server (then members use the link).
pub const DEFAULT_SERVER: &str = "https://choirbird-clearinghouse.hans-hard.workers.dev";

/// An invitation code as typed ("kq7m 2xpa"), canonical ("KQ7M2XPA"), or
/// `None` if it cannot be one (8 letters and digits).
pub fn parse_invite_code(s: &str) -> Option<String> {
    let c: String = s
        .chars()
        .filter(|c| !c.is_whitespace() && *c != '-')
        .collect::<String>()
        .to_ascii_uppercase();
    (c.len() == 8 && c.chars().all(|c| c.is_ascii_alphanumeric())).then_some(c)
}

pub fn parse_invite_link(s: &str) -> Option<InviteLink> {
    let s: String = s.chars().filter(|c| !c.is_whitespace()).collect();
    let s = s.trim_matches(|c| c == '<' || c == '>');
    let link = if let Some(q) = s.strip_prefix("choirbird://join?") {
        InviteLink {
            server: query_param(q, "server")?,
            invite: query_param(q, "invite")?,
            token: query_param(q, "token")?,
        }
    } else {
        let (base, token) = s.split_once('#')?;
        let (server, invite) = base.rsplit_once("/j/")?;
        InviteLink {
            server: server.to_string(),
            invite: invite.trim_end_matches('/').to_string(),
            token: token.to_string(),
        }
    };
    let server_ok = link.server.starts_with("https://")
        || link.server.starts_with("http://localhost")
        || link.server.starts_with("http://127.0.0.1");
    (server_ok && valid_id(&link.invite) && !link.token.is_empty() && link.token.len() <= 128)
        .then_some(link)
}

/// COND-11: a room QR code taken apart: `https://<server>/p#<pass>` or
/// `choirbird://pass?server=<url>&pass=<pass>`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PassLink {
    pub server: String,
    pub pass: String,
}

/// COND-11: the URL the QR code holds (a phone camera opens the pass page,
/// which opens ChoirBird). The pass stays in the fragment.
pub fn pass_url(server: &str, pass: &str) -> String {
    format!("{}/p#{pass}", server.trim_end_matches('/'))
}

pub fn parse_pass_link(s: &str) -> Option<PassLink> {
    let s: String = s.chars().filter(|c| !c.is_whitespace()).collect();
    let link = if let Some(q) = s.strip_prefix("choirbird://pass?") {
        PassLink {
            server: query_param(q, "server")?,
            pass: query_param(q, "pass")?,
        }
    } else {
        let (base, pass) = s.split_once('#')?;
        PassLink {
            server: base.strip_suffix("/p")?.to_string(),
            pass: pass.to_string(),
        }
    };
    let server_ok = link.server.starts_with("https://")
        || link.server.starts_with("http://localhost")
        || link.server.starts_with("http://127.0.0.1");
    let p = &link.pass;
    let pass_ok = p.starts_with("v1.")
        && p.len() <= 300
        && p.split('.').count() == 4
        && p.chars()
            .all(|c| c.is_ascii_alphanumeric() || "._-".contains(c));
    (server_ok && pass_ok).then_some(link)
}

/// App Store and Google Play pages of ChoirBird, for people who do not
/// have it yet.
pub const APP_STORE_URL: &str = "https://apps.apple.com/app/id6838501075";
pub const PLAY_URL: &str = "https://play.google.com/store/apps/details?id=se.nikielhard.choirbird";

/// The invite email: how to get ChoirBird, the invitation code to type,
/// and the link as a second way. Never the password.
#[allow(clippy::too_many_arguments)]
pub fn invite_email(
    choir: &str,
    conductor: &str,
    member: &str,
    link: &str,
    code: &str,
    method: &str,
    swedish: bool,
) -> (String, String) {
    if swedish {
        let how = if method == "code" {
            "ChoirBird frågar sedan efter repetitionskoden. Den visas på min skärm när vi repeterar."
        } else {
            "ChoirBird frågar sedan efter ett lösenord. Det får du av mig på annat sätt."
        };
        (
            format!("Välkommen till {choir} i ChoirBird"),
            format!(
                "Hej {member}!\n\nJag lägger ut noter, repetitionsanteckningar och instruktioner för {choir} i ChoirBird.\n\n1. Installera ChoirBird (gratis), om du inte har den:\n   iPhone, iPad, Mac: {APP_STORE_URL}\n   Android: {PLAY_URL}\n2. Öppna ChoirBird, tryck på \"Kör\" överst och skriv inbjudningskoden:\n\n   {code}\n\n{how}\n\nDu kan också klistra in den här länken i stället för koden:\n{link}\n\nKoden gäller i 14 dagar och fungerar en gång.\n\nHälsningar\n{conductor}\n"
            ),
        )
    } else {
        let how = if method == "code" {
            "ChoirBird then asks for the rehearsal code. It is shown on my screen at rehearsal."
        } else {
            "ChoirBird then asks for a password. I will give it to you separately."
        };
        (
            format!("Welcome to {choir} in ChoirBird"),
            format!(
                "Hi {member},\n\nI share scores, rehearsal notes and instructions for {choir} in ChoirBird.\n\n1. Install ChoirBird (free), if you do not have it:\n   iPhone, iPad, Mac: {APP_STORE_URL}\n   Android: {PLAY_URL}\n2. Open ChoirBird, tap \"Choir\" at the top and type the invitation code:\n\n   {code}\n\n{how}\n\nYou can also paste this link instead of the code:\n{link}\n\nThe code works once, for 14 days.\n\nBest wishes,\n{conductor}\n"
            ),
        )
    }
}

/// COND-15: a URL the app may open in the browser for plans: an https page
/// on Stripe Checkout, the Stripe customer portal or Link (Managed
/// Payments), nothing else.
pub fn is_checkout_url(url: &str) -> bool {
    let Some(rest) = url.strip_prefix("https://") else {
        return false;
    };
    if url.len() > 4000 || url.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return false;
    }
    let host = rest.split(['/', '?', '#']).next().unwrap_or("");
    if host.contains('@') || host.contains(':') {
        return false;
    }
    matches!(
        host,
        "checkout.stripe.com" | "billing.stripe.com" | "link.com" | "app.link.com"
    )
}

/// `mailto:` URL for the invite email.
pub fn mailto(to: &str, subject: &str, body: &str) -> String {
    format!(
        "mailto:{}?subject={}&body={}",
        uri_encode(to).replace("%40", "@"),
        uri_encode(subject),
        uri_encode(body)
    )
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::cell::RefCell;

    /// Replays canned answers and records requests.
    pub struct Fake {
        pub answers: RefCell<Vec<Result<Response, String>>>,
        pub sent: RefCell<Vec<Request>>,
    }
    impl Fake {
        pub fn new(answers: Vec<Result<Response, String>>) -> Fake {
            Fake {
                answers: RefCell::new(answers.into_iter().rev().collect()),
                sent: RefCell::new(Vec::new()),
            }
        }
    }
    impl Transport for Fake {
        fn send(&self, req: Request) -> Result<Response, String> {
            self.sent.borrow_mut().push(req);
            self.answers.borrow_mut().pop().expect("an answer")
        }
    }
    pub fn ok(json: &str) -> Result<Response, String> {
        Ok(Response {
            status: 200,
            body: json.as_bytes().to_vec(),
        })
    }

    #[test]
    fn cond_05_invite_links_parse_from_https_and_the_app_scheme() {
        let l = parse_invite_link("https://ch.example.workers.dev/j/inv_1#tok-123").unwrap();
        assert_eq!(
            l,
            InviteLink {
                server: "https://ch.example.workers.dev".into(),
                invite: "inv_1".into(),
                token: "tok-123".into()
            }
        );
        // A mail program wrapped it and added angle brackets.
        let w = parse_invite_link("<https://ch.example.workers.dev/j/\n inv_1#tok-123>").unwrap();
        assert_eq!(w, l);
        let s = parse_invite_link(
            "choirbird://join?server=https%3A%2F%2Fch.example.workers.dev&invite=inv_1&token=tok-123",
        )
        .unwrap();
        assert_eq!(s, l);
        for bad in [
            "",
            "https://x/j/inv_1",
            "http://evil.example/j/inv_1#t",
            "https://x/j/../etc#t",
            "choirbird://join?invite=a&token=b",
            "ftp://x/j/a#b",
        ] {
            assert!(parse_invite_link(bad).is_none(), "{bad}");
        }
        assert!(parse_invite_link("http://localhost:8787/j/a#b").is_some());
    }

    #[test]
    fn cond_16_client_sign_in_calls_and_signin_links() {
        let f = Fake::new(vec![
            ok(r#"{"ok":true,"expires_in":900}"#),
            ok(
                r#"{"conductor_id":"c1","key":"K","device_id":"d1","email":"a@x.se","account_email":"a@x.se","name":"A","role":"owner"}"#,
            ),
            ok(
                r#"[{"device_id":"d1","name":"MacBook","email":"a@x.se","created":1,"last_seen":null,"current":true}]"#,
            ),
            ok(
                r#"{"owner":"a@x.se","role":"owner","seats":3,"used":2,"admins":[{"email":"b@x.se","added":5,"devices":0}]}"#,
            ),
            ok(r#"{"owner":"a@x.se","role":"owner","seats":null,"used":1,"admins":[]}"#),
            ok(r#"{"ok":true}"#),
            ok(r#"{"ok":true}"#),
        ]);
        let c = Client::new("https://h.example", &f);
        c.auth_start(" a@x.se ", "PK", "MacBook", "sv").unwrap();
        let s = c
            .auth_finish("", "a@x.se", " 123456 ", "PK", "MacBook")
            .unwrap();
        assert_eq!((s.device_id.as_str(), s.role.as_str()), ("d1", "owner"));
        let d = c.devices("K").unwrap();
        assert!(d[0].current && d[0].last_seen.is_empty());
        assert_eq!(
            c.add_admin("K", "b@x.se").unwrap().admins[0].email,
            "b@x.se"
        );
        assert_eq!(c.remove_admin("K", "b+1@x.se").unwrap().seats, None);
        c.revoke_device("K", "d1").unwrap();
        c.sign_out("K").unwrap();
        let sent = f.sent.borrow();
        let body = |i: usize| serde_json::from_slice::<serde_json::Value>(&sent[i].body).unwrap();
        assert_eq!(sent[0].url, "https://h.example/v1/auth/start");
        assert_eq!(body(0)["email"], "a@x.se");
        assert_eq!(body(0)["lang"], "sv");
        assert_eq!(body(1)["code"], "123456");
        assert!(body(1).get("token").is_none());
        assert_eq!(sent[4].url, "https://h.example/v1/admins/b%2B1%40x.se");
        assert_eq!(
            (sent[5].method, sent[5].url.as_str()),
            ("DELETE", "https://h.example/v1/devices/d1")
        );
        assert_eq!(sent[6].url, "https://h.example/v1/auth/sign-out");
        assert!(c.revoke_device("K", "../x").is_err());

        let t = "abcdefghijklmnopqrstuvwxyz_-0123456789AB";
        let l = parse_signin_link(&format!(
            "conductorbird://signin?server=https%3A%2F%2Fh.example&t={t}"
        ))
        .unwrap();
        assert_eq!(
            (l.server.as_str(), l.token.as_str()),
            ("https://h.example", t)
        );
        assert_eq!(
            parse_signin_link(&format!("https://h.example/a#{t}"))
                .unwrap()
                .server,
            "https://h.example"
        );
        for bad in [
            format!("conductorbird://signin?server=http%3A%2F%2Fevil.example&t={t}"),
            "conductorbird://signin?server=https%3A%2F%2Fh.example&t=short".to_string(),
            format!("conductorbird://signin?server=https%3A%2F%2Fh.example&t={t}%3Cx"),
            "https://h.example/a#short".to_string(),
        ] {
            assert!(parse_signin_link(&bad).is_none(), "{bad}");
        }
    }

    #[test]
    fn cond_04_client_sends_the_contract_and_maps_errors() {
        let f = Fake::new(vec![
            ok(r#"{"conductor_id":"c1","key":"K"}"#),
            ok(r#"{"choir_id":"ch1","name":"Kör","rehearsal_secret":"ABC"}"#),
            Ok(Response {
                status: 403,
                body: br#"{"error":"forbidden","message":"not your choir"}"#.to_vec(),
            }),
            Ok(Response {
                status: 500,
                body: b"oops".to_vec(),
            }),
            Err("offline".into()),
            ok("not json"),
        ]);
        let c = Client::new("https://h.example/", &f);
        assert_eq!(c.register("RC", "Hans", "h@x", "PK").unwrap().key, "K");
        assert_eq!(c.create_choir("K", "Kör").unwrap().choir_id, "ch1");
        let e = c.roster("K", "other").unwrap_err();
        assert_eq!((e.status, e.code.as_str()), (403, "forbidden"));
        assert_eq!(e.to_string(), "not your choir (403)");
        assert_eq!(c.choirs("K").unwrap_err().message, "server answered 500");
        let e = c.choirs("K").unwrap_err();
        assert_eq!(e.status, 0);
        assert!(e.to_string().contains("no connection"));
        assert_eq!(c.choirs("K").unwrap_err().code, "bad_response");
        let sent = f.sent.borrow();
        assert_eq!(sent[0].url, "https://h.example/v1/conductors");
        assert_eq!(sent[0].bearer, None);
        let body: serde_json::Value = serde_json::from_slice(&sent[0].body).unwrap();
        assert_eq!(body["public_key"], "PK");
        assert_eq!(sent[1].bearer.as_deref(), Some("K"));
        assert_eq!(sent[2].url, "https://h.example/v1/choirs/other/members");
        // Bad ids never leave the client.
        assert_eq!(c.roster("K", "../x").unwrap_err().code, "bad_id");
    }

    #[test]
    fn cond_11_pass_links_round_trip_and_bad_ones_are_refused() {
        let p = "v1.ch1.1800000000.c2lnbmF0dXJl";
        let url = pass_url("https://h.example/", p);
        assert_eq!(url, "https://h.example/p#v1.ch1.1800000000.c2lnbmF0dXJl");
        let want = Some(PassLink {
            server: "https://h.example".into(),
            pass: p.into(),
        });
        assert_eq!(parse_pass_link(&url), want);
        assert_eq!(
            parse_pass_link("choirbird://pass?server=https%3A%2F%2Fh.example&pass=v1.ch1.1800000000.c2lnbmF0dXJl"),
            want
        );
        assert_eq!(parse_pass_link("http://evil.example/p#v1.a.1.b"), None);
        assert_eq!(parse_pass_link("https://h.example/p#v1.a.1"), None);
        assert_eq!(parse_pass_link("https://h.example/j/abc#tok"), None);
    }

    #[test]
    fn cond_10_cond_11_step_and_pass_join_send_the_contract() {
        let f = Fake::new(vec![
            ok(r#"{"choir_id":"ch1","code_step":180}"#),
            ok(
                r#"{"choir_id":"ch1","choir_name":"K","conductor_name":"Q","conductor_key":"PK","member_id":"m1","name":"Cecilia","part":"Alt","device_key":"D"}"#,
            ),
        ]);
        let c = Client::new("https://h.example", &f);
        c.set_code_step("K", "ch1", 180).unwrap();
        let j = c
            .pass_join(" v1.ch1.1.s ", " Cecilia ", "Alt", "iPhone")
            .unwrap();
        assert_eq!((j.name.as_str(), j.device_key.as_str()), ("Cecilia", "D"));
        let sent = f.sent.borrow();
        assert_eq!(sent[0].url, "https://h.example/v1/choirs/ch1/settings");
        assert_eq!(sent[0].bearer.as_deref(), Some("K"));
        let b: serde_json::Value = serde_json::from_slice(&sent[0].body).unwrap();
        assert_eq!(b["code_step"], 180);
        assert_eq!(sent[1].url, "https://h.example/v1/pass-join");
        assert_eq!(sent[1].bearer, None);
        let b: serde_json::Value = serde_json::from_slice(&sent[1].body).unwrap();
        assert_eq!(
            (b["pass"].as_str(), b["name"].as_str()),
            (Some("v1.ch1.1.s"), Some("Cecilia"))
        );
    }

    #[test]
    fn cond_09_my_plan_is_read_with_the_key() {
        let f = Fake::new(vec![
            ok(r#"{"email":"a@x","plan":"conductor","source":"simulated","expires":1800000000}"#),
            ok(r#"{"email":"b@x","plan":null,"source":"code","expires":null}"#),
        ]);
        let c = Client::new("https://h.example", &f);
        let p = c.my_plan("K").unwrap();
        assert_eq!(
            (p.plan.as_deref(), p.expires),
            (Some("conductor"), Some(1_800_000_000))
        );
        assert_eq!(c.my_plan("K").unwrap().plan, None);
        let sent = f.sent.borrow();
        assert_eq!(sent[0].url, "https://h.example/v1/plan");
        assert_eq!(sent[0].bearer.as_deref(), Some("K"));
    }

    #[test]
    fn cond_15_checkout_and_portal_post_with_the_key_and_plan_has_the_subscription() {
        let f = Fake::new(vec![
            ok(r#"{"url":"https://checkout.stripe.com/c/pay/cs_test_a1"}"#),
            Ok(Response {
                status: 503,
                body: br#"{"error":"not_configured","message":"Subscriptions are not set up on this server yet."}"#.to_vec(),
            }),
            ok(r#"{"email":"a@x","plan":"conductor","source":"stripe","expires":1800000000,"period":"yearly","status":"active","cancel_at_period_end":true,"manage":true,"simulation":false}"#),
            ok(r#"{"url":"https://billing.stripe.com/p/session/test_1"}"#),
        ]);
        let c = Client::new("https://h.example", &f);
        let u = c.checkout("K", "yearly", "a+b@x.se").unwrap();
        assert!(is_checkout_url(&u));
        assert_eq!(
            c.checkout("K", "monthly", "a@x").unwrap_err().code,
            "not_configured"
        );
        let p = c.my_plan("K").unwrap();
        assert_eq!(
            (
                p.period.as_deref(),
                p.status.as_deref(),
                p.cancel_at_period_end,
                p.manage,
                p.simulation
            ),
            (Some("yearly"), Some("active"), true, true, false)
        );
        assert!(is_checkout_url(&c.billing_portal("K").unwrap()));
        let sent = f.sent.borrow();
        assert_eq!(
            (sent[0].method, sent[0].url.as_str()),
            ("POST", "https://h.example/v1/checkout")
        );
        assert_eq!(sent[0].bearer.as_deref(), Some("K"));
        let body: serde_json::Value = serde_json::from_slice(&sent[0].body).unwrap();
        assert_eq!(
            body,
            serde_json::json!({ "plan": "yearly", "email": "a+b@x.se" })
        );
        assert_eq!(
            (sent[3].method, sent[3].url.as_str()),
            ("POST", "https://h.example/v1/billing-portal")
        );
        assert_eq!(sent[3].bearer.as_deref(), Some("K"));
    }

    #[test]
    fn cond_15_only_stripe_and_link_pages_may_be_opened() {
        assert!(is_checkout_url("https://checkout.stripe.com/c/pay/cs_1#x"));
        assert!(is_checkout_url("https://billing.stripe.com/p/session/1"));
        assert!(is_checkout_url("https://link.com/"));
        assert!(!is_checkout_url("http://checkout.stripe.com/x"));
        assert!(!is_checkout_url(
            "https://checkout.stripe.com.evil.example/x"
        ));
        assert!(!is_checkout_url(
            "https://evil.example/?checkout.stripe.com/"
        ));
        assert!(!is_checkout_url("https://a@evil.example/.stripe.com/"));
        assert!(!is_checkout_url("https://dashboard.stripe.com/"));
        assert!(!is_checkout_url(
            "https://choirbird.lemonsqueezy.com/billing"
        ));
        assert!(!is_checkout_url("https://checkout.stripe.com/a b"));
    }

    #[test]
    fn cond_09_purchase_sends_the_contract_and_reads_the_plan() {
        let f = Fake::new(vec![
            ok(r#"{"plan":"conductor","source":"owner_free","expires":null}"#),
            ok(r#"{"plan":"conductor","source":"simulated","expires":1800000000}"#),
            Ok(Response {
                status: 402,
                body: br#"{"error":"purchase_unverified","message":"This purchase could not be verified."}"#.to_vec(),
            }),
        ]);
        let c = Client::new("https://h.example", &f);
        let p = c.purchase("hans.hard@gmail.com", "simulated").unwrap();
        assert_eq!((p.source.as_str(), p.expires), ("owner_free", None));
        assert_eq!(
            c.purchase("b@x", "simulated").unwrap().expires,
            Some(1_800_000_000)
        );
        assert_eq!(
            c.purchase("b@x", "simulated").unwrap_err().code,
            "purchase_unverified"
        );
        let sent = f.sent.borrow();
        assert_eq!(sent[0].url, "https://h.example/v1/purchases");
        assert_eq!(sent[0].bearer, None);
        let body: serde_json::Value = serde_json::from_slice(&sent[0].body).unwrap();
        assert_eq!(body["product"], "conductor_year");
        assert_eq!(body["receipt"], "simulated");
        // Connecting without a registration code sends an empty one.
        drop(sent);
        let g = Fake::new(vec![ok(r#"{"conductor_id":"c1","key":"K"}"#)]);
        Client::new("https://h.example", &g)
            .register("", "Hans", "h@x", "PK")
            .unwrap();
        let body: serde_json::Value = serde_json::from_slice(&g.sent.borrow()[0].body).unwrap();
        assert_eq!(body["registration_code"], "");
    }

    #[test]
    fn cond_20_want_and_push_token_send_ids_only() {
        let f = Fake::new(vec![ok(r#"{"woken":2}"#), ok(r#"{"ok":true}"#)]);
        let c = Client::new("https://h.example", &f);
        assert_eq!(c.want("D", "ch1", "s1", "e3").unwrap(), 2);
        c.push_token("D", "ch1", "e3", "apns", "abcd").unwrap();
        let sent = f.sent.borrow();
        assert_eq!(sent[0].url, "https://h.example/v1/choirs/ch1/sets/s1/want");
        let b: serde_json::Value = serde_json::from_slice(&sent[0].body).unwrap();
        assert_eq!(b, serde_json::json!({ "endpoint": "e3" }));
        assert_eq!(sent[1].url, "https://h.example/v1/choirs/ch1/push");
        let b: serde_json::Value = serde_json::from_slice(&sent[1].body).unwrap();
        assert_eq!(
            b,
            serde_json::json!({ "endpoint": "e3", "platform": "apns", "token": "abcd" })
        );
        assert!(c.want("D", "bad id!", "s1", "e").is_err());
        assert!(c.push_token("D", "bad id!", "e", "fcm", "t").is_err());
    }

    #[test]
    fn cond_20_announce_and_have_send_metadata_only() {
        let f = Fake::new(vec![
            ok(r#"{"set_id":"s1","version":3,"blake3":"bb","size":9}"#),
            ok(r#"{"ok":true}"#),
            ok(r#"[{"set_id":"s1","name":"V","version":3,"blake3":"bb","providers":["e1","e2"]}]"#),
        ]);
        let c = Client::new("https://h.example", &f);
        let a = c
            .announce("K", "ch1", "s1", "Vår", 3, "bb", 9, "e1")
            .unwrap();
        assert_eq!(a.blake3, "bb");
        c.have("D", "ch1", "s1", "bb", "e2").unwrap();
        let s = &c.sets("D", "ch1").unwrap()[0];
        assert_eq!(s.providers, vec!["e1", "e2"]);
        let sent = f.sent.borrow();
        assert_eq!(
            sent[0].url,
            "https://h.example/v1/choirs/ch1/sets/s1/announce"
        );
        let body: serde_json::Value = serde_json::from_slice(&sent[0].body).unwrap();
        assert_eq!(body["size"], 9);
        assert_eq!(body["endpoint"], "e1");
        assert_eq!(sent[0].content_type, Some("application/json"));
        assert_eq!(sent[1].url, "https://h.example/v1/choirs/ch1/sets/s1/have");
        assert!(c.have("D", "bad id!", "s1", "bb", "e2").is_err());
        assert!(c
            .announce("K", "ch1", "bad id!", "V", 1, "bb", 1, "e")
            .is_err());
    }

    #[test]
    fn cond_06_publish_sends_bytes_name_and_version() {
        let f = Fake::new(vec![
            ok(r#"{"set_id":"s1","version":2,"sha256":"ab","size":3}"#),
            ok(r#"[{"set_id":"s1","name":"Vår","version":2}]"#),
            Ok(Response {
                status: 200,
                body: vec![1, 2, 3],
            }),
            ok(r#"{"ok":true}"#),
        ]);
        let c = Client::new("https://h.example", &f);
        let p = c
            .publish("K", "ch1", "s1", "Vår konsert", 2, vec![1, 2, 3])
            .unwrap();
        assert_eq!(p.version, 2);
        assert_eq!(c.sets("D", "ch1").unwrap()[0].name, "Vår");
        assert_eq!(c.download("D", "ch1", "s1").unwrap(), vec![1, 2, 3]);
        c.delete_set("K", "ch1", "s1").unwrap();
        let sent = f.sent.borrow();
        assert_eq!(sent[0].method, "PUT");
        assert_eq!(sent[0].body, vec![1, 2, 3]);
        assert_eq!(sent[0].content_type, Some("application/zip"));
        assert!(sent[0]
            .headers
            .contains(&("X-Set-Name".into(), "V%C3%A5r%20konsert".into())));
        assert!(sent[0]
            .headers
            .contains(&("X-Set-Version".into(), "2".into())));
        assert_eq!(sent[3].method, "DELETE");
    }

    #[test]
    fn cond_08_join_invite_and_revoke_calls() {
        let f = Fake::new(vec![
            ok(
                r#"{"invite_id":"i1","token":"t","link":"https://h/j/i1#t","expires":"2026-12-14"}"#,
            ),
            ok(r#"{"members":[{"member_id":"m1","name":"Anna","part":"Alt 1"}],"invites":[]}"#),
            ok(r#"{"ok":true}"#),
            ok(r#"{"ok":true}"#),
            ok(
                r#"{"choir_id":"ch1","choir_name":"Kör","conductor_name":"Hans","conductor_key":"PK","member_id":"m1","name":"Anna","part":"Alt 1","device_key":"D"}"#,
            ),
        ]);
        let c = Client::new("https://h", &f);
        let inv = c
            .invite(
                "K",
                "ch1",
                &NewInvite {
                    name: "Anna".into(),
                    part: "Alt 1".into(),
                    email: "a@x".into(),
                    method: "password".into(),
                    password: Some("tre ord här".into()),
                },
            )
            .unwrap();
        assert_eq!(inv.invite_id, "i1");
        assert_eq!(c.roster("K", "ch1").unwrap().members[0].name, "Anna");
        c.revoke("K", "ch1", "m1").unwrap();
        c.delete_invite("K", "ch1", "i1").unwrap();
        let j = c.join("i1", "t", " 123456 ", "iPad").unwrap();
        assert_eq!(j.device_key, "D");
        let sent = f.sent.borrow();
        assert_eq!(sent[2].url, "https://h/v1/choirs/ch1/members/m1");
        let body: serde_json::Value = serde_json::from_slice(&sent[4].body).unwrap();
        assert_eq!(body["secret"], "123456");
        assert!(c.revoke("K", "ch1", "").is_err());
    }

    #[test]
    fn cond_05_invite_email_has_the_link_but_never_a_password() {
        for sv in [true, false] {
            for m in ["password", "code"] {
                let (subj, body) = invite_email(
                    "Kören",
                    "Hans",
                    "Anna",
                    "https://h/j/i#t",
                    "KQ7M-2XPA",
                    m,
                    sv,
                );
                assert!(subj.contains("Kören"));
                assert!(body.contains("KQ7M-2XPA"));
                assert!(body.contains(APP_STORE_URL) && body.contains(PLAY_URL));
                assert!(body.contains("https://h/j/i#t"));
                assert!(body.contains("Anna") && body.contains("Hans"));
            }
        }
        let url = mailto("anna@x.se", "Hej å", "a b\nc");
        assert_eq!(url, "mailto:anna@x.se?subject=Hej%20%C3%A5&body=a%20b%0Ac");
    }
}
