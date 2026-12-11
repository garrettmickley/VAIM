//! Version 1 fixes the KDF parameters and uses separate authenticated key slots.
use crate::model::Settings;
use anyhow::{anyhow, ensure, Context, Result};
use argon2::{Algorithm, Argon2, Params, Version};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD as B64, Engine};
use chacha20poly1305::{
    aead::{Aead, Payload},
    KeyInit, XChaCha20Poly1305,
};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::{Read, Write},
    path::Path,
};
use zeroize::Zeroizing;

const MAX_BACKUP_BYTES: u64 = 64 * 1024 * 1024;

type Secret = Zeroizing<[u8; 32]>;
#[derive(Clone, Serialize, Deserialize)]
struct Boxed {
    nonce: [u8; 24],
    data: Vec<u8>,
}
impl Boxed {
    fn seal(key: &Secret, label: &[u8], data: &[u8]) -> Result<Self> {
        let nonce: [u8; 24] = rand::random();
        let data = XChaCha20Poly1305::new((&**key).into())
            .encrypt(
                (&nonce).into(),
                Payload {
                    msg: data,
                    aad: label,
                },
            )
            .map_err(|_| anyhow!("Encryption failed"))?;
        Ok(Self { nonce, data })
    }
    fn open(&self, key: &Secret, label: &[u8]) -> Result<Zeroizing<Vec<u8>>> {
        let bytes = XChaCha20Poly1305::new((&**key).into())
            .decrypt(
                (&self.nonce).into(),
                Payload {
                    msg: &self.data,
                    aad: label,
                },
            )
            .map_err(|_| anyhow!("Unlock failed. Check your credentials and profile."))?;
        Ok(Zeroizing::new(bytes))
    }
}
#[derive(Clone, Serialize, Deserialize)]
struct Slots {
    salt: [u8; 16],
    password: Boxed,
    recovery: Boxed,
}
impl Slots {
    fn profile_aad(&self) -> Result<Vec<u8>> {
        Ok(serde_json::to_vec(&("VAIM profile v1", self))?)
    }
}
#[derive(Serialize, Deserialize)]
struct Envelope {
    vaim_vault: u8,
    slots: Slots,
    profile: Boxed,
}
pub struct Vault {
    key: Secret,
    slots: Slots,
}
pub enum Existing {
    New,
    Legacy(Settings),
    Locked,
}

