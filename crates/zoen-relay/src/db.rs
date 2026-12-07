//! Postgres: the directory (identities, handles, devices). Logs and membership live in
//! the log store (`crate::log`).

use protocol::{AgreementKeyRecord, DeviceSigned, KeyPackageRecord, SealedProfile};
use sqlx::{PgConnection, PgPool, Postgres, Transaction};
use types::{Identity, IdentityKind};

pub async fn is_registered(pool: &PgPool, id: &str) -> Result<bool, sqlx::Error> {
    tokio::time::timeout(std::time::Duration::from_secs(2), async {
        let mut tx = pool.begin().await?;
        sqlx::query("SELECT set_config('lock_timeout', '1s', true), set_config('statement_timeout', '1s', true)")
            .execute(&mut *tx).await?;
        let known = sqlx::query_scalar::<_, bool>("SELECT EXISTS(SELECT 1 FROM identities WHERE id = $1)")
            .bind(id).fetch_one(&mut *tx).await?;
        tx.commit().await?;
        Ok(known)
    }).await.map_err(|_| sqlx::Error::PoolTimedOut)?
}

/// First registration creates the identity and its first device atomically. Existing
/// profile updates require an enrolled active device, held until the update commits.
pub async fn register(
    tx: &mut Transaction<'_, Postgres>,
    profile: &Identity,
    handle: &str,
    device: &str,
    cert: &str,
    first: bool,
) -> Result<(), String> {
    if !event_log::agent_owner::profile_authorized(profile) {
        return Err("profile ownership authorization invalid".into());
    }
    let kind = match profile.kind {
        IdentityKind::Person => "Person",
        IdentityKind::Agent => "Agent",
    };
    let json = serde_json::to_value(profile).map_err(|e| e.to_string())?;
    if first {
        authorize_agent_owner(tx, profile).await?;
        let created = sqlx::query(
            "INSERT INTO identities (id, handle, kind, owner, profile) VALUES ($1, $2, $3, $4, $5)
             ON CONFLICT (id) DO NOTHING",
        )
        .bind(&profile.id)
        .bind(handle)
        .bind(kind)
        .bind(&profile.owner)
        .bind(json)
        .execute(&mut **tx)
        .await
        .map_err(directory_error)?;
        if created.rows_affected() != 1 {
            return Err("account already registered; link this device first".into());
        }
        enroll_device(tx, &profile.id, device, cert)
            .await
            .map_err(|e| e.to_string())?;
        if profile.kind == IdentityKind::Agent {
            // The agent's first device is its runtime: it becomes a citizen the relay
            // can account for while the owner is offline (migration 0028).
            crate::agents::claim_citizen(
                tx,
                &crate::agents::CitizenClaim {
                    agent: profile.id.clone(),
                    device: device.to_string(),
                    avatar_style: "hand-drawn-animated".into(),
                    avatar_glyph: profile.glyph.clone(),
                    avatar_tint: Some(profile.tint_hex.clone()),
                    avatar_asset: None,
                },
            )
            .await
            .map_err(|e| e.to_string())?;
        }
    } else {
        let active = sqlx::query_scalar::<_, bool>(
            "SELECT identity = $1 AND revoked_at IS NULL FROM devices WHERE device = $2 FOR SHARE",
        )
        .bind(&profile.id)
        .bind(device)
        .fetch_optional(&mut **tx)
        .await
        .map_err(directory_error)?;
        if active != Some(true) {
            return Err("link this device first".into());
        }
        let Some((stored_kind, stored_owner, stored_json)) =
            sqlx::query_as::<_, (String, Option<String>, serde_json::Value)>(
                "SELECT kind, owner, profile FROM identities WHERE id = $1 FOR UPDATE",
            )
            .bind(&profile.id)
            .fetch_optional(&mut **tx)
            .await
            .map_err(directory_error)?
        else {
            return Err("account isn't registered".into());
        };
        if stored_kind != kind || stored_owner != profile.owner {
            return Err("identity kind and owner cannot change".into());
        }
        let stored: Identity = serde_json::from_value(stored_json)
            .map_err(|_| "stored profile invalid".to_string())?;
        if stored.owner_proof != profile.owner_proof {
            // A legacy agent may add its first proof without changing its SQL owner.
            // Already authorized agents retain the original proof after device revocation.
            if stored.owner_proof.is_some() || profile.kind != IdentityKind::Agent {
                return Err("agent ownership proof cannot change".into());
            }
            authorize_agent_owner(tx, profile).await?;
        }
        sqlx::query(
            "UPDATE identities SET handle = $2, profile = $3, updated_at = now() WHERE id = $1",
        )
        .bind(&profile.id)
        .bind(handle)
        .bind(json)
        .execute(&mut **tx)
        .await
        .map_err(directory_error)?;
    }
    Ok(())
}

