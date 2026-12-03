use std::collections::HashMap;
use std::env;
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine as _};
use chrono::Utc;
use hmac::{Hmac, Mac};
use lettre::message::header::ContentType;
use lettre::transport::smtp::authentication::Credentials;
use lettre::{AsyncSmtpTransport, AsyncTransport, Message, Tokio1Executor};
use serde::Serialize;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

type HmacSha256 = Hmac<Sha256>;

#[derive(Clone, Debug)]
pub enum EmailTransportConfig {
    None,
    Smtp {
        host: String,
        port: u16,
        user: String,
        pass: String,
        from: String,
    },
    Ses {
        region: String,
        access_key_id: String,
        secret_access_key: String,
        from: String,
    },
}

#[derive(Clone, Debug)]
pub struct OAuthProviderConfig {
    pub id: String,
    pub display_name: String,
    pub client_id: String,
    pub client_secret: String,
    pub auth_url: String,
    pub token_url: String,
    pub userinfo_url: String,
    pub scopes: String,
    pub redirect_uri: String,
    pub response_mode_form_post: bool,
}

#[derive(Clone, Debug)]
pub struct AuthProvidersConfig {
    pub public_base_url: String,
    pub email_password_enabled: bool,
    pub email_transport: EmailTransportConfig,
    pub oauth: HashMap<String, OAuthProviderConfig>,
}

#[derive(Serialize)]
pub struct PublicProviderInfo {
    pub id: String,
    pub name: String,
    pub kind: String,
}

impl AuthProvidersConfig {
    pub fn from_env() -> Self {
        let public_base_url = env::var("PUBLIC_BASE_URL")
            .unwrap_or_else(|_| "http://localhost:5173".to_string())
            .trim_end_matches('/')
            .to_string();

        let email_password_enabled = env::var("AUTH_EMAIL_PASSWORD_ENABLED")
            .map(|v| v != "false" && v != "0")
            .unwrap_or(true);

        let email_from = env::var("EMAIL_FROM").unwrap_or_default();
        let email_provider = env::var("EMAIL_PROVIDER")
            .unwrap_or_default()
            .to_lowercase();

        let email_transport = match email_provider.as_str() {
            "smtp" => {
                let host = env::var("SMTP_HOST").unwrap_or_default();
                let port = env::var("SMTP_PORT")
                    .ok()
                    .and_then(|p| p.parse().ok())
                    .unwrap_or(587);
                let user = env::var("SMTP_USER").unwrap_or_default();
                let pass = env::var("SMTP_PASS").unwrap_or_default();
                let from = if email_from.is_empty() {
                    user.clone()
                } else {
                    email_from
                };
                if !host.is_empty() && !from.is_empty() {
                    EmailTransportConfig::Smtp {
                        host,
                        port,
                        user,
                        pass,
                        from,
                    }
                } else {
                    EmailTransportConfig::None
                }
            }
            "ses" => {
                let region = env::var("AWS_SES_REGION").unwrap_or_else(|_| "us-east-1".to_string());
                let access_key_id = env::var("AWS_ACCESS_KEY_ID").unwrap_or_default();
                let secret_access_key = env::var("AWS_SECRET_ACCESS_KEY").unwrap_or_default();
                if !access_key_id.is_empty() && !secret_access_key.is_empty() && !email_from.is_empty() {
                    EmailTransportConfig::Ses {
                        region,
                        access_key_id,
                        secret_access_key,
                        from: email_from,
                    }
                } else {
                    EmailTransportConfig::None
                }
            }
            _ => EmailTransportConfig::None,
        };

        let mut oauth = HashMap::new();

        struct OAuthSpec {
            id: &'static str,
            display_name: &'static str,
            env_prefix: &'static str,
            auth_url: String,
            token_url: String,
            userinfo_url: String,
            scopes: &'static str,
            form_post: bool,
        }

        let ms_tenant = env::var("MICROSOFT_TENANT_ID").unwrap_or_else(|_| "common".to_string());
        let specs = [
            OAuthSpec {
                id: "google",
                display_name: "Google",
                env_prefix: "GOOGLE",
                auth_url: "https://accounts.google.com/o/oauth2/v2/auth".to_string(),
                token_url: "https://oauth2.googleapis.com/token".to_string(),
                userinfo_url: "https://openidconnect.googleapis.com/v1/userinfo".to_string(),
                scopes: "openid email profile",
                form_post: false,
            },
            OAuthSpec {
                id: "microsoft",
                display_name: "Microsoft",
                env_prefix: "MICROSOFT",
                auth_url: format!("https://login.microsoftonline.com/{ms_tenant}/oauth2/v2.0/authorize"),
                token_url: format!("https://login.microsoftonline.com/{ms_tenant}/oauth2/v2.0/token"),
                userinfo_url: "https://graph.microsoft.com/oidc/userinfo".to_string(),
                scopes: "openid email profile",
                form_post: false,
            },
            OAuthSpec {
                id: "apple",
                display_name: "Apple",
                env_prefix: "APPLE",
                auth_url: "https://appleid.apple.com/auth/authorize".to_string(),
                token_url: "https://appleid.apple.com/auth/token".to_string(),
                userinfo_url: String::new(),
                scopes: "name email",
                form_post: true,
            },
            OAuthSpec {
                id: "meta",
                display_name: "Meta",
                env_prefix: "META",
                auth_url: "https://www.facebook.com/v19.0/dialog/oauth".to_string(),
                token_url: "https://graph.facebook.com/v19.0/oauth/access_token".to_string(),
                userinfo_url: "https://graph.facebook.com/me?fields=id,name,email".to_string(),
                scopes: "email,public_profile",
                form_post: false,
            },
            OAuthSpec {
                id: "linkedin",
                display_name: "LinkedIn",
                env_prefix: "LINKEDIN",
                auth_url: "https://www.linkedin.com/oauth/v2/authorization".to_string(),
                token_url: "https://www.linkedin.com/oauth/v2/accessToken".to_string(),
                userinfo_url: "https://api.linkedin.com/v2/userinfo".to_string(),
                scopes: "openid profile email",
                form_post: false,
            },
            OAuthSpec {
                id: "github",
                display_name: "GitHub",
                env_prefix: "GITHUB",
                auth_url: "https://github.com/login/oauth/authorize".to_string(),
                token_url: "https://github.com/login/oauth/access_token".to_string(),
                userinfo_url: "https://api.github.com/user".to_string(),
                scopes: "read:user user:email",
                form_post: false,
            },
        ];

        for spec in specs {
            let env_prefix = spec.env_prefix;
            let client_id = env::var(format!("{env_prefix}_CLIENT_ID")).unwrap_or_default();
            let client_secret = env::var(format!("{env_prefix}_CLIENT_SECRET")).unwrap_or_default();
            if !client_id.trim().is_empty() && !client_secret.trim().is_empty() {
                let redirect_uri = env::var(format!("{env_prefix}_REDIRECT_URI"))
                    .ok()
                    .filter(|s| !s.trim().is_empty())
                    .unwrap_or_else(|| format!("{public_base_url}/api/auth/oauth/{}/callback", spec.id));

                oauth.insert(
                    spec.id.to_string(),
                    OAuthProviderConfig {
                        id: spec.id.to_string(),
                        display_name: spec.display_name.to_string(),
                        client_id: client_id.trim().to_string(),
                        client_secret: client_secret.trim().to_string(),
                        auth_url: spec.auth_url,
                        token_url: spec.token_url,
                        userinfo_url: spec.userinfo_url,
                        scopes: spec.scopes.to_string(),
                        redirect_uri,
                        response_mode_form_post: spec.form_post,
                    },
                );
            }
        }

        Self {
            public_base_url,
            email_password_enabled,
            email_transport,
            oauth,
        }
    }

