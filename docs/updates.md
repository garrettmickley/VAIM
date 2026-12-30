# Ship an in-app update

VAIM publishes installers and release notes exclusively on [GitHub Releases](https://github.com/garrettmickley/VAIM/releases). Maintain the changelog in [CHANGELOG.md](../CHANGELOG.md). The [desktop workflow](../.github/workflows/desktop.yml) copies the first version entry into the release notes when you push a version tag.

Share the tagged GitHub release page with testers and link to [the changelog on GitHub](https://github.com/garrettmickley/VAIM/blob/main/CHANGELOG.md) for the full history. In-app updates are a separate step. After verifying the published packages, sign and publish `latest.json` on `main`. VAIM checks that file at startup and hourly, starting with beta.5.

## Set up the release channel once

1. VAIM uses one public repository, `garrettmickley/VAIM`. The source and signed feed live on `main`, and GitHub Releases holds the installers. The production feed address is `https://raw.githubusercontent.com/garrettmickley/VAIM/main/latest.json`.
2. For the original checkout, use the existing key in `.release-keys/vaim-release.pem` for all signing commands below. When establishing a new channel with its own trust key, create an Ed25519 release key with OpenSSL 3. Keep the private key outside the source tree in a protected location and make a secure backup. Installations trust the public half of this key. This key is separate from users’ Veilid identities.

   ```sh
   umask 077
   openssl genpkey -algorithm ED25519 -out "$HOME/vaim-release.pem"
   ```

   Run the generation command once with a new filename. OpenSSL can overwrite an existing key.

3. Set the two public build settings before compiling any distributable copy. Use the same settings for future releases, including the first version after beta. GitHub Actions sets the production feed address in the desktop workflow and reads the public key from the repository variable. For Docker builds, pass both names with `--build-arg`.

   ```sh
   export VAIM_UPDATE_FEED='https://raw.githubusercontent.com/garrettmickley/VAIM/main/latest.json'
   export VAIM_UPDATE_PUBLIC_KEY="$(python3 packaging/update-feed.py --public-key --key .release-keys/vaim-release.pem)"
   cargo build --release --locked
   ```

The production channel currently signs on the release Mac. The repository stores the public verification key in `VAIM_UPDATE_PUBLIC_KEY`. Follow [Publish a release and sign the feed locally](#publish-a-release-and-sign-the-feed-locally) below. Use the exact public download URLs from the published release. GitHub changes the tilde in prerelease RPM filenames to a period.

## Optional signing in GitHub Actions

The announcement workflow lives in `.github/workflows/update-feed.yml` in the VAIM repository. Set the repository variable `VAIM_UPDATE_PUBLIC_KEY` to the public key embedded in the builds. To switch from local signing to Actions signing, store the matching private PEM in the repository Actions secret `VAIM_RELEASE_KEY`. Keep access to the repository's release and workflow settings limited to maintainers.

With Actions signing enabled, the desktop workflow calls the announcement workflow after publishing the GitHub release. It signs the packages and commits the feed. VAIM picks it up on its next check. To add another platform, attach its package to that release and run **Announce VAIM release** with the same tag.

## Publish a release and sign the feed locally

1. Update the application and packaging versions. Make the new version the first `##` heading in `CHANGELOG.md` and write the user-facing changes beneath it. The workflow takes everything after that heading up to the next `##` heading. Commit the version changes and changelog together. The updater compares semantic versions, including beta numbers, and only offers a newer version.
2. Push the matching tag, such as `v1.0.0-beta.8`. After the platform checks pass, GitHub Actions publishes the packages and notes on GitHub Releases. Check that the notes match the tagged changelog entry. Download the published assets into `dist/<version>/`, verify them against the GitHub checksums and copy each direct download URL. Use the Inno Setup EXE for Windows, the ZIP containing VAIM.app for Mac and the matching system package for Linux.
3. Sign the release using one `--package TARGET FILE HTTPS_URL` for each platform ready to receive the update. For reference, this command reproduces the six entries in the beta.8 feed using the files in `dist/1.0.0-beta.8/`. It writes the candidate manifest in `dist/` for verification before publication.

   ```sh
   version=1.0.0-beta.8
   packages="dist/$version"
   base="https://github.com/garrettmickley/VAIM/releases/download/v$version"
   rpm=vaim-1.0.0.beta.8-1.fc44.x86_64.rpm
   python3 packaging/update-feed.py --key .release-keys/vaim-release.pem \
     --version "$version" --output "dist/$version-feed-candidate.json" \
     --package macos-aarch64 "$packages/VAIM-macOS-arm64.zip" "$base/VAIM-macOS-arm64.zip" \
     --package macos-x86_64 "$packages/VAIM-macOS-x86_64.zip" "$base/VAIM-macOS-x86_64.zip" \
     --package windows-x86_64 "$packages/VAIM-Windows-Setup.exe" "$base/VAIM-Windows-Setup.exe" \
     --package ubuntu-24.04-aarch64 "$packages/VAIM-linux-arm64.deb" "$base/VAIM-linux-arm64.deb" \
     --package ubuntu-24.04-x86_64 "$packages/VAIM-linux-amd64.deb" "$base/VAIM-linux-amd64.deb" \
     --package fedora-44-x86_64 "$packages/$rpm" "$base/$rpm"
   ```

   For a new release, substitute its version, filenames, and URLs. When adding a platform to an existing release, include every previously offered platform in the new manifest. For a Debian packaging revision built with the same executable, give the revised package its own download URL. Keep the previous URL available for clients that already received an offer. For example, the revised Ubuntu packages for beta.6 used filenames ending in `-1.deb`. Beta.8 uses the standard filenames above.

4. Download the public assets without signing in and compare their byte counts and SHA-256 checksums with the signed entries. Copy the verified manifest to the repository root, commit `latest.json`, and push it to `main`. This change makes the update visible. To recover from a faulty release, stop offering it in the feed and ship a corrected build with a higher version. Changing the feed does not downgrade installations.
5. Fetch the [production feed](https://raw.githubusercontent.com/garrettmickley/VAIM/main/latest.json) without credentials. The raw URL can briefly serve its cached copy after a push. Confirm the signature, version, target list, and downloads through that URL before notifying testers.
6. For releases after beta.5, open a previous updater-enabled copy and choose **My VAIM → Check for updates…**. Verify the offered version, accept, and confirm the restarted app shows the new version and opens the existing profile. Repeat on each shipped platform.

A failed automatic check retries after 15 minutes. A manual check shows connection or verification errors. A Mac installation needs write access to its enclosing folder. For a non-admin Mac user, install the bootstrap copy in the user's Applications folder. On Linux, the system installer requests authorization. VAIM's profile is stored separately from the installed program.
