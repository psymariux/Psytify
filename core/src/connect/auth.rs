//! Authentication and message-integrity primitives for LAN Connect.
//!
//! Security model:
//! - Never expose unauthenticated LAN control. Every WebSocket connection begins unauthenticated
//!   and must pass a challenge-response handshake (`ServerHello` -> `AuthAccount` or `AuthPin`)
//!   before receiving playback state or submitting any control command.
//! - **Signed in**: both devices derive a shared 256-bit key from the Clerk `user_id` using
//!   domain-separated SHA-256 (`derive_account_key`). In mDNS TXT records, only a non-reversible
//!   64-bit truncated SHA-256 fingerprint (`account_fingerprint`, 16 hex chars) is advertised so
//!   peers can identify same-account devices without ever leaking the user ID or key.
//! - **Signed out**: devices have no shared account secret. Without explicit pairing, any peer on
//!   the same Wi-Fi could hijack playback or inject arbitrary tracks. Each signed-out device
//!   generates a cryptographic one-time 6-digit PIN (`generate_pin`, shown in its Connect UI) and
//!   verifies it via challenge-response HMAC (`derive_pin_key`). The plaintext PIN is never sent
//!   over the wire, and after `MAX_PIN_ATTEMPTS` failed attempts the PIN automatically rotates.
//! - **Per-message auth**: every control command and server state update is wrapped in a
//!   [`SignedEnvelope`] carrying a strictly monotonic `seq`, a wall-clock `timestamp_ms`, a fresh
//!   random `nonce`, and a constant-time-verified HMAC-SHA256 tag over the canonical payload.

use std::collections::HashSet;
use std::time::{SystemTime, UNIX_EPOCH};

use hmac::{Hmac, KeyInit, Mac};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use uuid::Uuid;

type HmacSha256 = Hmac<Sha256>;

/// Maximum allowed clock skew between LAN peers for envelope and handshake timestamps (5 minutes).
pub const MAX_CLOCK_SKEW_MS: u64 = 300_000;
/// Maximum consecutive failed PIN attempts before the listening device rotates its PIN.
pub const MAX_PIN_ATTEMPTS: u32 = 5;
/// Maximum seen nonces retained per authenticated session (monotonic `seq` remains enforced).
const MAX_SEEN_NONCES: usize = 4096;

/// Envelope wrapping every authenticated message after the handshake.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SignedEnvelope {
    pub payload_json: String,
    pub seq: u64,
    pub timestamp_ms: u64,
    pub nonce: String,
    pub mac: String,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum AuthError {
    #[error("firma HMAC non valida")]
    InvalidMac,
    #[error("sequenza del messaggio non valida")]
    ReplaySequence,
    #[error("nonce già utilizzato o vuoto")]
    ReplayNonce,
    #[error("timestamp fuori finestra")]
    TimestampExpired,
    #[error("payload non valido")]
    InvalidPayload,
}

/// Non-reversible 64-bit truncated SHA-256 fingerprint of the signed-in account ID (16 hex chars),
/// safe to advertise in mDNS TXT records.
pub fn account_fingerprint(user_id: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(b"psytify-connect-fp-v1:");
    hasher.update(user_id.as_bytes());
    let digest = hasher.finalize();
    hex::encode(&digest[..8])
}

/// Derives the 256-bit shared LAN key for devices signed into the same Clerk account.
pub fn derive_account_key(user_id: &str) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(b"psytify-connect-account-key-v1:");
    hasher.update(user_id.as_bytes());
    hasher.finalize().into()
}

/// Derives the 256-bit pairing key from the target device's ID and its 6-digit PIN.
pub fn derive_pin_key(target_device_id: Uuid, pin: &str) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(b"psytify-connect-pin-v1:");
    hasher.update(target_device_id.as_bytes());
    hasher.update(b":");
    hasher.update(pin.trim().as_bytes());
    hasher.finalize().into()
}

/// Derives a per-connection session key bound to both handshake nonces.
pub fn derive_session_key(shared_key: &[u8; 32], server_nonce: &str, client_nonce: &str) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(b"psytify-connect-session-v1:");
    hasher.update(shared_key);
    hasher.update(b"|");
    hasher.update(server_nonce.as_bytes());
    hasher.update(b"|");
    hasher.update(client_nonce.as_bytes());
    hasher.finalize().into()
}

/// Generates a uniform 6-digit pairing PIN using OS CSPRNG (`getrandom`); `None` when the OS gives no
/// randomness. Callers keep an empty PIN then, which the link refuses: no pairing beats a guessable PIN.
pub fn generate_pin() -> Option<String> {
    // Rejection sampling over u32 avoids modulo bias across 1_000_000 values.
    const LIMIT: u32 = (u32::MAX / 1_000_000) * 1_000_000;
    let mut buf = [0u8; 4];
    loop {
        getrandom::fill(&mut buf).ok()?;
        let val = u32::from_le_bytes(buf);
        if val < LIMIT {
            return Some(format!("{:06}", val % 1_000_000));
        }
    }
}