    pub fn enabled_providers(&self) -> Vec<PublicProviderInfo> {
        let mut list = Vec::new();
        if self.email_password_enabled {
            list.push(PublicProviderInfo {
                id: "email_password".to_string(),
                name: "Email & Password".to_string(),
                kind: "password".to_string(),
            });
        }
        match &self.email_transport {
            EmailTransportConfig::Smtp { .. } => list.push(PublicProviderInfo {
                id: "email_magic".to_string(),
                name: "Email Magic Code (SMTP)".to_string(),
                kind: "email_magic".to_string(),
            }),
            EmailTransportConfig::Ses { .. } => list.push(PublicProviderInfo {
                id: "email_magic".to_string(),
                name: "Email Magic Code (AWS SES)".to_string(),
                kind: "email_magic".to_string(),
            }),
            EmailTransportConfig::None => {}
        }

        for id in ["google", "microsoft", "apple", "meta", "linkedin", "github"] {
            if let Some(p) = self.oauth.get(id) {
                list.push(PublicProviderInfo {
                    id: p.id.to_string(),
                    name: p.display_name.to_string(),
                    kind: "oauth".to_string(),
                });
            }
        }
        list
    }
}

pub fn build_oauth_authorize_url(cfg: &OAuthProviderConfig, state: &str) -> String {
    let mut url = format!(
        "{}?client_id={}&redirect_uri={}&response_type=code&scope={}&state={}",
        cfg.auth_url,
        urlencoding::encode(&cfg.client_id),
        urlencoding::encode(&cfg.redirect_uri),
        urlencoding::encode(&cfg.scopes),
        urlencoding::encode(state),
    );
    if cfg.response_mode_form_post {
        url.push_str("&response_mode=form_post");
    }
    url
}