fn derive(password: &str, salt: &[u8; 16]) -> Result<Secret> {
    let mut out = Secret::default();
    let params =
        Params::new(65536, 3, 1, Some(32)).map_err(|_| anyhow!("Invalid password parameters"))?;
    Argon2::new(Algorithm::Argon2id, Version::V0x13, params)
        .hash_password_into(password.as_bytes(), salt, &mut *out)
        .map_err(|_| anyhow!("Password derivation failed"))?;
    Ok(out)
}
pub fn inspect(path: &Path) -> Result<Existing> {
    let raw = match fs::read(path) {
        Ok(v) => Zeroizing::new(v),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Existing::New),
        Err(e) => return Err(e.into()),
    };
    #[derive(Deserialize)]
    struct Header {
        vaim_vault: Option<u8>,
    }
    if let Some(v) = serde_json::from_slice::<Header>(&raw)?.vaim_vault {
        ensure!(v == 1, "Unsupported VAIM profile version");
        serde_json::from_slice::<Envelope>(&raw)?;
        Ok(Existing::Locked)
    } else {
        Ok(Existing::Legacy(
            Settings::from_profile_bytes(&raw).context("Unreadable existing profile")?,
        ))
    }
}
impl Vault {
    pub fn create(password: &str) -> Result<(Self, Zeroizing<String>)> {
        let key = Secret::new(rand::random());
        let recovery = Secret::new(rand::random());
        let salt = rand::random();
        let slots = Slots {
            salt,
            password: Boxed::seal(&derive(password, &salt)?, b"password", &key[..])?,
            recovery: Boxed::seal(&recovery, b"recovery", &key[..])?,
        };
        Ok((
            Self { key, slots },
            Zeroizing::new(B64.encode(&recovery[..])),
        ))
    }
    pub fn unlock(path: &Path, credential: &str, recover: bool) -> Result<(Self, Settings)> {
        Self::decrypt(&fs::read(path)?, credential, recover)
    }
    fn decrypt(bytes: &[u8], credential: &str, recover: bool) -> Result<(Self, Settings)> {
        let env: Envelope = serde_json::from_slice(bytes)?;
        ensure!(env.vaim_vault == 1, "Unsupported VAIM profile version");
        let slots = env.slots;
        let raw = if recover {
            let mut recovery = Secret::default();
            let input = credential.trim();
            let decoded = Zeroizing::new(B64.decode(input).context("Invalid recovery key")?);
            ensure!(decoded.len() == 32, "Invalid recovery key");
            recovery.copy_from_slice(&decoded);
            slots.recovery.open(&recovery, b"recovery")?
        } else {
            slots
                .password
                .open(&derive(credential, &slots.salt)?, b"password")?
        };
        ensure!(raw.len() == 32, "Invalid profile key");
        let mut key = Secret::default();
        key.copy_from_slice(&raw);
        let settings =
            Settings::from_profile_bytes(&env.profile.open(&key, &slots.profile_aad()?)?)?;
        Ok((Self { slots, key }, settings))
    }
    pub fn change(&self, old: &str, new: &str) -> Result<Self> {
        let check = self
            .slots
            .password
            .open(&derive(old, &self.slots.salt)?, b"password")?;
        ensure!(check[..] == self.key[..], "Invalid profile key");
        let mut slots = self.slots.clone();
        slots.salt = rand::random();
        slots.password = Boxed::seal(&derive(new, &slots.salt)?, b"password", &self.key[..])?;
        Ok(Self {
            key: self.key.clone(),
            slots,
        })
    }
    pub fn save(&self, path: &Path, settings: &Settings) -> Result<()> {
        self.write(path, settings, false)
    }

    pub fn export_backup(&self, path: &Path, settings: &Settings) -> Result<()> {
        ensure!(
            settings.address_owner.is_some(),
            "Wait for VAIM to come online once before making your first backup."
        );
        self.write(path, settings, true)
    }

    pub fn restore_backup(
        source: &Path,
        destination: &Path,
        credential: &str,
        recovery: bool,
    ) -> Result<()> {
        let file = fs::File::open(source).context("Could not open the backup")?;
        ensure!(file.metadata()?.is_file(), "Choose a VAIM backup file.");
        let mut bytes = Vec::new();
        file.take(MAX_BACKUP_BYTES + 1).read_to_end(&mut bytes)?;
        ensure!(
            bytes.len() as u64 <= MAX_BACKUP_BYTES,
            "Backup exceeds the 64 MiB limit."
        );
        let (vault, settings) = Self::decrypt(&bytes, credential, recovery)?;
        ensure!(
            settings.address_owner.is_some(),
            "This file does not contain a portable VAIM address."
        );
        vault.write(destination, &settings, true)
    }

