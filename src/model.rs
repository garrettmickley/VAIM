use anyhow::{anyhow, bail, ensure, Result};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD as B64, Engine};
use crypto_box::{PublicKey, SecretKey};
use ed25519_dalek::{Signature, Signer, SigningKey, VerifyingKey};
use rand::rngs::OsRng;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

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

#[derive(Clone, Serialize, Deserialize, zeroize::ZeroizeOnDrop)]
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
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Style {
    pub color: usize,
    pub font: usize,
    pub bold: bool,
    pub italic: bool,
}
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "StoredAwayMessage")]
pub struct AwayMessage {
    pub text: String,
    pub style: Style,
}

impl AwayMessage {
    pub fn into_auto_reply(self) -> Note {
        Note {
            id: token(),
            text: self.text,
            style: self.style,
            auto: true,
        }
    }
}

#[derive(Deserialize)]
#[serde(untagged)]
enum StoredAwayMessage {
    Plain(String),
    Formatted { text: String, style: Style },
}

impl From<StoredAwayMessage> for AwayMessage {
    fn from(stored: StoredAwayMessage) -> Self {
        match stored {
            StoredAwayMessage::Plain(text) => Self {
                text,
                style: Style::default(),
            },
            StoredAwayMessage::Formatted { text, style } => Self { text, style },
        }
    }
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Note {
    pub id: String,
    pub text: String,
    pub style: Style,
    pub auto: bool,
}
// Earlier clients always showed the selected numeric icon.
fn legacy_icon_visible() -> bool {
    true
}
fn omit_when_visible(value: &bool) -> bool {
    *value
}
#[derive(Clone, Serialize, Deserialize)]
pub enum Body {
    Request,
    Accept,
    Ping,
    Presence {
        away: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        away_style: Option<Style>,
        profile: String,
        style: Style,
        icon: usize,
        #[serde(
            default = "legacy_icon_visible",
            skip_serializing_if = "omit_when_visible"
        )]
        show_icon: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        icon_hash: Option<String>,
    },
    IconRequest(String),
    IconData {
        hash: String,
        data: String,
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
pub const DEFAULT_GROUP: &str = "Buddies";

pub type AddressOwner = (veilid_core::RecordKey, veilid_core::KeyPair);

#[derive(Default, Serialize, Deserialize)]
pub struct Settings {
    pub identity: Identity,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub address_owner: Option<AddressOwner>,
    pub name: String,
    pub profile: String,
    pub profile_style: Style,
    pub icon: usize,
    #[serde(
        default = "legacy_icon_visible",
        skip_serializing_if = "omit_when_visible"
    )]
    pub show_icon: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub custom_icon: Option<String>,
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub groups: BTreeSet<String>,
    pub buddies: BTreeMap<String, Buddy>,
    pub blocked: BTreeSet<String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub blocked_names: BTreeMap<String, String>,
    pub requests: BTreeMap<String, Card>,
    pub away: BTreeMap<String, AwayMessage>,
    pub muted: bool,
    pub style: Style,
}
impl Settings {
    pub fn published_custom_icon(&self) -> Option<&str> {
        self.custom_icon.as_deref().filter(|_| self.show_icon)
    }

    pub fn from_profile_bytes(bytes: &[u8]) -> Result<Self> {
        let mut profile: Self = serde_json::from_slice(bytes)?;
        // Older profiles only recorded group names on individual buddies.
        profile.groups.extend(
            profile
                .buddies
                .values()
                .filter(|b| b.group != DEFAULT_GROUP)
                .map(|b| b.group.clone()),
        );
        profile.groups.remove(DEFAULT_GROUP);
        Ok(profile)
    }

    pub fn create_group(&mut self, name: &str) -> Result<()> {
        let name = name.trim();
        ensure!(!name.is_empty(), "Enter a group name.");
        ensure!(
            name != DEFAULT_GROUP && self.groups.insert(name.to_owned()),
            "That group already exists."
        );
        Ok(())
    }

