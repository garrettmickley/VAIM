use anyhow::{anyhow, bail, ensure, Result};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD as B64, Engine};
use crypto_box::{PublicKey, SecretKey};
use ed25519_dalek::{Signature, Signer, SigningKey, VerifyingKey};
use rand::rngs::OsRng;
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::Write,
    path::Path,
};

pub fn encode(b: &[u8]) -> String {
    B64.encode(b)
}
fn key(s: &str) -> Result<[u8; 32]> {
    B64.decode(s)?
        .try_into()
        .map_err(|_| anyhow!("Invalid key length"))
}
pub fn token() -> String {
    encode(&rand::random::<[u8; 16]>())
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Identity {
    signing: [u8; 32],
    encryption: [u8; 32],
}
impl Default for Identity {
    fn default() -> Self {
        Self {
            signing: SigningKey::generate(&mut OsRng).to_bytes(),
            encryption: SecretKey::generate(&mut OsRng).to_bytes(),
        }
    }
}
impl Identity {
    pub fn card(&self, record: String, name: String) -> Card {
        Card {
            id: encode(
                SigningKey::from_bytes(&self.signing)
                    .verifying_key()
                    .as_bytes(),
            ),
            encryption: encode(SecretKey::from(self.encryption).public_key().as_bytes()),
            record,
            name,
        }
    }
    pub fn pack(&self, to: &Card, from: Card, body: Body) -> Result<Vec<u8>> {
        let plain = serde_json::to_vec(&(1u8, &to.id, Packet { from, body }))?;
        let mut signed = SigningKey::from_bytes(&self.signing)
            .sign(&plain)
            .to_bytes()
            .to_vec();
        signed.extend(plain);
        let boxed = PublicKey::from(key(&to.encryption)?)
            .seal(&mut OsRng, &signed)
            .map_err(|_| anyhow!("Encryption failed"))?;
        ensure!(boxed.len() < 30000, "Message too long");
        Ok(boxed)
    }
    pub fn unpack(&self, input: &[u8]) -> Result<Packet> {
        ensure!(input.len() < 30000, "Oversized packet");
        let raw = SecretKey::from(self.encryption)
            .unseal(input)
            .map_err(|_| anyhow!("Invalid envelope"))?;
        ensure!(raw.len() > 64, "Invalid packet");
        let (sig, payload) = raw.split_at(64);
        let (version, recipient, p): (u8, String, Packet) = serde_json::from_slice(payload)?;
        let my_key = SigningKey::from_bytes(&self.signing).verifying_key();
        ensure!(
            version == 1 && recipient == encode(my_key.as_bytes()),
            "Invalid recipient or version"
        );
        VerifyingKey::from_bytes(&key(&p.from.id)?)?
            .verify_strict(payload, &Signature::from_slice(sig)?)?;
        p.from.validate()?;
        Ok(p)
    }
}
#[derive(Clone, Serialize, Deserialize)]
pub struct Card {
    pub id: String,
    pub encryption: String,
    pub record: String,
    pub name: String,
}
impl Card {
    pub fn invite(&self) -> String {
        format!("vaim1.{}", encode(&serde_json::to_vec(self).unwrap()))
    }
    pub fn parse(s: &str) -> Result<Self> {
        ensure!(s.len() < 2048, "Invite too long");
        let card: Self = serde_json::from_slice(
            &B64.decode(
                s.trim()
                    .strip_prefix("vaim1.")
                    .ok_or_else(|| anyhow!("Paste a VAIM invite"))?,
            )?,
        )?;
        card.validate()?;
        Ok(card)
    }
    fn validate(&self) -> Result<()> {
        key(&self.id)?;
        key(&self.encryption)?;
        ensure!(
            !self.name.trim().is_empty() && self.name.len() <= 64,
            "Invalid screen name"
        );
        let _ = self
            .record
            .parse::<veilid_core::RecordKey>()
            .map_err(|_| anyhow!("Invalid invite address"))?;
        Ok(())
    }
}
#[derive(Clone, Default, Serialize, Deserialize)]
pub struct Style {
    pub color: usize,
    pub font: usize,
    pub bold: bool,
    pub italic: bool,
}
#[derive(Clone, Serialize, Deserialize)]
pub struct Note {
    pub id: String,
    pub text: String,
    pub style: Style,
    pub auto: bool,
}
#[derive(Clone, Serialize, Deserialize)]
pub enum Body {
    Request,
    Accept,
    Ping,
    Presence {
        away: Option<String>,
        profile: String,
        style: Style,
        icon: usize,
    },
    Chat(Note),
    Ack(String),
    Bye,
}
#[derive(Serialize, Deserialize)]
pub struct Packet {
    pub from: Card,
    pub body: Body,
}
#[derive(Clone, Serialize, Deserialize)]
pub struct Buddy {
    pub card: Card,
    pub group: String,
    pub accepted: bool,
}
#[derive(Default, Serialize, Deserialize)]
pub struct Settings {
    pub identity: Identity,
    pub name: String,
    pub profile: String,
    pub profile_style: Style,
    pub icon: usize,
    pub buddies: BTreeMap<String, Buddy>,
    pub blocked: BTreeSet<String>,
    pub requests: BTreeMap<String, Card>,
    pub away: BTreeMap<String, String>,
    pub muted: bool,
    pub style: Style,
}
impl Settings {
    pub fn load(path: &Path) -> Result<Self> {
        match fs::read(path) {
            Ok(b) => Ok(serde_json::from_slice(&b)?),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(e) => Err(e.into()),
        }
    }
    pub fn save(&self, path: &Path) -> Result<()> {
        let mut f = tempfile::NamedTempFile::new_in(
            path.parent()
                .ok_or_else(|| anyhow!("Missing profile directory"))?,
        )?;
        serde_json::to_writer(&mut f, self)?;
        f.flush()?;
        f.as_file().sync_all()?;
        f.persist(path)?;
        Ok(())
    }
    pub fn add(&mut self, card: Card, group: &str, accepted: bool) -> Result<()> {
        if self.blocked.contains(&card.id) {
            bail!("Unblock this buddy first")
        }
        self.buddies.insert(
            card.id.clone(),
            Buddy {
                card,
                group: group.trim().to_owned(),
                accepted,
            },
        );
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn invites_and_private_messages_round_trip() {
        let a = Identity::default();
        let b = Identity::default();
        let record = format!("VLD0:{}", encode(&[1; 32]));
        let alice = a.card(record.clone(), "Sam".into());
        let bob = b.card(record, "Sam".into());
        assert_ne!(alice.id, bob.id);
        assert_eq!(Card::parse(&bob.invite()).unwrap().id, bob.id);
        let mut bytes = a.pack(&bob, alice.clone(), Body::Ping).unwrap();
        assert_eq!(b.unpack(&bytes).unwrap().from.id, alice.id);
        assert!(a.unpack(&bytes).is_err());
        bytes[20] ^= 1;
        assert!(b.unpack(&bytes).is_err());
        let forged = a.pack(&bob, bob.clone(), Body::Ping).unwrap();
        assert!(b.unpack(&forged).is_err());
    }
    #[test]
    fn corrupt_profile_is_not_replaced() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("profile.json");
        fs::write(&path, b"broken").unwrap();
        assert!(Settings::load(&path).is_err());
        assert_eq!(fs::read(path).unwrap(), b"broken");
    }
}