pub(super) enum OAuthEmail {
    Verified(String),
    RequiresEmailProof(String),
}

pub(super) async fn exchange_oauth_code_for_email(
    cfg: &OAuthProviderConfig,
    code: &str,
) -> Result<OAuthEmail, String> {
    let client = reqwest::Client::builder()
        .https_only(true)
        .redirect(reqwest::redirect::Policy::none())
        .timeout(std::time::Duration::from_secs(15))
        .build()
        .map_err(|_| "Could not initialize the OAuth client".to_string())?;

    let token_res = client
        .post(&cfg.token_url)
        .header("Accept", "application/json")
        .form(&[
            ("client_id", cfg.client_id.as_str()),
            ("client_secret", cfg.client_secret.as_str()),
            ("code", code),
            ("redirect_uri", cfg.redirect_uri.as_str()),
            ("grant_type", "authorization_code"),
        ])
        .send()
        .await
        .map_err(|e| format!("OAuth token request failed: {e}"))?;

    if !token_res.status().is_success() {
        return Err(format!("OAuth token exchange returned {}", token_res.status()));
    }

    let token_json: Value = token_res
        .json()
        .await
        .map_err(|e| format!("Invalid OAuth token JSON: {e}"))?;

    // Apple returns its ID token directly over TLS from the pinned token endpoint.
    if cfg.response_mode_form_post && cfg.token_url == "https://appleid.apple.com/auth/token" {
        if let Some(id_token) = token_json.get("id_token").and_then(|v| v.as_str()) {
            if let Some(email) = extract_email_from_jwt(id_token) {
                return Ok(OAuthEmail::Verified(email));
            }
        }
        return Err("Apple id_token did not contain a verified email claim".to_string());
    }

    let access_token = token_json
        .get("access_token")
        .and_then(|v| v.as_str())
        .ok_or_else(|| "OAuth response missing access_token".to_string())?;

    let user_res = client
        .get(&cfg.userinfo_url)
        .bearer_auth(access_token)
        .header("User-Agent", "sprr-auth-client")
        .header("Accept", "application/json")
        .send()
        .await
        .map_err(|e| format!("OAuth userinfo request failed: {e}"))?;

    if !user_res.status().is_success() {
        return Err(format!("OAuth userinfo returned {}", user_res.status()));
    }

    let user_json: Value = user_res
        .json()
        .await
        .map_err(|e| format!("Invalid OAuth userinfo JSON: {e}"))?;

    if let Some(email) = verified_email(&user_json) {
        return Ok(OAuthEmail::Verified(email.to_owned()));
    }

    // GitHub fallback: fetch /user/emails when primary email is private
    if cfg.userinfo_url == "https://api.github.com/user" {
        let emails_res = client
            .get("https://api.github.com/user/emails")
            .bearer_auth(access_token)
            .header("User-Agent", "sprr-auth-client")
            .header("Accept", "application/json")
            .send()
            .await
            .map_err(|e| format!("GitHub emails request failed: {e}"))?;

        if emails_res.status().is_success() {
            let emails: Vec<Value> = emails_res.json().await.unwrap_or_default();
            if let Some(primary) = emails
                .iter()
                .find(|e| e["primary"].as_bool() == Some(true) && e["verified"].as_bool() == Some(true))
                .and_then(|e| e.get("email"))
                .and_then(|v| v.as_str())
                .filter(|email| crate::util::valid_email(email))
            {
                return Ok(OAuthEmail::Verified(primary.to_owned()));
            }
        }
    }

    claimed_email(&user_json)
        .map(|email| OAuthEmail::RequiresEmailProof(email.to_owned()))
        .ok_or_else(|| format!("{} did not return an email address", cfg.display_name))
}

fn claimed_email(claims: &Value) -> Option<&str> {
    claims["email"].as_str().filter(|email| crate::util::valid_email(email))
}

fn verified_email(claims: &Value) -> Option<&str> {
    let verified = &claims["email_verified"];
    if verified.as_bool() != Some(true) && verified.as_str() != Some("true") {
        return None;
    }
    claimed_email(claims)
}

#[cfg(test)]
#[test]
fn provider_email_requires_an_explicit_verification_claim() {
    assert_eq!(verified_email(&json!({ "email": "alex@example.com" })), None);
    assert_eq!(verified_email(&json!({ "email": "alex@example.com", "email_verified": false })), None);
    assert_eq!(verified_email(&json!({ "email": "alex@example.com", "email_verified": true })), Some("alex@example.com"));
    assert_eq!(verified_email(&json!({ "email": "alex@example.com", "email_verified": "true" })), Some("alex@example.com"));
}