    pub fn delete_group(&mut self, name: &str) -> Result<()> {
        ensure!(name != DEFAULT_GROUP, "Buddies is your permanent group.");
        ensure!(self.groups.remove(name), "That group no longer exists.");
        for buddy in self.buddies.values_mut().filter(|b| b.group == name) {
            buddy.group = DEFAULT_GROUP.into();
        }
        Ok(())
    }

    pub fn add(&mut self, card: Card, group: &str, accepted: bool) -> Result<()> {
        if self.blocked.contains(&card.id) {
            bail!("Unblock this buddy first")
        }
        let group = group.trim();
        ensure!(!group.is_empty(), "Enter a group name.");
        if group != DEFAULT_GROUP {
            self.groups.insert(group.to_owned());
        }
        self.buddies.insert(
            card.id.clone(),
            Buddy {
                card,
                group: group.to_owned(),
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
    fn old_profiles_and_peers_keep_their_away_text_and_numeric_icon() {
        let settings = Settings {
            icon: 2,
            show_icon: true,
            ..Settings::default()
        };
        let mut legacy = serde_json::to_value(settings).unwrap();
        legacy["away"] = serde_json::json!({"Dinner": "Back at 8"});
        assert!(legacy.get("custom_icon").is_none());
        assert!(legacy.get("show_icon").is_none());
        let restored: Settings = serde_json::from_value(legacy).unwrap();
        assert_eq!(restored.icon, 2);
        assert!(restored.custom_icon.is_none());
        assert!(restored.show_icon);
        assert_eq!(
            restored.away["Dinner"],
            AwayMessage {
                text: "Back at 8".into(),
                style: Style::default(),
            }
        );
        let fresh: Settings =
            serde_json::from_value(serde_json::to_value(Settings::default()).unwrap()).unwrap();
        assert!(!fresh.show_icon);

        let presence = serde_json::json!({ "Presence": {
            "away": "Back at 8", "profile": "hi", "style": Style::default(), "icon": 2
        }});
        assert!(matches!(
            serde_json::from_value::<Body>(presence).unwrap(),
            Body::Presence {
                away: Some(text),
                away_style: None,
                icon: 2,
                show_icon: true,
                icon_hash: None,
                ..
            } if text == "Back at 8"
        ));

        #[derive(Deserialize)]
        enum AlphaBody {
            Presence {
                away: Option<String>,
                profile: String,
                style: Style,
                icon: usize,
            },
        }
        let new_presence = Body::Presence {
            away: Some("Back at 8".into()),
            away_style: Some(Style {
                bold: true,
                ..Default::default()
            }),
            profile: "hello".into(),
            style: Style::default(),
            icon: 2,
            show_icon: true,
            icon_hash: Some(crate::icon_transfer::fingerprint(b"my picture")),
        };
        let AlphaBody::Presence {
            away,
            profile,
            style,
            icon,
        } = serde_json::from_value(serde_json::to_value(new_presence).unwrap()).unwrap();
        assert_eq!(away.as_deref(), Some("Back at 8"));
        assert_eq!(profile, "hello");
        assert!(!style.bold);
        assert_eq!(icon, 2);
    }

    #[test]
    fn maximum_icon_data_round_trips_in_an_encrypted_packet() {
        let sender = Identity::default();
        let receiver = Identity::default();
        let record = format!("VLD0:{}", encode(&[7; 32]));
        let alice = sender.card(record.clone(), "Alice".into());
        let bob = receiver.card(record, "Bob".into());
        let bytes = vec![0xfe; crate::buddy_icons::MAX_ICON_BYTES];
        let expected = encode(&bytes);
        let hash = crate::icon_transfer::fingerprint(&bytes);
        let body = Body::IconData {
            hash: hash.clone(),
            data: expected.clone(),
        };
        let packet = sender.pack(&bob, alice, body).unwrap();
        assert!(matches!(receiver.unpack(&packet).unwrap().body,
            Body::IconData { hash: received, data } if received == hash && data == expected));
    }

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
}
