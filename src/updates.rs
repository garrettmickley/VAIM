//! The publisher signs the exact manifest bytes. A download may only reach a
//! native installer after its length and SHA-256 match that signed manifest.
use anyhow::{bail, ensure, Context, Result};
use base64::{engine::general_purpose::STANDARD, Engine};
use ed25519_dalek::{Signature, VerifyingKey};
use semver::Version;
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs,
    io::{Read, Seek, Write},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::OnceLock,
};
use tempfile::TempDir;

const MAX_PACKAGE: u64 = 256 * 1024 * 1024;
pub const FEED: Option<&str> = option_env!("VAIM_UPDATE_FEED");
const PUBLIC_KEY: Option<&str> = option_env!("VAIM_UPDATE_PUBLIC_KEY");
pub fn configured() -> bool {
    FEED.is_some_and(|v| !v.is_empty()) && PUBLIC_KEY.is_some_and(|v| !v.is_empty())
}

#[derive(Deserialize)]
struct Envelope {
    payload: String,
    signature: String,
}
#[derive(Deserialize)]
struct Release {
    version: String,
    packages: BTreeMap<String, Package>,
}
#[derive(Clone, Deserialize)]
struct Package {
    url: String,
    sha256: String,
    size: u64,
}
#[derive(Clone)]
pub struct Offer {
    pub version: String,
    package: Package,
}

fn https(address: &str) -> Result<()> {
    let url = url::Url::parse(address)?;
    ensure!(
        url.scheme() == "https"
            && url.host().is_some()
            && url.username().is_empty()
            && url.password().is_none(),
        "Invalid HTTPS update address"
    );
    Ok(())
}

fn curl() -> Result<PathBuf> {
    #[cfg(windows)]
    {
        // GetSystemDirectoryW avoids resolving a downloader from the working directory.
        use std::{ffi::OsString, os::windows::ffi::OsStringExt};
        use windows_sys::Win32::System::SystemInformation::GetSystemDirectoryW;
        let mut path = [0u16; 1024];
        let n = unsafe { GetSystemDirectoryW(path.as_mut_ptr(), path.len() as u32) } as usize;
        ensure!(
            n > 0 && n < path.len(),
            "Windows system directory unavailable"
        );
        Ok(PathBuf::from(OsString::from_wide(&path[..n])).join("curl.exe"))
    }
    #[cfg(not(windows))]
    {
        Ok(PathBuf::from("/usr/bin/curl"))
    }
}

fn download(address: &str, limit: u64, out: &mut dyn Write) -> Result<u64> {
    https(address)?;
    let mut cmd = Command::new(curl()?);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000);
    }
    let mut child = cmd
        .args([
            "--disable",
            "--globoff",
            "--proto",
            "=https",
            "--proto-redir",
            "=https",
            "--location",
            "--max-redirs",
            "5",
            "--fail",
            "--silent",
            "--connect-timeout",
            "10",
            "--max-time",
            if limit <= 65536 { "30" } else { "600" },
            "--",
            address,
        ])
        .stdout(Stdio::piped())
        .spawn()
        .context("Could not start the system downloader")?;
    let copied = std::io::copy(&mut child.stdout.take().unwrap().take(limit + 1), out);
    if !matches!(copied, Ok(n) if n <= limit) {
        let _ = child.kill();
    }
    let status = child.wait()?;
    let count = copied?;
    ensure!(
        count <= limit && status.success(),
        "Download incomplete or unavailable"
    );
    Ok(count)
}

fn target() -> Result<String> {
    let arch = std::env::consts::ARCH;
    #[cfg(target_os = "linux")]
    {
        let os = fs::read_to_string("/etc/os-release")?;
        let field = |prefix| {
            os.lines()
                .find_map(|s| s.strip_prefix(prefix))
                .unwrap_or("")
                .trim_matches('"')
        };
        return Ok(format!("{}-{}-{arch}", field("ID="), field("VERSION_ID=")));
    }
    #[cfg(not(target_os = "linux"))]
    Ok(format!("{}-{arch}", std::env::consts::OS))
}

fn select(bytes: &[u8], public: &str, current: &str, target: &str) -> Result<Option<Offer>> {
    let envelope: Envelope = serde_json::from_slice(bytes)?;
    let payload = STANDARD.decode(envelope.payload)?;
    let key: [u8; 32] = STANDARD
        .decode(public)?
        .try_into()
        .map_err(|_| anyhow::anyhow!("Invalid release key"))?;
    VerifyingKey::from_bytes(&key)?
        .verify_strict(
            &payload,
            &Signature::from_slice(&STANDARD.decode(envelope.signature)?)?,
        )
        .context("Release signature verification failed")?;
    let mut release: Release = serde_json::from_slice(&payload)?;
    if Version::parse(&release.version)?
        .cmp_precedence(&Version::parse(current)?)
        .is_le()
    {
        return Ok(None);
    }
    let Some(package) = release.packages.remove(target) else {
        return Ok(None);
    };
    https(&package.url)?;
    ensure!(
        (1..=MAX_PACKAGE).contains(&package.size) && hex::decode(&package.sha256)?.len() == 32,
        "Invalid release package metadata"
    );
    Ok(Some(Offer {
        version: release.version,
        package,
    }))
}