fn extract_email_from_jwt(jwt: &str) -> Option<String> {
    let payload_b64 = jwt.split('.').nth(1)?;
    let decoded = URL_SAFE_NO_PAD.decode(payload_b64).ok()?;
    let claims: Value = serde_json::from_slice(&decoded).ok()?;
    verified_email(&claims).map(str::to_owned)
}

pub async fn send_email(
    transport: &EmailTransportConfig,
    to_email: &str,
    subject: &str,
    body_text: &str,
) -> Result<(), String> {
    let body_text = body_text.to_string();
    match transport {
        EmailTransportConfig::None => Err("Email provider is not configured in .env".to_string()),
        EmailTransportConfig::Smtp {
            host,
            port,
            user,
            pass,
            from,
        } => {
            let email = Message::builder()
                .from(from.parse().map_err(|e| format!("Invalid EMAIL_FROM: {e}"))?)
                .to(to_email.parse().map_err(|e| format!("Invalid recipient email: {e}"))?)
                .subject(subject)
                .header(ContentType::TEXT_PLAIN)
                .body(body_text)
                .map_err(|e| format!("Failed to build email: {e}"))?;

            let mut mailer_builder =
                AsyncSmtpTransport::<Tokio1Executor>::starttls_relay(host)
                    .map_err(|e| format!("SMTP relay error: {e}"))?
                    .port(*port);

            if !user.is_empty() {
                mailer_builder = mailer_builder.credentials(Credentials::new(user.clone(), pass.clone()));
            }

            let mailer = mailer_builder.build();
            mailer
                .send(email)
                .await
                .map_err(|e| format!("SMTP send failed: {e}"))?;
            Ok(())
        }
        EmailTransportConfig::Ses {
            region,
            access_key_id,
            secret_access_key,
            from,
        } => {
            send_ses_v2_email(region, access_key_id, secret_access_key, from, to_email, subject, &body_text)
                .await
        }
    }
}

async fn send_ses_v2_email(
    region: &str,
    access_key: &str,
    secret_key: &str,
    from: &str,
    to: &str,
    subject: &str,
    body_text: &str,
) -> Result<(), String> {
    let host = format!("email.{region}.amazonaws.com");
    let endpoint = format!("https://{host}/v2/email/outbound-emails");
    let payload = serde_json::to_string(&json!({
        "FromEmailAddress": from,
        "Destination": { "ToAddresses": [to] },
        "Content": {
            "Simple": {
                "Subject": { "Data": subject, "Charset": "UTF-8" },
                "Body": { "Text": { "Data": body_text, "Charset": "UTF-8" } }
            }
        }
    }))
    .map_err(|e| e.to_string())?;

    let now = Utc::now();
    let amz_date = now.format("%Y%m%dT%H%M%SZ").to_string();
    let date_stamp = now.format("%Y%m%d").to_string();

    let payload_hash = hex::encode(Sha256::digest(payload.as_bytes()));
    let canonical_headers = format!("content-type:application/json\nhost:{host}\nx-amz-date:{amz_date}\n");
    let signed_headers = "content-type;host;x-amz-date";
    let canonical_request = format!(
        "POST\n/v2/email/outbound-emails\n\n{canonical_headers}\n{signed_headers}\n{payload_hash}"
    );
    let credential_scope = format!("{date_stamp}/{region}/ses/aws4_request");
    let string_to_sign = format!(
        "AWS4-HMAC-SHA256\n{amz_date}\n{credential_scope}\n{}",
        hex::encode(Sha256::digest(canonical_request.as_bytes()))
    );

    let k_date = hmac_sha256(format!("AWS4{secret_key}").as_bytes(), date_stamp.as_bytes());
    let k_region = hmac_sha256(&k_date, region.as_bytes());
    let k_service = hmac_sha256(&k_region, b"ses");
    let k_signing = hmac_sha256(&k_service, b"aws4_request");
    let signature = hex::encode(hmac_sha256(&k_signing, string_to_sign.as_bytes()));

    let authorization = format!(
        "AWS4-HMAC-SHA256 Credential={access_key}/{credential_scope}, SignedHeaders={signed_headers}, Signature={signature}"
    );

    let res = reqwest::Client::new()
        .post(&endpoint)
        .header("Content-Type", "application/json")
        .header("Host", &host)
        .header("X-Amz-Date", &amz_date)
        .header("Authorization", authorization)
        .body(payload)
        .send()
        .await
        .map_err(|e| format!("AWS SES request failed: {e}"))?;

    if !res.status().is_success() {
        let status = res.status();
        let err_body = res.text().await.unwrap_or_default();
        return Err(format!("AWS SES returned {status}: {err_body}"));
    }

    Ok(())
}

fn hmac_sha256(key: &[u8], data: &[u8]) -> Vec<u8> {
    let mut mac = HmacSha256::new_from_slice(key).expect("HMAC can take key of any size");
    mac.update(data);
    mac.finalize().into_bytes().to_vec()
}