    fn write(&self, path: &Path, settings: &Settings, create_new: bool) -> Result<()> {
        let plain = Zeroizing::new(serde_json::to_vec(settings)?);
        let env = Envelope {
            vaim_vault: 1,
            slots: self.slots.clone(),
            profile: Boxed::seal(&self.key, &self.slots.profile_aad()?, &plain)?,
        };
        let mut tmp =
            tempfile::NamedTempFile::new_in(path.parent().context("Missing profile directory")?)?;
        serde_json::to_writer(&mut tmp, &env)?;
        tmp.flush()?;
        tmp.as_file().sync_all()?;
        let check: Envelope = serde_json::from_slice(&fs::read(tmp.path())?)?;
        ensure!(
            check.profile.open(&self.key, &check.slots.profile_aad()?)?[..] == plain[..],
            "Profile verification failed"
        );
        if create_new {
            ensure!(
                tmp.as_file().metadata()?.len() <= MAX_BACKUP_BYTES,
                "Backup exceeds the 64 MiB limit."
            );
            tmp.persist_noclobber(path).context(
                "Could not create the file. Choose a new location if a file already exists.",
            )?;
        } else {
            tmp.persist(path)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{AwayMessage, Identity, Style};
    #[test]
    fn backup_round_trip_and_failed_imports() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let source = dir.path().join("profile.vaimbackup");
        let destination = dir.path().join("restored.json");
        let public = crate::model::encode(&[7; 32]);
        let secret = crate::model::encode(&[9; 32]);
        let record = format!("VLD0:{public}");
        let mut profile = Settings {
            name: "Transfer test".into(),
            address_owner: Some((record.parse()?, format!("VLD0:{public}:{secret}").parse()?)),
            ..Default::default()
        };
        let friend = Identity::default().card(record, "Backup buddy".into());
        profile.add(friend, "Bandmates", true)?;
        profile.create_group("Empty group")?;
        let dinner = AwayMessage {
            text: "Back at 8".into(),
            style: Style {
                color: 2,
                font: 1,
                bold: true,
                italic: true,
            },
        };
        profile.away.insert("Dinner".into(), dinner.clone());
        {
            let mut original = tempfile::NamedTempFile::new_in(dir.path())?;
            original.write_all(crate::buddy_icons::bundled(2).bytes)?;
            profile.show_icon = true;
            profile.custom_icon = Some(crate::model::encode(&crate::buddy_icons::read_import(
                original.path(),
            )?));
        }
        let (vault, recovery) = Vault::create("my profile password")?;
        vault.export_backup(&source, &profile)?;
        let bytes = fs::read(&source)?;
        assert!(!String::from_utf8_lossy(&bytes).contains(&secret));
        assert!(!String::from_utf8_lossy(&bytes).contains("Bandmates"));
        assert!(!String::from_utf8_lossy(&bytes).contains(profile.custom_icon.as_deref().unwrap()));
        assert!(vault.export_backup(&source, &profile).is_err());
        assert_eq!(fs::read(&source)?, bytes);
        assert!(Vault::restore_backup(&source, &destination, "incorrect", false).is_err());
        let mut damaged: Envelope = serde_json::from_slice(&bytes)?;
        damaged.profile.data[0] ^= 1;
        let damaged_path = dir.path().join("damaged");
        fs::write(&damaged_path, serde_json::to_vec(&damaged)?)?;
        assert!(Vault::restore_backup(&damaged_path, &destination, &recovery, true).is_err());
        assert!(!destination.exists());
        Vault::restore_backup(&source, &destination, &recovery, true)?;
        let restored = Vault::unlock(&destination, "my profile password", false)?.1;
        assert_eq!(restored.away["Dinner"], dinner);
        assert!(restored.groups.contains("Empty group"));
        assert_eq!(
            serde_json::to_value(&restored)?,
            serde_json::to_value(&profile)?
        );
        let previous = fs::read(&destination)?;
        assert!(Vault::restore_backup(&source, &destination, &recovery, true).is_err());
        assert_eq!(fs::read(&destination)?, previous);
        Ok(())
    }

    #[test]
    fn restores_alpha_away_messages_and_all_four_icon_choices() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let (vault, key) = Vault::create("alpha password")?;
        let public = crate::model::encode(&[7; 32]);
        let secret = crate::model::encode(&[9; 32]);
        let mut alpha = Settings {
            show_icon: true,
            address_owner: Some((
                format!("VLD0:{public}").parse()?,
                format!("VLD0:{public}:{secret}").parse()?,
            )),
            ..Default::default()
        };
        let buddy = Identity::default().card(format!("VLD0:{public}"), "Seanald".into());
        alpha.add(buddy.clone(), "Bandmates", false)?;
        for (id, expected) in ["Air Mail", "Starfield", "Side B", "Diamond Key"]
            .iter()
            .enumerate()
        {
            alpha.icon = id;
            let mut json = serde_json::to_value(&alpha)?;
            json.as_object_mut().unwrap().remove("groups");
            json["away"] = serde_json::json!({"Dinner": "Back at 8"});
            assert!(json.get("custom_icon").is_none());
            assert!(json.get("show_icon").is_none());
            let legacy = dir.path().join("alpha.json");
            let plain = serde_json::to_vec(&json)?;
            fs::write(&legacy, &plain)?;
            assert!(
                matches!(inspect(&legacy)?, Existing::Legacy(p) if p.icon == id && p.custom_icon.is_none() && p.groups.contains("Bandmates"))
            );
            let backup = dir.path().join(format!("{id}.vaimbackup"));
            let destination = dir.path().join(format!("restored-{id}"));
            let envelope = Envelope {
                vaim_vault: 1,
                slots: vault.slots.clone(),
                profile: Boxed::seal(&vault.key, &vault.slots.profile_aad()?, &plain)?,
            };
            fs::write(&backup, serde_json::to_vec(&envelope)?)?;
            Vault::restore_backup(&backup, &destination, &key, true)?;
            let (_, prefs) = Vault::unlock(&destination, &key, true)?;
            assert!(prefs.groups.contains("Bandmates"));
            assert_eq!(prefs.buddies[&buddy.id].group, "Bandmates");
            assert!(prefs.custom_icon.is_none());
            assert!(prefs.show_icon);
            assert_eq!(crate::buddy_icons::bundled(prefs.icon).name, *expected);
            assert_eq!(prefs.away["Dinner"].text, "Back at 8");
            assert_eq!(prefs.away["Dinner"].style, Style::default());
        }
        Ok(())
    }