pub fn check() -> Result<Option<Offer>> {
    ensure!(configured(), "This build has no update feed configured");
    let mut bytes = Vec::new();
    download(FEED.unwrap(), 65536, &mut bytes)?;
    select(
        &bytes,
        PUBLIC_KEY.unwrap(),
        env!("CARGO_PKG_VERSION"),
        &target()?,
    )
}

fn verify_file(file: &mut fs::File, package: &Package) -> Result<()> {
    ensure!(
        file.metadata()?.len() == package.size,
        "Update size mismatch"
    );
    file.rewind()?;
    let mut hash = Sha256::new();
    std::io::copy(file, &mut hash)?;
    ensure!(
        hex::encode(hash.finalize()).eq_ignore_ascii_case(&package.sha256),
        "Update checksum mismatch"
    );
    Ok(())
}

pub struct Installed {
    program: PathBuf,
}
static RESTART: OnceLock<Installed> = OnceLock::new();
pub fn schedule_restart(installed: Installed) {
    let _ = RESTART.set(installed);
}
pub fn restart() -> Result<()> {
    let Some(installed) = RESTART.get() else {
        return Ok(());
    };
    #[cfg(windows)]
    {
        let dir = std::env::current_exe()?
            .parent()
            .context("Missing install directory")?
            .to_owned();
        Command::new(&installed.program)
            .args([
                "/SILENT",
                "/SP-",
                "/NORESTART",
                "/NORESTARTAPPLICATIONS",
                "/VAIMUPDATE=1",
            ])
            .arg(format!("/DIR={}", dir.display()))
            .spawn()
            .context("Could not launch VAIM setup")?;
    }
    #[cfg(not(windows))]
    {
        Command::new(&installed.program)
            .spawn()
            .context("Could not reopen VAIM")?;
    }
    Ok(())
}

pub fn install(offer: Offer) -> Result<Installed> {
    let executable = std::env::current_exe()?;
    #[cfg(windows)]
    let stage = {
        let cache = directories::ProjectDirs::from("org", "VAIM", "VAIM")
            .context("No local cache directory")?
            .cache_dir()
            .join("updates");
        fs::create_dir_all(&cache)?;
        tempfile::Builder::new()
            .prefix("release-")
            .tempdir_in(cache)?
    };
    #[cfg(not(windows))]
    let stage = tempfile::tempdir()?;
    let name = match std::env::consts::OS {
        "macos" => "VAIM.zip",
        "windows" => "VAIM-Setup.exe",
        "linux" if target()?.starts_with("fedora-") => "vaim.rpm",
        "linux" => "vaim.deb",
        _ => bail!("Unsupported update platform"),
    };
    let path = stage.path().join(name);
    let mut file = fs::File::create_new(&path)?;
    download(&offer.package.url, offer.package.size, &mut file)?;
    verify_file(&mut file, &offer.package)?;
    drop(file);
    apply(&executable, &path, stage, &offer.version)
}

#[cfg(target_os = "macos")]
fn apply(executable: &Path, package: &Path, _stage: TempDir, version: &str) -> Result<Installed> {
    use std::{ffi::CString, os::unix::ffi::OsStrExt};
    let app = executable
        .ancestors()
        .nth(3)
        .context("Missing application bundle")?;
    ensure!(
        app.extension().is_some_and(|x| x == "app")
            && executable == app.join("Contents/MacOS/vaim"),
        "Run VAIM from its installed application bundle"
    );
    let beside = tempfile::Builder::new()
        .prefix(".vaim-update-")
        .tempdir_in(app.parent().context("Missing Applications directory")?)
        .context("VAIM needs write access to the folder containing its app")?;
    ensure!(
        Command::new("/usr/bin/ditto")
            .args(["-x", "-k"])
            .arg(package)
            .arg(beside.path())
            .status()?
            .success(),
        "Could not unpack VAIM"
    );
    let new = beside.path().join("VAIM.app");
    ensure!(
        Command::new("/usr/bin/codesign")
            .args(["--verify", "--strict", "--deep"])
            .arg(&new)
            .status()?
            .success(),
        "Invalid macOS bundle signature"
    );
    let output = Command::new(new.join("Contents/MacOS/vaim"))
        .arg("--version")
        .output()?;
    ensure!(
        output.status.success()
            && String::from_utf8_lossy(&output.stdout).trim() == format!("VAIM {version}"),
        "Unexpected VAIM version in the Mac package"
    );
    let old_path = CString::new(app.as_os_str().as_bytes())?;
    let new_path = CString::new(new.as_os_str().as_bytes())?;
    // Both bundles are on the same volume. Until this exchange succeeds the
    // original app remains intact, including if the process is interrupted.
    if unsafe { libc::renamex_np(old_path.as_ptr(), new_path.as_ptr(), libc::RENAME_SWAP) } != 0 {
        return Err(std::io::Error::last_os_error()).context("Could not replace VAIM");
    }
    Ok(Installed {
        program: executable.to_owned(),
    })
}

