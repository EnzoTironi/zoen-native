//! Device enrollment, access checks and revocation in the relay directory.
use sqlx::{PgPool, Postgres, Transaction};

/// Holds the device row for request admission or delivery. Ordinary requests commit
/// before work. Directory mutations keep the fence through their SQL transaction.
/// Only an identity that has not registered yet may act without a device row.
pub async fn authorize_device(
    pool: &PgPool,
    identity: &str,
    device: &str,
    require_device: bool,
) -> Result<Option<Transaction<'static, Postgres>>, sqlx::Error> {
    let mut tx = pool.begin().await?;
    sqlx::query(
        "SELECT set_config('lock_timeout', '5s', true), set_config('statement_timeout', '5s', true)",
    )
        .execute(&mut *tx)
        .await?;
    let enrolled = sqlx::query_as::<_, (bool, bool)>(
        "SELECT identity = $1, revoked_at IS NOT NULL FROM devices WHERE device = $2 FOR SHARE",
    )
    .bind(identity)
    .bind(device)
    .fetch_optional(&mut *tx)
    .await?;
    // A pending link polls as its own key until it opens its identity box. Enrollment
    // can assign that key to the account before this provisional fetch completes.
    let provisional =
        relay_admission::directory::provisional_allowed(enrolled, identity, device, require_device);
    let unregistered = if provisional {
        !sqlx::query_scalar::<_, bool>("SELECT EXISTS(SELECT 1 FROM identities WHERE id = $1)")
            .bind(identity)
            .fetch_one(&mut *tx)
            .await?
    } else {
        false
    };
    if relay_admission::directory::request_authorized(enrolled, unregistered) {
        Ok(Some(tx))
    } else {
        tx.rollback().await?;
        Ok(None)
    }
}

/// Whether a device is enrolled and has not been revoked.
pub async fn device_active(pool: &PgPool, device: &str) -> Result<bool, sqlx::Error> {
    Ok(sqlx::query_scalar::<_, i32>(
        "SELECT 1 FROM devices WHERE device = $1 AND revoked_at IS NULL",
    )
    .bind(device)
    .fetch_optional(pool)
    .await?
    .is_some())
}

pub async fn touch_device(
    pool: &PgPool,
    identity: &str,
    device: &str,
    cert: &str,
) -> Result<bool, sqlx::Error> {
    let changed = sqlx::query(
        "UPDATE devices SET last_seen = now()
         WHERE device = $1 AND identity = $2 AND cert = $3 AND revoked_at IS NULL",
    )
    .bind(device)
    .bind(identity)
    .bind(cert)
    .execute(pool)
    .await?;
    Ok(changed.rows_affected() == 1)
}

#[derive(Debug)]
pub enum EnrollmentError {
    InvalidCertificate,
    Conflict,
    Database(sqlx::Error),
}

impl std::fmt::Display for EnrollmentError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::InvalidCertificate => "device certificate invalid",
            Self::Conflict => "device is revoked or belongs to another account",
            Self::Database(_) => "database unavailable",
        })
    }
}

impl std::error::Error for EnrollmentError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Database(e) => Some(e),
            _ => None,
        }
    }
}