async fn authorize_agent_owner(
    tx: &mut Transaction<'_, Postgres>,
    profile: &Identity,
) -> Result<(), String> {
    if profile.kind != IdentityKind::Agent {
        return Ok(());
    }
    let (Some(owner), Some(proof)) = (&profile.owner, &profile.owner_proof) else {
        return Err("an agent needs owner authorization".into());
    };
    let person = sqlx::query_scalar::<_, bool>(
        "SELECT kind = 'Person' AND owner IS NULL FROM identities WHERE id = $1 FOR SHARE",
    )
    .bind(owner)
    .fetch_optional(&mut **tx)
    .await
    .map_err(directory_error)?;
    if person != Some(true) {
        return Err("an agent owner must be a registered person".into());
    }
    let active = sqlx::query_scalar::<_, bool>(
        "SELECT identity = $1 AND cert = $3 AND revoked_at IS NULL
         FROM devices WHERE device = $2 FOR SHARE",
    )
    .bind(owner)
    .bind(&proof.device)
    .bind(&proof.cert)
    .fetch_optional(&mut **tx)
    .await
    .map_err(directory_error)?;
    if active != Some(true) {
        return Err("agent authorization device is not enrolled or is revoked".into());
    }
    Ok(())
}

fn directory_error(e: sqlx::Error) -> String {
    match &e {
        sqlx::Error::Database(e) if e.constraint() == Some("identities_handle_key") => {
            "handle_taken".into()
        }
        sqlx::Error::Database(e) if e.constraint() == Some("identities_owner_fkey") => {
            "agent owner isn't registered".into()
        }
        _ => {
            tracing::error!(error = %e, "directory write failed");
            "database unavailable".into()
        }
    }
}

pub async fn lookup(
    pool: &PgPool,
    handle: &str,
    prefix: bool,
) -> Result<Vec<Identity>, sqlx::Error> {
    let rows: Vec<DirectoryRow> = if prefix {
        let pattern = relay_admission::directory::reads::prefix_pattern(handle);
        sqlx::query_as(
            "SELECT id, kind, owner, profile FROM identities WHERE handle LIKE $1 ORDER BY handle LIMIT 20",
        )
        .bind(pattern)
        .fetch_all(pool)
        .await?
    } else {
        sqlx::query_as("SELECT id, kind, owner, profile FROM identities WHERE handle = $1")
            .bind(handle)
            .fetch_all(pool)
            .await?
    };
    Ok(rows
        .into_iter()
        .filter_map(authorized_directory_profile)
        .collect())
}

pub async fn profiles(pool: &PgPool, ids: &[String]) -> Result<Vec<Identity>, sqlx::Error> {
    let rows: Vec<DirectoryRow> =
        sqlx::query_as("SELECT id, kind, owner, profile FROM identities WHERE id = ANY($1)")
            .bind(ids)
            .fetch_all(pool)
            .await?;
    Ok(rows
        .into_iter()
        .filter_map(authorized_directory_profile)
        .collect())
}

type DirectoryRow = (String, String, Option<String>, serde_json::Value);

fn authorized_directory_profile((id, kind, owner, json): DirectoryRow) -> Option<Identity> {
    relay_admission::directory::reads::authorized_profile(&id, &kind, owner.as_deref(), json)
}

