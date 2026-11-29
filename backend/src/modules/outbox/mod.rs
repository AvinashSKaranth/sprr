//! Transactional email outbox. Handlers [`queue`] a rendered template (same DB, so it
//! commits with the change that caused it); the job worker [`drain`]s it with retries.
//!
//! Templates live in `backend/templates/email/<name>.txt`: first line `Subject: ...`,
//! a blank line, then the body. `{{var}}` placeholders are replaced verbatim.
use chrono::Duration;
use dbmr::DbValue;

use crate::db::Db;
use crate::modules::auth::providers::{send_email, AuthProvidersConfig, EmailTransportConfig};
use crate::util::{get_i64, get_str, now, ts, ApiResult};

const MAX_ATTEMPTS: i64 = 5;

/// Add a template here and drop the matching `.txt` file in `templates/email/`.
const TEMPLATES: &[(&str, &str)] = &[
    ("account_created", include_str!("../../../templates/email/account_created.txt")),
    ("invite", include_str!("../../../templates/email/invite.txt")),
    ("magic_code", include_str!("../../../templates/email/magic_code.txt")),
    ("password_reset", include_str!("../../../templates/email/password_reset.txt")),
    ("verify_email", include_str!("../../../templates/email/verify_email.txt")),
];

pub fn render(template: &str, vars: &[(&str, &str)]) -> Option<(String, String)> {
    let raw = TEMPLATES.iter().find(|(n, _)| *n == template)?.1.replace("\r\n", "\n");
    let mut text = raw;
    for (k, v) in vars {
        text = text.replace(&format!("{{{{{k}}}}}"), v);
    }
    let (head, body) = text.split_once("\n\n")?;
    let subject = head.strip_prefix("Subject:")?.trim().to_string();
    Some((subject, body.trim_end().to_string() + "\n"))
}

pub async fn queue(db: &Db, tenant: Option<&str>, to: &str, template: &str, vars: &[(&str, &str)]) -> ApiResult<()> {
    let (subject, body) = render(template, vars).ok_or_else(|| format!("Unknown email template '{template}'"))?;
    db.query(
        &format!(
            "INSERT INTO email_outbox (tenant_id, to_email, template, subject, body_text, run_at) VALUES (?, ?, ?, ?, ?, {})",
            db.ts()
        ),
        &[
            tenant.map_or(DbValue::Null, DbValue::from),
            DbValue::from(to),
            DbValue::from(template),
            DbValue::from(subject),
            DbValue::from(body),
            DbValue::from(ts(now())),
        ],
    )
    .await?;
    Ok(())
}

/// Sends up to `limit` due messages; returns how many were attempted.
/// Development without a transport logs the message instead of sending.
pub async fn drain(db: &Db, providers: &AuthProvidersConfig, is_dev: bool, limit: i64) -> ApiResult<usize> {
    let t = ts(now());
    // A worker that died mid-send leaves rows in 'sending'; give them back after 10 min.
    db.query(
        &format!("UPDATE email_outbox SET status = 'pending' WHERE status = 'sending' AND locked_at < {}", db.ts()),
        &[DbValue::from(ts(now() - Duration::minutes(10)))],
    )
    .await?;
    let rows = db
        .query(
            &format!(
                "UPDATE email_outbox SET status = 'sending', locked_at = {ts}, attempts = attempts + 1 \
                 WHERE outbox_id IN (SELECT outbox_id FROM email_outbox WHERE status = 'pending' AND run_at <= {ts} \
                 ORDER BY outbox_id LIMIT ?{skip}) RETURNING outbox_id, to_email, subject, body_text, attempts",
                ts = db.ts(),
                skip = db.skip_locked()
            ),
            &[DbValue::from(t.as_str()), DbValue::from(t.as_str()), DbValue::from(limit)],
        )
        .await?;
    for r in &rows {
        let id = get_i64(r, "outbox_id").unwrap_or_default();
        let (to, subject, body) = (
            get_str(r, "to_email").unwrap_or_default(),
            get_str(r, "subject").unwrap_or_default(),
            get_str(r, "body_text").unwrap_or_default(),
        );
        let sent = if matches!(providers.email_transport, EmailTransportConfig::None) && is_dev {
            tracing::info!(to, subject, "[dev mail]\n{body}");
            Ok(())
        } else {
            send_email(&providers.email_transport, &to, &subject, &body).await
        };
        let attempts = get_i64(r, "attempts").unwrap_or(MAX_ATTEMPTS);
        let (sql, params) = match sent {
            Ok(()) => (
                format!("UPDATE email_outbox SET status = 'sent', sent_at = {}, body_text = '', last_error = NULL WHERE outbox_id = ?", db.ts()),
                vec![DbValue::from(ts(now())), DbValue::from(id)],
            ),
            Err(e) => {
                tracing::warn!(outbox_id = id, to, "email send failed: {e}");
                let dead = attempts >= MAX_ATTEMPTS;
                (
                    format!("UPDATE email_outbox SET status = ?, last_error = ?, run_at = {} WHERE outbox_id = ?", db.ts()),
                    vec![
                        DbValue::from(if dead { "dead" } else { "pending" }),
                        DbValue::from(e),
                        DbValue::from(ts(now() + Duration::seconds(30 << attempts.min(6)))),
                        DbValue::from(id),
                    ],
                )
            }
        };
        db.query(&sql, &params).await?;
    }
    Ok(rows.len())
}

#[cfg(test)]
mod tests {
    #[test]
    fn renders_every_template() {
        for (name, _) in super::TEMPLATES {
            let (subject, body) = super::render(name, &[("link", "https://x/y"), ("code", "123456"), ("inviter", "a@b.c")]).unwrap();
            assert!(!subject.is_empty() && !body.contains("{{"), "{name}");
        }
        assert!(super::render("nope", &[]).is_none());
    }
}