/// Generates a 128-bit random hex nonce; `None` when the OS gives no randomness (the caller then refuses
/// the handshake or the message: a fixed nonce would make replays possible).
pub fn random_nonce() -> Option<String> {
    let mut buf = [0u8; 16];
    getrandom::fill(&mut buf).ok()?;
    Some(hex::encode(buf))
}

/// Current wall-clock time in milliseconds since UNIX epoch.
pub fn now_unix_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
        .unwrap_or(0)
}

/// Parameters for verifying a challenge-response handshake HMAC.
pub struct HelloAuth<'a> {
    pub shared_key: &'a [u8; 32],
    pub domain: &'a str,
    pub server_nonce: &'a str,
    pub client_nonce: &'a str,
    pub client_id: Uuid,
    pub timestamp_ms: u64,
}

/// Computes the challenge-response HMAC for `AuthAccount` (`domain = "auth"`) or `AuthPin` (`domain = "pair"`).
pub fn compute_hello_hmac(auth: &HelloAuth<'_>) -> String {
    let Ok(mut mac) = HmacSha256::new_from_slice(auth.shared_key) else {
        return String::new();
    };
    update_hello_mac(
        &mut mac,
        auth.domain,
        auth.server_nonce,
        auth.client_nonce,
        auth.client_id,
        auth.timestamp_ms,
    );
    hex::encode(mac.finalize().into_bytes())
}

/// Constant-time verification of the handshake HMAC plus timestamp freshness check.
pub fn verify_hello_hmac(auth: &HelloAuth<'_>, now_ms: u64, provided_hex: &str) -> bool {
    if auth.client_nonce.is_empty() || auth.timestamp_ms.abs_diff(now_ms) > MAX_CLOCK_SKEW_MS {
        return false;
    }
    let Ok(provided) = hex::decode(provided_hex) else {
        return false;
    };
    let Ok(mut mac) = HmacSha256::new_from_slice(auth.shared_key) else {
        return false;
    };
    update_hello_mac(
        &mut mac,
        auth.domain,
        auth.server_nonce,
        auth.client_nonce,
        auth.client_id,
        auth.timestamp_ms,
    );
    mac.verify_slice(&provided).is_ok()
}

fn update_hello_mac(
    mac: &mut HmacSha256,
    domain: &str,
    server_nonce: &str,
    client_nonce: &str,
    client_id: Uuid,
    timestamp_ms: u64,
) {
    mac.update(b"psytify-connect-hello-v1|");
    mac.update(domain.as_bytes());
    mac.update(b"|");
    mac.update(server_nonce.as_bytes());
    mac.update(b"|");
    mac.update(client_nonce.as_bytes());
    mac.update(b"|");
    mac.update(client_id.as_bytes());
    mac.update(b"|");
    mac.update(&timestamp_ms.to_be_bytes());
}

fn update_envelope_mac(mac: &mut HmacSha256, seq: u64, timestamp_ms: u64, nonce: &str, payload_json: &str) {
    mac.update(b"psytify-connect-msg-v1|");
    mac.update(&seq.to_be_bytes());
    mac.update(&timestamp_ms.to_be_bytes());
    mac.update(&(u32::try_from(nonce.len()).unwrap_or(u32::MAX)).to_be_bytes());
    mac.update(nonce.as_bytes());
    mac.update(payload_json.as_bytes());
}

/// Serializes `payload` and seals it with HMAC-SHA256 using `session_key`.
pub fn seal<T: Serialize>(
    session_key: &[u8; 32],
    seq: u64,
    payload: &T,
    timestamp_ms: u64,
    nonce: String,
) -> Result<SignedEnvelope, AuthError> {
    if nonce.is_empty() {
        return Err(AuthError::ReplayNonce);
    }
    let payload_json = serde_json::to_string(payload).map_err(|_| AuthError::InvalidPayload)?;
    let mut mac = HmacSha256::new_from_slice(session_key).map_err(|_| AuthError::InvalidMac)?;
    update_envelope_mac(&mut mac, seq, timestamp_ms, &nonce, &payload_json);
    let tag = hex::encode(mac.finalize().into_bytes());
    Ok(SignedEnvelope { payload_json, seq, timestamp_ms, nonce, mac: tag })
}

