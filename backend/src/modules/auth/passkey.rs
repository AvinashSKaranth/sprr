//! WebAuthn / Passkey (FIDO2) registration and authentication (pure-Rust ES256/P-256).
use axum::{
    extract::{Extension, Path, State},
    http::{HeaderMap, StatusCode},
    response::IntoResponse,
    Json,
};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use chrono::Duration;
use ciborium::value::Value as Cbor;
use dbmr::DbValue;
use p256::ecdsa::{signature::Verifier, DerSignature, VerifyingKey};
use p256::Sec1Point;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

use super::{open_session, session_principal, session_response, tokens, AuthState};
use crate::authz::Principal;
use crate::util::{
    bad_request, ct_eq, get_i64, get_str, not_found, now, random_token, ts, unauthorized,
    ApiResult,
};

pub const PURPOSE_REG: &str = "webauthn_reg";
pub const PURPOSE_AUTH: &str = "webauthn_auth";

#[derive(Serialize, Deserialize)]
struct StoredPasskey {
    cred_id: String,
    x: String,
    y: String,
    sign_count: u32,
}

fn rp_info(base_url: &str) -> ApiResult<(String, String)> {
    let trimmed = base_url.trim().trim_end_matches('/');
    let (scheme, rest) = trimmed
        .split_once("://")
        .unwrap_or(("http", "localhost:5173"));
    let authority = rest.split('/').next().unwrap_or("localhost:5173");
    let rp_id = authority.split(':').next().unwrap_or("localhost").to_string();
    let origin = format!("{scheme}://{authority}");
    Ok((rp_id, origin))
}

fn b64url_decode(s: &str, label: &str) -> ApiResult<Vec<u8>> {
    URL_SAFE_NO_PAD
        .decode(s.trim_end_matches('='))
        .map_err(|_| bad_request(format!("Invalid base64url in {label}.")))
}

fn check_client_data(b64: &str, expected_type: &str, expected_challenge: &str, expected_origin: &str) -> ApiResult<Vec<u8>> {
    let raw = b64url_decode(b64, "clientDataJSON")?;
    let v: Value = serde_json::from_slice(&raw).map_err(|_| bad_request("Invalid clientDataJSON."))?;
    if v["type"].as_str() != Some(expected_type) {
        return Err(bad_request("Unexpected WebAuthn ceremony type."));
    }
    let ch = v["challenge"].as_str().unwrap_or_default();
    if !ct_eq(ch, expected_challenge) {
        return Err(bad_request("WebAuthn challenge mismatch."));
    }
    let origin = v["origin"].as_str().unwrap_or_default();
    if origin != expected_origin {
        return Err(bad_request(format!("WebAuthn origin mismatch: {origin}")));
    }
    Ok(raw)
}

fn cbor_bytes(map: &[(Cbor, Cbor)], key: i128) -> Option<Vec<u8>> {
    map.iter()
        .find(|(k, _)| matches!(k, Cbor::Integer(i) if i128::from(*i) == key))
        .and_then(|(_, v)| match v {
            Cbor::Bytes(b) => Some(b.clone()),
            _ => None,
        })
}

fn cbor_int(map: &[(Cbor, Cbor)], key: i128) -> Option<i128> {
    map.iter()
        .find(|(k, _)| matches!(k, Cbor::Integer(i) if i128::from(*i) == key))
        .and_then(|(_, v)| match v {
            Cbor::Integer(i) => Some(i128::from(*i)),
            _ => None,
        })
}

pub async fn list_passkeys(
    State(st): State<AuthState>,
    p: Option<Extension<Principal>>,
) -> ApiResult<impl IntoResponse> {
    let p = session_principal(p)?;
    let rows = st
        .db
        .query(
            "SELECT passkey_id, name, last_used_at, created_at FROM passkeys WHERE user_id = ? ORDER BY passkey_id DESC",
            &[DbValue::from(p.user_id)],
        )
        .await?;
    let data: Vec<_> = rows
        .iter()
        .map(|r| {
            json!({
                "passkey_id": get_i64(r, "passkey_id").unwrap_or_default(),
                "name": get_str(r, "name").unwrap_or_default(),
                "last_used_at": get_str(r, "last_used_at"),
                "created_at": get_str(r, "created_at"),
            })
        })
        .collect();
    Ok(Json(json!({ "data": data, "count": data.len() })))
}