/// Enrolls a root-certified device after the caller has authorized either an active
/// sponsor or backup recovery in this transaction. A certificate alone is insufficient.
/// A retry may name the same active device; a revoked or conflicting row is never revived.
pub async fn enroll_device(
    tx: &mut Transaction<'_, Postgres>,
    identity: &str,
    device: &str,
    cert: &str,
) -> Result<(), EnrollmentError> {
    if !relay_admission::directory::enrollment_certificate_valid(identity, device, cert) {
        return Err(EnrollmentError::InvalidCertificate);
    }
    let changed = sqlx::query(
        "INSERT INTO devices (device, identity, cert) VALUES ($1, $2, $3)
         ON CONFLICT (device) DO NOTHING",
    )
    .bind(device)
    .bind(identity)
    .bind(cert)
    .execute(&mut **tx)
    .await
    .map_err(EnrollmentError::Database)?;
    if changed.rows_affected() == 0 {
        // Recovery already holds the vault row. An ordinary backup write holds the
        // device FOR SHARE before acquiring that vault row, so a retry must share
        // this existing row too rather than update it and reverse the lock order.
        let active = sqlx::query_scalar::<_, i32>(
            "SELECT 1 FROM devices WHERE device = $1 AND identity = $2 AND cert = $3
               AND revoked_at IS NULL FOR SHARE",
        )
        .bind(device)
        .bind(identity)
        .bind(cert)
        .fetch_optional(&mut **tx)
        .await
        .map_err(EnrollmentError::Database)?;
        if active.is_none() {
            return Err(EnrollmentError::Conflict);
        }
    }
    Ok(())
}

pub async fn device_revoked(pool: &PgPool, device: &str) -> Result<bool, sqlx::Error> {
    Ok(sqlx::query_scalar::<_, i32>(
        "SELECT 1 FROM devices WHERE device = $1 AND revoked_at IS NOT NULL",
    )
    .bind(device)
    .fetch_optional(pool)
    .await?
    .is_some())
}

pub async fn devices_of(
    pool: &PgPool,
    identity: &str,
) -> Result<Vec<protocol::DeviceRecord>, sqlx::Error> {
    // Compatibility helper: a finite complete result or an explicit profile
    // refusal. Session wire readers use the independently paged snapshot path.
    let rows: Vec<(Option<String>, bool)> = sqlx::query_as(
        "SELECT CASE WHEN octet_length(device)=64 THEN device ELSE NULL END, revoked_at IS NOT NULL FROM devices WHERE identity = $1 ORDER BY device COLLATE \"C\" LIMIT $2",
    )
    .bind(identity)
    .bind((protocol::complete_reads::DEVICE_ROWS + 1) as i64)
    .fetch_all(pool)
    .await?;
    if rows.len() > protocol::complete_reads::DEVICE_ROWS {
        return Err(sqlx::Error::Protocol(
            protocol::complete_reads::PROFILE_EXCEEDED.into(),
        ));
    }
    rows.into_iter()
        .map(|(device, revoked)| {
            Ok(protocol::DeviceRecord {
                device: device.ok_or_else(|| {
                    sqlx::Error::Protocol(protocol::complete_reads::PROFILE_EXCEEDED.into())
                })?,
                revoked,
            })
        })
        .collect()
}

/// Whether `device` is a device of `identity` still linked.
pub async fn device_linked(
    pool: &PgPool,
    identity: &str,
    device: &str,
) -> Result<bool, sqlx::Error> {
    Ok(sqlx::query_scalar::<_, i32>(
        "SELECT 1 FROM devices WHERE identity = $1 AND device = $2 AND revoked_at IS NULL",
    )
    .bind(identity)
    .bind(device)
    .fetch_optional(pool)
    .await?
    .is_some())
}

/// Unlinks one of `identity`'s devices and drops its key packages and push tokens. `false` if it isn't
/// theirs (or already unlinked).
pub async fn revoke_device(
    tx: &mut Transaction<'_, Postgres>,
    identity: &str,
    device: &str,
) -> Result<bool, sqlx::Error> {
    let r = sqlx::query(
        "UPDATE devices SET revoked_at = now() WHERE identity = $1 AND device = $2 AND revoked_at IS NULL",
    )
    .bind(identity)
    .bind(device)
    .execute(&mut **tx)
    .await?;
    sqlx::query("DELETE FROM key_packages WHERE identity = $1 AND device = $2")
        .bind(identity)
        .bind(device)
        .execute(&mut **tx)
        .await?;
    sqlx::query("DELETE FROM push_tokens WHERE identity = $1 AND device = $2")
        .bind(identity)
        .bind(device)
        .execute(&mut **tx)
        .await?;
    Ok(r.rows_affected() == 1)
}