mod devices;
pub use devices::{
    authorize_device, device_active, device_linked, device_revoked, devices_of, enroll_device,
    revoke_device, touch_device, EnrollmentError,
};
mod key_material;
pub(crate) mod read_time;
mod watermarks;
pub(crate) use key_material::claim_key_packages_on;
pub use key_material::{
    agreement_keys, claim_key_packages, key_package_stock, put_agreement_key, put_key_packages,
    put_key_packages_in, put_profile, sealed_profiles,
};
pub use watermarks::{raise_receipts, receipt_ceilings, receipt_page, ReceiptRow};

// ── Linking devices (ADR 0045) ──

/// Largest sealed link box (identity keys, a certificate, a history manifest).
pub const MAX_LINK_BOX: usize = 64 * 1024;

/// Publishes one immutable pairing box or acknowledges an exact original replay.
/// A live id cannot be overwritten; replay never refreshes publication expiry.
pub async fn put_link_box(
    tx: &mut Transaction<'_, Postgres>,
    id: &str,
    sealed: &[u8],
    publisher_identity: &str,
    publisher_device: &str,
    target: Option<&protocol::DeviceCertificate>,
) -> Result<bool, sqlx::Error> {
    // Bound maintenance work per publication, and skip cleanup rows held by other
    // publishers. Include this id separately so an expired box can always be reused
    // even when it lies beyond the oldest cleanup batch.
    sqlx::query(
        "WITH expired AS (
             SELECT id FROM link_boxes
             WHERE created_at < now() - interval '15 minutes'
             ORDER BY created_at LIMIT 128 FOR UPDATE SKIP LOCKED
         ), candidates AS (
             SELECT id FROM expired
             UNION
             SELECT id FROM link_boxes
             WHERE id = $1 AND created_at < now() - interval '15 minutes'
         )
         DELETE FROM link_boxes b USING candidates c WHERE b.id = c.id",
    )
    .bind(id)
    .execute(&mut **tx)
    .await?;
    let inserted = sqlx::query(
        "INSERT INTO link_boxes (id, sealed, publisher_identity, publisher_device, target_device, target_certificate)
         VALUES ($1, $2, $3, $4, $5, $6) ON CONFLICT DO NOTHING",
    )
    .bind(id)
    .bind(sealed)
    .bind(publisher_identity)
    .bind(publisher_device)
    .bind(target.map(|value| value.device.as_str()))
    .bind(target.map(|value| value.cert.as_str()))
    .execute(&mut **tx)
    .await?;
    if inserted.rows_affected() == 1 {
        return Ok(true);
    }
    // Caller still holds active sponsor admission and has rerun any certified
    // target enrollment in this transaction. Equality alone cannot turn an old
    // history/legacy box into enrollment, nor revive a revoked directory row.
    Ok(sqlx::query_scalar::<_, i32>(
        "SELECT 1 FROM link_boxes WHERE id = $1 AND sealed = $2
         AND publisher_identity = $3 AND publisher_device = $4
         AND target_device IS NOT DISTINCT FROM $5
         AND target_certificate IS NOT DISTINCT FROM $6
         AND created_at > now() - interval '15 minutes' FOR SHARE",
    )
    .bind(id)
    .bind(sealed)
    .bind(publisher_identity)
    .bind(publisher_device)
    .bind(target.map(|value| value.device.as_str()))
    .bind(target.map(|value| value.cert.as_str()))
    .fetch_optional(&mut **tx)
    .await?
    .is_some())
}

/// Reads the original sealed bytes until expiry. A lost response must not consume
/// the recipient's only copy. Reads never extend TTL or admit another publication.
pub async fn read_link_box(pool: &PgPool, id: &str) -> Result<Option<Vec<u8>>, sqlx::Error> {
    sqlx::query_scalar(
        "SELECT sealed FROM link_boxes WHERE id = $1
         AND created_at > now() - interval '15 minutes'",
    )
    .bind(id)
    .fetch_optional(pool)
    .await
}

mod push;
pub use push::{
    claim_voip_wake, drop_push_token, get_voip_consent, push_targets, set_push_token,
    set_voip_consent, voip_push_targets, voip_registration_current,
};