pub async fn register_start(
    State(st): State<AuthState>,
    p: Option<Extension<Principal>>,
) -> ApiResult<impl IntoResponse> {
    let p = session_principal(p)?;
    if !p.email_verified {
        return Err(crate::util::forbidden("Verify your email address before registering a passkey."));
    }
    let (rp_id, _) = rp_info(&st.providers.public_base_url)?;
    let rows = st
        .db
        .query(
            "SELECT credential_id FROM passkeys WHERE user_id = ?",
            &[DbValue::from(p.user_id)],
        )
        .await?;
    let exclude: Vec<Value> = rows
        .iter()
        .filter_map(|r| get_str(r, "credential_id"))
        .map(|id| json!({ "type": "public-key", "id": id }))
        .collect();

    let challenge = random_token(32);
    let challenge_token = random_token(32);
    let user_id_b64 = URL_SAFE_NO_PAD.encode(p.user_id.to_be_bytes());

    tokens::issue(
        &st.db,
        PURPOSE_REG,
        Some(p.user_id),
        Some(&p.email),
        Some(json!({ "challenge": challenge })),
        Duration::minutes(5),
        &challenge_token,
    )
    .await?;

    Ok(Json(json!({
        "challenge_token": challenge_token,
        "publicKey": {
            "rp": { "name": "SPRR Workspace", "id": rp_id },
            "user": {
                "id": user_id_b64,
                "name": p.email,
                "displayName": p.email,
            },
            "challenge": challenge,
            "pubKeyCredParams": [{ "type": "public-key", "alg": -7 }],
            "timeout": 60000,
            "attestation": "none",
            "authenticatorSelection": {
                "residentKey": "preferred",
                "userVerification": "preferred",
            },
            "excludeCredentials": exclude,
        }
    })))
}

#[derive(Deserialize)]
pub struct RegisterCredentialResponse {
    #[serde(rename = "clientDataJSON")]
    pub client_data_json: String,
    #[serde(rename = "attestationObject")]
    pub attestation_object: String,
}

#[derive(Deserialize)]
pub struct RegisterCredential {
    pub id: String,
    pub response: RegisterCredentialResponse,
}

#[derive(Deserialize)]
pub struct RegisterFinishPayload {
    pub challenge_token: String,
    pub name: Option<String>,
    pub credential: RegisterCredential,
}

