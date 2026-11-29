use crate::{
    buddy_icons::{decode, MAX_ICON_BYTES},
    model::{encode, Body},
};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD as B64, Engine};
use sha2::{Digest, Sha256};
use std::{
    collections::HashMap,
    time::{Duration, Instant},
};

const RETRY_AFTER: Duration = Duration::from_secs(12);

pub fn fingerprint(bytes: &[u8]) -> String {
    encode(&Sha256::digest(bytes))
}

fn valid_hash(hash: &str) -> bool {
    hash.len() == 43 && B64.decode_slice(hash, &mut [0; 32]) == Ok(32)
}

pub(crate) fn original(encoded: &str) -> Option<Vec<u8>> {
    let limit = base64::encoded_len(MAX_ICON_BYTES, false)?;
    if encoded.is_empty() || encoded.len() > limit {
        return None;
    }
    B64.decode(encoded)
        .ok()
        .filter(|v| v.len() <= MAX_ICON_BYTES)
}

pub fn stored_hash(stored: Option<&str>) -> Option<String> {
    Some(fingerprint(&original(stored?)?))
}

pub fn reply(hash: &str, stored: Option<&str>) -> Option<Body> {
    let data = stored?;
    if !valid_hash(hash) || stored_hash(Some(data)).as_deref() != Some(hash) {
        return None;
    }
    Some(Body::IconData {
        hash: hash.to_owned(),
        data: data.to_owned(),
    })
}

enum Transfer {
    Requested(Instant),
    Ready(Vec<u8>),
    Invalid,
}

struct PeerIcon {
    hash: String,
    transfer: Transfer,
}

#[derive(Default)]
pub struct IconTransfers {
    peers: HashMap<String, PeerIcon>,
}

impl IconTransfers {
    /// Presence heartbeats double as the retry clock when a request or reply is lost.
    pub fn advertise(&mut self, id: &str, hash: Option<&str>, now: Instant) -> Option<Body> {
        let Some(hash) = hash.filter(|hash| valid_hash(hash)) else {
            self.forget(id);
            return None;
        };
        if let Some(peer) = self.peers.get_mut(id).filter(|p| p.hash == hash) {
            if let Transfer::Requested(last) = &mut peer.transfer {
                if now.saturating_duration_since(*last) >= RETRY_AFTER {
                    *last = now;
                    return Some(Body::IconRequest(hash.to_owned()));
                }
            }
            return None;
        }
        self.peers.insert(
            id.to_owned(),
            PeerIcon {
                hash: hash.to_owned(),
                transfer: Transfer::Requested(now),
            },
        );
        Some(Body::IconRequest(hash.to_owned()))
    }

    pub fn receive(&mut self, id: &str, hash: &str, data: &str) -> bool {
        let Some(peer) = self.peers.get_mut(id) else {
            return false;
        };
        if peer.hash != hash || !matches!(peer.transfer, Transfer::Requested(_)) {
            return false;
        }
        let Some(bytes) = original(data) else {
            return false;
        };
        if fingerprint(&bytes) != hash {
            return false;
        }
        if decode(&bytes).is_err() {
            // Fetching this same hash again would produce the same invalid image.
            peer.transfer = Transfer::Invalid;
            return false;
        }
        peer.transfer = Transfer::Ready(bytes);
        true
    }

    pub fn icon(&self, id: &str) -> Option<&[u8]> {
        match &self.peers.get(id)?.transfer {
            Transfer::Ready(bytes) => Some(bytes),
            _ => None,
        }
    }

    pub fn has_custom(&self, id: &str) -> bool {
        self.peers.contains_key(id)
    }

    pub fn forget(&mut self, id: &str) {
        self.peers.remove(id);
    }

    pub fn retain(&mut self, mut keep: impl FnMut(&str) -> bool) {
        self.peers.retain(|id, _| keep(id));
    }

    pub fn clear(&mut self) {
        self.peers.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepted_original_is_available_until_replaced_or_forgotten() {
        let mut transfers = IconTransfers::default();
        let now = Instant::now();
        let bytes = crate::buddy_icons::bundled(0).bytes;
        let stored = encode(bytes);
        let hash = stored_hash(Some(&stored)).unwrap();
        let Some(Body::IconRequest(request)) = transfers.advertise("Alice", Some(&hash), now)
        else {
            panic!("missing request");
        };
        let Some(Body::IconData { hash, data }) = reply(&request, Some(&stored)) else {
            panic!("missing reply");
        };
        assert!(transfers.receive("Alice", &hash, &data));
        assert_eq!(transfers.icon("Alice"), Some(bytes));
        assert!(!transfers.receive("Alice", &hash, &data));
        assert!(transfers
            .advertise("Alice", Some(&hash), now + RETRY_AFTER)
            .is_none());

        let next = fingerprint(crate::buddy_icons::bundled(1).bytes);
        assert!(transfers.advertise("Alice", Some(&next), now).is_some());
        assert!(transfers.icon("Alice").is_none());
        assert!(!transfers.receive("Alice", &hash, &data));
        transfers.advertise("Bob", Some(&hash), now);
        transfers.retain(|id| id == "Bob");
        assert!(!transfers.has_custom("Alice"));
        assert!(transfers.has_custom("Bob"));
        transfers.clear();
        assert!(!transfers.has_custom("Bob"));
    }

    #[test]
    fn transfers_reject_unrequested_images_and_retry_lost_replies() {
        let mut transfers = IconTransfers::default();
        let now = Instant::now();
        let invalid = encode(b"not a picture");
        let hash = fingerprint(b"not a picture");

        assert!(!transfers.receive("buddy", &hash, &invalid));
        assert!(transfers
            .advertise("buddy", Some("invalid hash"), now)
            .is_none());
        assert!(!transfers.has_custom("buddy"));
        assert!(matches!(transfers.advertise("buddy", Some(&hash), now),
            Some(Body::IconRequest(request)) if request == hash));
        assert!(transfers.advertise("buddy", Some(&hash), now).is_none());
        assert!(!transfers.receive("buddy", &hash, "wrong data"));
        assert!(!transfers.receive("buddy", &hash, &encode(b"different bytes")));
        assert!(!transfers.receive("other buddy", &hash, &invalid));
        assert!(transfers
            .advertise("buddy", Some(&hash), now + RETRY_AFTER)
            .is_some());

        assert!(!transfers.receive("buddy", &hash, &invalid));
        assert!(transfers.icon("buddy").is_none());
        assert!(transfers
            .advertise("buddy", Some(&hash), now + 2 * RETRY_AFTER)
            .is_none());
        let replacement = fingerprint(b"next");
        assert!(transfers
            .advertise("buddy", Some(&replacement), now)
            .is_some());
        assert!(!transfers.receive("buddy", &hash, &invalid));
        assert!(transfers.advertise("buddy", None, now).is_none());
        assert!(!transfers.has_custom("buddy"));
    }

    #[test]
    fn stored_payloads_are_bounded_and_served_only_for_the_current_hash() {
        let max = vec![0xa5; MAX_ICON_BYTES];
        let encoded = encode(&max);
        let current = fingerprint(&max);
        assert!(matches!(reply(&current, Some(&encoded)),
            Some(Body::IconData { hash, data }) if hash == current && data == encoded));
        assert!(reply(&fingerprint(b"previous"), Some(&encoded)).is_none());
        assert!(reply(&current, None).is_none());
        assert!(stored_hash(Some("")).is_none());
        assert!(stored_hash(Some(&encode(&vec![1; MAX_ICON_BYTES + 1]))).is_none());
    }
}