    #[test]
    fn migration_and_key_lifecycle() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("profile.json");
        let mut s = Settings {
            name: "migration-canary".into(),
            profile: "private-canary".into(),
            ..Default::default()
        };
        let address = format!("VLD0:{}", crate::model::encode(&[5; 32]));
        let me = s.identity.card(address.clone(), s.name.clone());
        let friend = Identity::default();
        let buddy = friend.card(address, "buddy-canary".into());
        s.add(buddy.clone(), "group-canary", true)?;
        let original = serde_json::to_vec(&s)?;
        fs::write(&path, &original)?;
        let Existing::Legacy(legacy) = inspect(&path)? else {
            panic!("expected legacy file")
        };
        let (v, recovery) = Vault::create("first long password")?;
        // Interrupt before confirmation/rename. The previous profile remains usable.
        assert_eq!(fs::read(&path)?, original);
        v.save(&path, &legacy)?;
        let cipher = fs::read_to_string(&path)?;
        for marker in [
            "migration-canary",
            "private-canary",
            "buddy-canary",
            "group-canary",
            "signing",
            "first long password",
            recovery.as_str(),
        ] {
            assert!(!cipher.contains(marker));
        }
        assert!(matches!(inspect(&path)?, Existing::Locked));
        assert!(Vault::unlock(&path, "wrong", false).is_err());
        assert_eq!(fs::read_to_string(&path)?, cipher);
        let (v, s) = Vault::unlock(&path, &recovery, true)?;
        assert_eq!(
            s.identity.card(me.record.clone(), s.name.clone()).invite(),
            me.invite()
        );
        assert!(s.buddies.contains_key(&buddy.id));
        let packet = friend.pack(&me, buddy.clone(), crate::model::Body::Ping)?;
        assert_eq!(s.identity.unpack(&packet)?.from.id, buddy.id);
        assert!(v.change("wrong", "second password").is_err());
        v.change("first long password", "second password")?
            .save(&path, &s)?;
        assert!(Vault::unlock(&path, "first long password", false).is_err());
        Vault::unlock(&path, "second password", false)?;
        Vault::unlock(&path, &recovery, true)?;
        let (replacement, new_key) = Vault::create("recovered password")?;
        replacement.save(&path, &s)?;
        assert!(Vault::unlock(&path, &recovery, true).is_err());
        assert!(Vault::unlock(&path, "second password", false).is_err());
        Vault::unlock(&path, &new_key, true)?;
        let mut damaged: Envelope = serde_json::from_slice(&fs::read(&path)?)?;
        damaged.profile.data[0] ^= 1;
        fs::write(&path, serde_json::to_vec(&damaged)?)?;
        assert!(Vault::unlock(&path, &new_key, true).is_err());
        fs::write(&path, b"broken")?;
        assert!(inspect(&path).is_err());
        assert_eq!(fs::read(&path)?, b"broken");
        Ok(())
    }
}