pub async fn register_finish(
    State(st): State<AuthState>,
    p: Option<Extension<Principal>>,
    Json(body): Json<RegisterFinishPayload>,
) -> ApiResult<impl IntoResponse> {
    let p = session_principal(p)?;
    let (rp_id, expected_origin) = rp_info(&st.providers.public_base_url)?;
    let tok_row = tokens::consume(&st.db, PURPOSE_REG, &body.challenge_token)
        .await?
        .ok_or_else(|| bad_request("Passkey registration challenge expired or invalid."))?;
    if get_i64(&tok_row, "user_id") != Some(p.user_id) {
        return Err(bad_request("Challenge does not belong to current user."));
    }
    let state_val: Value = get_str(&tok_row, "data")
        .and_then(|s| serde_json::from_str(&s).ok())
        .ok_or_else(|| bad_request("Missing registration challenge."))?;
    let expected_challenge = state_val["challenge"]
        .as_str()
        .ok_or_else(|| bad_request("Invalid registration challenge."))?;

    check_client_data(
        &body.credential.response.client_data_json,
        "webauthn.create",
        expected_challenge,
        &expected_origin,
    )?;

    let att_bytes = b64url_decode(&body.credential.response.attestation_object, "attestationObject")?;
    let att_cbor: Cbor = ciborium::de::from_reader(att_bytes.as_slice())
        .map_err(|_| bad_request("Invalid CBOR attestationObject."))?;
    let Cbor::Map(att_map) = att_cbor else {
        return Err(bad_request("attestationObject must be a CBOR map."));
    };
    let auth_data = att_map
        .iter()
        .find(|(k, _)| matches!(k, Cbor::Text(t) if t == "authData"))
        .and_then(|(_, v)| match v {
            Cbor::Bytes(b) => Some(b.as_slice()),
            _ => None,
        })
        .ok_or_else(|| bad_request("Missing authData in attestationObject."))?;

    if auth_data.len() < 55 {
        return Err(bad_request("authData too short."));
    }
    let expected_rp_hash = Sha256::digest(rp_id.as_bytes());
    if auth_data[0..32] != expected_rp_hash[..] {
        return Err(bad_request("RP ID hash mismatch."));
    }
    let flags = auth_data[32];
    if (flags & 0x01) == 0 || (flags & 0x40) == 0 {
        return Err(bad_request("Authenticator did not verify user presence or attested credential."));
    }
    let sign_count = u32::from_be_bytes([auth_data[33], auth_data[34], auth_data[35], auth_data[36]]);
    let cred_len = u16::from_be_bytes([auth_data[53], auth_data[54]]) as usize;
    if auth_data.len() < 55 + cred_len {
        return Err(bad_request("Invalid credential ID length in authData."));
    }
    let cred_id_bytes = &auth_data[55..55 + cred_len];
    let cred_id = URL_SAFE_NO_PAD.encode(cred_id_bytes);
    let cose_bytes = &auth_data[55 + cred_len..];
    let cose_cbor: Cbor =
        ciborium::de::from_reader(cose_bytes).map_err(|_| bad_request("Invalid COSE public key."))?;
    let Cbor::Map(cose_map) = cose_cbor else {
        return Err(bad_request("COSE key must be a map."));
    };
    if cbor_int(&cose_map, 1) != Some(2) || cbor_int(&cose_map, 3) != Some(-7) || cbor_int(&cose_map, -1) != Some(1) {
        return Err(bad_request("Only ES256 (P-256) passkeys are supported."));
    }
    let x = cbor_bytes(&cose_map, -2).filter(|b| b.len() == 32).ok_or_else(|| bad_request("Invalid P-256 X coordinate."))?;
    let y = cbor_bytes(&cose_map, -3).filter(|b| b.len() == 32).ok_or_else(|| bad_request("Invalid P-256 Y coordinate."))?;

    // Validate the EC point parses cleanly
    let mut sec1 = Vec::with_capacity(65);
    sec1.push(0x04);
    sec1.extend_from_slice(&x);
    sec1.extend_from_slice(&y);
    let point = Sec1Point::from_bytes(&sec1).map_err(|_| bad_request("Invalid P-256 point."))?;
    VerifyingKey::from_sec1_point(&point).map_err(|_| bad_request("Invalid P-256 verifying key."))?;

    let stored = StoredPasskey {
        cred_id: cred_id.clone(),
        x: URL_SAFE_NO_PAD.encode(&x),
        y: URL_SAFE_NO_PAD.encode(&y),
        sign_count,
    };
    let passkey_json = serde_json::to_string(&stored).map_err(|_| bad_request("Failed to serialize passkey."))?;
    let name = body
        .name
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("Chrome Passkey")
        .chars()
        .take(80)
        .collect::<String>();

    let rows = st
        .db
        .query(
            &format!(
                "INSERT INTO passkeys (user_id, credential_id, name, passkey_json, created_at) \
                 VALUES (?, ?, ?, ?, {}) RETURNING passkey_id, created_at",
                st.db.ts()
            ),
            &[
                DbValue::from(p.user_id),
                DbValue::from(cred_id),
                DbValue::from(name.as_str()),
                DbValue::from(passkey_json),
                DbValue::from(ts(now())),
            ],
        )
        .await?;
    let row = rows.first().ok_or_else(|| bad_request("Failed to store passkey."))?;
    Ok((
        StatusCode::CREATED,
        Json(json!({
            "passkey_id": get_i64(row, "passkey_id").unwrap_or_default(),
            "name": name,
            "created_at": get_str(row, "created_at"),
        })),
    ))
}