#[cfg(windows)]
fn apply(_: &Path, package: &Path, stage: TempDir, _: &str) -> Result<Installed> {
    let destination = stage
        .path()
        .parent()
        .context("Missing update cache")?
        .join("VAIM-Setup.exe");
    fs::rename(package, &destination).context("Could not stage the verified installer")?;
    Ok(Installed {
        program: destination,
    })
}

#[cfg(target_os = "linux")]
fn apply(executable: &Path, package: &Path, _stage: TempDir, _: &str) -> Result<Installed> {
    ensure!(
        executable == Path::new("/usr/bin/vaim"),
        "Run the installed VAIM package to update"
    );
    let mut cmd = Command::new("/usr/bin/pkexec");
    if package.extension().is_some_and(|s| s == "rpm") {
        cmd.args(["/usr/bin/dnf", "-y", "install"]);
    } else {
        cmd.args(["/usr/bin/apt-get", "-y", "install"]);
    }
    ensure!(
        cmd.arg(package)
            .status()
            .context("Could not open the system package installer")?
            .success(),
        "Package installation was cancelled or failed"
    );
    Ok(Installed {
        program: executable.to_owned(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use ed25519_dalek::{Signer, SigningKey};
    use serde_json::json;
    fn signed(version: &str) -> (Vec<u8>, String) {
        let key = SigningKey::generate(&mut rand::rngs::OsRng);
        let payload = serde_json::to_vec(&json!({"version":version,"packages":{"macos-aarch64":{
            "url":"https://example.org/vaim.zip","size":5,"sha256":hex::encode(Sha256::digest(b"hello"))}}})).unwrap();
        let sig = key.sign(&payload);
        let bytes = serde_json::to_vec(&json!({"payload":STANDARD.encode(payload),"signature":STANDARD.encode(sig.to_bytes())})).unwrap();
        (bytes, STANDARD.encode(key.verifying_key().as_bytes()))
    }

    #[test]
    fn offers_only_newer_authenticated_releases_for_this_platform() {
        let (bytes, key) = signed("1.0.0-beta.10");
        let offer = select(&bytes, &key, "1.0.0-beta.9", "macos-aarch64")
            .unwrap()
            .unwrap();
        assert!(select(&bytes, &key, "1.0.0", "macos-aarch64")
            .unwrap()
            .is_none());
        assert!(select(&bytes, &key, "1.0.0-beta.10", "macos-aarch64")
            .unwrap()
            .is_none());
        assert!(select(&bytes, &key, "1.0.0-beta.9", "windows-x86_64")
            .unwrap()
            .is_none());
        let mut forged: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        forged["payload"] = json!(STANDARD.encode(b"{}"));
        assert!(select(
            &serde_json::to_vec(&forged).unwrap(),
            &key,
            "1.0.0-beta.9",
            "macos-aarch64"
        )
        .is_err());
        let mut file = tempfile::tempfile().unwrap();
        file.write_all(b"hello").unwrap();
        verify_file(&mut file, &offer.package).unwrap();
        file.rewind().unwrap();
        file.write_all(b"other").unwrap();
        assert!(verify_file(&mut file, &offer.package).is_err());
        file.set_len(2).unwrap();
        assert!(verify_file(&mut file, &offer.package).is_err());
    }

    #[cfg(target_os = "macos")]
    #[test]
    #[ignore = "requires a packaged VAIM macOS ZIP and signed feed fixture"]
    fn installs_signed_mac_release_into_disposable_application() {
        let local = |name| std::env::var(name).unwrap();
        let zip = PathBuf::from(local("VAIM_TEST_ZIP"));
        let (feed, key) = (
            fs::read(local("VAIM_TEST_FEED")).unwrap(),
            local("VAIM_TEST_PUBLIC_KEY"),
        );
        let offer = select(&feed, &key, "0.0.0", &target().unwrap())
            .unwrap()
            .unwrap();
        verify_file(&mut fs::File::open(&zip).unwrap(), &offer.package).unwrap();
        let dir = tempfile::tempdir().unwrap();
        let original = dir.path().join("VAIM.app/Contents/MacOS/vaim");
        fs::create_dir_all(original.parent().unwrap()).unwrap();
        fs::write(&original, "original").unwrap();
        assert!(apply(
            &original,
            &zip,
            tempfile::tempdir().unwrap(),
            "wrong version"
        )
        .is_err());
        assert_eq!(fs::read(&original).unwrap(), b"original");
        let done = apply(
            &original,
            &zip,
            tempfile::tempdir().unwrap(),
            &offer.version,
        )
        .unwrap();
        let output = Command::new(done.program)
            .arg("--version")
            .output()
            .unwrap();
        assert!(output.status.success());
        assert_eq!(
            String::from_utf8(output.stdout).unwrap().trim(),
            format!("VAIM {}", offer.version)
        );
    }
}