/// Verifies HMAC, monotonic `seq`, freshness `timestamp_ms`, and nonce uniqueness, then decodes `T`.
pub fn open<T: DeserializeOwned>(
    session_key: &[u8; 32],
    envelope: &SignedEnvelope,
    expected_min_seq: u64,
    now_ms: u64,
    seen_nonces: &mut HashSet<String>,
) -> Result<T, AuthError> {
    if envelope.seq < expected_min_seq {
        return Err(AuthError::ReplaySequence);
    }
    if envelope.timestamp_ms.abs_diff(now_ms) > MAX_CLOCK_SKEW_MS {
        return Err(AuthError::TimestampExpired);
    }
    if envelope.nonce.is_empty() || seen_nonces.contains(&envelope.nonce) {
        return Err(AuthError::ReplayNonce);
    }
    let provided = hex::decode(&envelope.mac).map_err(|_| AuthError::InvalidMac)?;
    let mut mac = HmacSha256::new_from_slice(session_key).map_err(|_| AuthError::InvalidMac)?;
    update_envelope_mac(
        &mut mac,
        envelope.seq,
        envelope.timestamp_ms,
        &envelope.nonce,
        &envelope.payload_json,
    );
    mac.verify_slice(&provided).map_err(|_| AuthError::InvalidMac)?;

    if seen_nonces.len() >= MAX_SEEN_NONCES {
        seen_nonces.clear();
    }
    seen_nonces.insert(envelope.nonce.clone());
    serde_json::from_str::<T>(&envelope.payload_json).map_err(|_| AuthError::InvalidPayload)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fingerprint_is_truncated_non_reversible_and_deterministic() {
        let fp1 = account_fingerprint("user_2abc123");
        let fp2 = account_fingerprint("user_2abc123");
        let fp3 = account_fingerprint("user_2xyz999");
        assert_eq!(fp1, fp2);
        assert_ne!(fp1, fp3);
        assert_eq!(fp1.len(), 16);
        assert!(fp1.bytes().all(|b| b.is_ascii_hexdigit()));
        assert!(!fp1.contains("user_2abc123"));
    }

    #[test]
    fn pin_is_six_ascii_digits() {
        for _ in 0..20 {
            let pin = generate_pin().expect("os randomness");
            assert_eq!(pin.len(), 6);
            assert!(pin.bytes().all(|b| b.is_ascii_digit()));
        }
    }

    #[test]
    fn hello_auth_accepts_valid_and_rejects_wrong_account_or_pin() {
        let server_nonce = random_nonce().expect("os randomness");
        let client_nonce = random_nonce().expect("os randomness");
        let client_id = Uuid::new_v4();
        let target_id = Uuid::new_v4();
        let now = 1_700_000_000_000;

        let alice = derive_account_key("user_alice");
        let bob = derive_account_key("user_bob");
        let alice_auth = HelloAuth {
            shared_key: &alice,
            domain: "auth",
            server_nonce: &server_nonce,
            client_nonce: &client_nonce,
            client_id,
            timestamp_ms: now,
        };
        let bob_auth = HelloAuth { shared_key: &bob, ..alice_auth };
        let tag = compute_hello_hmac(&alice_auth);
        assert!(verify_hello_hmac(&alice_auth, now, &tag));
        assert!(!verify_hello_hmac(&bob_auth, now, &tag));
        assert!(
            !verify_hello_hmac(&alice_auth, now + MAX_CLOCK_SKEW_MS + 1, &tag),
            "expired timestamp must be rejected"
        );

        let pin_ok = derive_pin_key(target_id, "482915");
        let pin_bad = derive_pin_key(target_id, "000000");
        let ok_auth = HelloAuth {
            shared_key: &pin_ok,
            domain: "pair",
            server_nonce: &server_nonce,
            client_nonce: &client_nonce,
            client_id,
            timestamp_ms: now,
        };
        let bad_auth = HelloAuth { shared_key: &pin_bad, ..ok_auth };
        let pair_tag = compute_hello_hmac(&ok_auth);
        assert!(verify_hello_hmac(&ok_auth, now, &pair_tag));
        assert!(!verify_hello_hmac(&bad_auth, now, &pair_tag));
    }

    #[test]
    fn envelope_rejects_tamper_replay_and_stale_timestamp() {
        let key = derive_session_key(&derive_account_key("user_1"), "s_nonce", "c_nonce");
        let now = 1_700_000_000_000;
        let payload = serde_json::json!({"cmd": "toggle"});
        let nonce = || random_nonce().expect("os randomness");
        let env = seal(&key, 1, &payload, now, nonce()).unwrap();

        let mut seen = HashSet::new();
        let decoded: serde_json::Value = open(&key, &env, 1, now, &mut seen).unwrap();
        assert_eq!(decoded, payload);

        // Replay with same nonce or older seq fails.
        assert_eq!(open::<serde_json::Value>(&key, &env, 2, now, &mut seen), Err(AuthError::ReplaySequence));
        assert_eq!(open::<serde_json::Value>(&key, &env, 1, now, &mut seen), Err(AuthError::ReplayNonce));

        // Tampered payload fails HMAC.
        let mut tampered = env.clone();
        tampered.payload_json = r#"{"cmd":"next"}"#.into();
        tampered.nonce = nonce();
        assert_eq!(open::<serde_json::Value>(&key, &tampered, 1, now, &mut seen), Err(AuthError::InvalidMac));

        // Tampered MAC fails HMAC.
        let mut bad_mac = env.clone();
        bad_mac.nonce = nonce();
        bad_mac.mac = "00".repeat(32);
        assert_eq!(open::<serde_json::Value>(&key, &bad_mac, 1, now, &mut seen), Err(AuthError::InvalidMac));

        // Stale timestamp fails.
        let env2 = seal(&key, 2, &payload, now, nonce()).unwrap();
        assert_eq!(
            open::<serde_json::Value>(&key, &env2, 2, now + MAX_CLOCK_SKEW_MS + 1, &mut seen),
            Err(AuthError::TimestampExpired)
        );
    }
}