pub async fn delete_passkey(
    State(st): State<AuthState>,
    p: Option<Extension<Principal>>,
    Path(passkey_id): Path<i64>,
) -> ApiResult<impl IntoResponse> {
    let p = session_principal(p)?;
    let rows = st
        .db
        .query(
            "DELETE FROM passkeys WHERE passkey_id = ? AND user_id = ? RETURNING passkey_id",
            &[DbValue::from(passkey_id), DbValue::from(p.user_id)],
        )
        .await?;
    if rows.is_empty() {
        return Err(not_found("Passkey not found."));
    }
    Ok(Json(json!({ "message": "Passkey removed", "type": "success" })))
}

#[derive(Deserialize)]
pub struct MfaStartPayload {
    pub mfa_token: String,
}

pub async fn mfa_start(
    State(st): State<AuthState>,
    Json(body): Json<MfaStartPayload>,
) -> ApiResult<impl IntoResponse> {
    let mfa_row = tokens::peek(&st.db, tokens::MFA, body.mfa_token.trim())
        .await?
        .ok_or_else(|| unauthorized("MFA challenge invalid or expired. Sign in again."))?;
    let user_id = get_i64(&mfa_row, "user_id").ok_or_else(|| unauthorized("Invalid MFA challenge."))?;
    let (rp_id, _) = rp_info(&st.providers.public_base_url)?;

    let rows = st
        .db
        .query(
            "SELECT credential_id FROM passkeys WHERE user_id = ?",
            &[DbValue::from(user_id)],
        )
        .await?;
    let allow: Vec<Value> = rows
        .iter()
        .filter_map(|r| get_str(r, "credential_id"))
        .map(|id| json!({ "type": "public-key", "id": id }))
        .collect();
    if allow.is_empty() {
        return Err(bad_request("No passkeys registered for this account."));
    }

    let challenge = random_token(32);
    let challenge_token = random_token(32);
    tokens::issue(
        &st.db,
        PURPOSE_AUTH,
        Some(user_id),
        None,
        Some(json!({ "challenge": challenge })),
        Duration::minutes(5),
        &challenge_token,
    )
    .await?;

    Ok(Json(json!({
        "challenge_token": challenge_token,
        "publicKey": {
            "challenge": challenge,
            "timeout": 60000,
            "rpId": rp_id,
            "allowCredentials": allow,
            "userVerification": "preferred",
        }
    })))
}

#[derive(Deserialize)]
pub struct LoginCredentialResponse {
    #[serde(rename = "clientDataJSON")]
    pub client_data_json: String,
    #[serde(rename = "authenticatorData")]
    pub authenticator_data: String,
    pub signature: String,
}

#[derive(Deserialize)]
pub struct LoginCredential {
    pub id: String,
    pub response: LoginCredentialResponse,
}

#[derive(Deserialize)]
pub struct MfaFinishPayload {
    pub mfa_token: String,
    pub challenge_token: String,
    pub credential: LoginCredential,
}

pub async fn mfa_finish(
    State(st): State<AuthState>,
    headers: HeaderMap,
    Json(body): Json<MfaFinishPayload>,
) -> ApiResult<impl IntoResponse> {
    let (rp_id, expected_origin) = rp_info(&st.providers.public_base_url)?;
    let tok_row = tokens::consume(&st.db, PURPOSE_AUTH, &body.challenge_token)
        .await?
        .ok_or_else(|| bad_request("Passkey verification challenge expired or invalid."))?;
    let user_id = get_i64(&tok_row, "user_id").ok_or_else(|| bad_request("Invalid challenge user."))?;
    let state_val: Value = get_str(&tok_row, "data")
        .and_then(|s| serde_json::from_str(&s).ok())
        .ok_or_else(|| bad_request("Missing authentication challenge."))?;
    let expected_challenge = state_val["challenge"]
        .as_str()
        .ok_or_else(|| bad_request("Invalid authentication challenge."))?;

    let client_data_raw = check_client_data(
        &body.credential.response.client_data_json,
        "webauthn.get",
        expected_challenge,
        &expected_origin,
    )?;

    let auth_data = b64url_decode(&body.credential.response.authenticator_data, "authenticatorData")?;
    if auth_data.len() < 37 {
        return Err(bad_request("authenticatorData too short."));
    }
    let expected_rp_hash = Sha256::digest(rp_id.as_bytes());
    if auth_data[0..32] != expected_rp_hash[..] {
        return Err(bad_request("RP ID hash mismatch."));
    }
    if (auth_data[32] & 0x01) == 0 {
        return Err(bad_request("User presence not verified."));
    }
    let new_count = u32::from_be_bytes([auth_data[33], auth_data[34], auth_data[35], auth_data[36]]);

    let cred_id = body.credential.id.trim_end_matches('=');
    let rows = st
        .db
        .query(
            "SELECT passkey_id, passkey_json FROM passkeys WHERE user_id = ? AND credential_id = ?",
            &[DbValue::from(user_id), DbValue::from(cred_id)],
        )
        .await?;
    let row = rows.first().ok_or_else(|| bad_request("Unknown passkey credential."))?;
    let pk_id = get_i64(row, "passkey_id").unwrap_or_default();
    let mut stored: StoredPasskey = get_str(row, "passkey_json")
        .and_then(|s| serde_json::from_str(&s).ok())
        .ok_or_else(|| bad_request("Corrupt passkey record."))?;

    if stored.sign_count > 0 && new_count > 0 && new_count <= stored.sign_count {
        return Err(bad_request("Passkey sign counter did not advance (possible cloned credential)."));
    }

    let x = b64url_decode(&stored.x, "x")?;
    let y = b64url_decode(&stored.y, "y")?;
    let mut sec1 = Vec::with_capacity(65);
    sec1.push(0x04);
    sec1.extend_from_slice(&x);
    sec1.extend_from_slice(&y);
    let point = Sec1Point::from_bytes(&sec1).map_err(|_| bad_request("Invalid stored key."))?;
    let vk = VerifyingKey::from_sec1_point(&point).map_err(|_| bad_request("Invalid verifying key."))?;

    let sig_bytes = b64url_decode(&body.credential.response.signature, "signature")?;
    let sig = DerSignature::from_bytes(&sig_bytes).map_err(|_| bad_request("Invalid DER signature."))?;

    let client_hash = Sha256::digest(&client_data_raw);
    let mut signed_data = Vec::with_capacity(auth_data.len() + 32);
    signed_data.extend_from_slice(&auth_data);
    signed_data.extend_from_slice(&client_hash);

    vk.verify(&signed_data, &sig)
        .map_err(|_| bad_request("Passkey signature verification failed."))?;

    let mfa_row = tokens::consume(&st.db, tokens::MFA, body.mfa_token.trim())
        .await?
        .ok_or_else(|| unauthorized("MFA challenge invalid or expired. Sign in again."))?;
    if get_i64(&mfa_row, "user_id") != Some(user_id) {
        return Err(unauthorized("MFA challenge user mismatch."));
    }

    stored.sign_count = new_count;
    let updated_json = serde_json::to_string(&stored)
        .map_err(|e| format!("Failed to serialize passkey state: {e}"))?;
    let updated = st
        .db
        .query(
            &format!("UPDATE passkeys SET passkey_json = ?, last_used_at = {} WHERE passkey_id = ? RETURNING passkey_id", st.db.ts()),
            &[DbValue::from(updated_json), DbValue::from(ts(now())), DbValue::from(pk_id)],
        )
        .await?;
    if updated.is_empty() {
        return Err(unauthorized("Passkey is no longer registered."));
    }

    let data = tokens::data(&mfa_row);
    let started = open_session(
        &st,
        user_id,
        data["tenant_id"].as_str(),
        &headers,
        data["method"].as_str().unwrap_or("password"),
    )
    .await?;
    Ok(session_response(&st, StatusCode::OK, started))
}
