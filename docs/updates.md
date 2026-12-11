# Ship an in-app update

A release has a signed JSON file at a permanent HTTPS address and one installer per supported system. The installed app checks the file at startup and hourly. The publisher selects the release by publishing the signed file after the packages are available. Beta.5 is the first updater-enabled release. An installed beta.5 copy can receive beta.6 through this channel. Distribute the six matching packages on [GitHub Releases](https://github.com/garrettmickley/VAIM/releases) and mirror them in the versioned tester Drive folder. Installed copies check the signed GitHub feed.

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

The production channel currently signs on the release Mac. The repository stores the public verification key in `VAIM_UPDATE_PUBLIC_KEY`. To offer another release with this setup, follow **Publish each release manually** below. Use the exact public download URLs from the published release. GitHub changes the tilde in prerelease RPM filenames to a period.

## Optional signing in GitHub Actions

The announcement workflow lives in `.github/workflows/update-feed.yml` in the VAIM repository. Set the repository variable `VAIM_UPDATE_PUBLIC_KEY` to the public key embedded in the builds. To switch from local signing to Actions signing, store the matching private PEM in the repository Actions secret `VAIM_RELEASE_KEY`. Keep access to the repository's release and workflow settings limited to maintainers.

Attach tested installers to a draft GitHub Release and click **Publish release**. The workflow signs the packages present in that release and commits the feed. VAIM picks it up on its next check. To add another platform, attach its package to that release and run **Announce VAIM release** with the same tag. The desktop tag workflow calls the announcement workflow directly after publishing a release. The manual signing steps below also work if you prefer keeping the release key offline.

## Publish each release manually

1. Set the new application version, update the packaging version fields, build and test the installers, and collect this release’s verified packages in their own directory. The updater compares semantic versions, including beta numbers. An existing installation only offers a strictly newer version.
2. Upload the packages to a GitHub Release with a versioned tag such as `v1.0.0-beta.6`. Publish the release and copy each installer’s direct download URL. The Windows update payload is the Inno Setup EXE, and the Mac payload is the ZIP containing VAIM.app. Linux uses the matching system package.
3. Sign the release using one `--package TARGET FILE HTTPS_URL` for each platform ready to receive the update. Use the public asset names and exact files that passed installation checks. For reference, this command reproduces the six entries in the beta.6 feed using the files in `dist/1.0.0-beta.6/`. It writes a candidate manifest in `dist/` so the tester folder contains only installers and ZIPs.

   ```sh
   version=1.0.0-beta.6
   packages="dist/$version"
   base="https://github.com/garrettmickley/VAIM/releases/download/v$version"
   rpm=vaim-1.0.0.beta.6-1.fc44.x86_64.rpm
   python3 packaging/update-feed.py --key .release-keys/vaim-release.pem \
     --version "$version" --output "dist/$version-feed-candidate.json" \
     --package macos-aarch64 "$packages/VAIM-macOS-arm64.zip" "$base/VAIM-macOS-arm64.zip" \
     --package macos-x86_64 "$packages/VAIM-macOS-x86_64.zip" "$base/VAIM-macOS-x86_64.zip" \
     --package windows-x86_64 "$packages/VAIM-Windows-Setup.exe" "$base/VAIM-Windows-Setup.exe" \
     --package ubuntu-24.04-aarch64 "$packages/VAIM-linux-arm64-1.deb" "$base/VAIM-linux-arm64-1.deb" \
     --package ubuntu-24.04-x86_64 "$packages/VAIM-linux-amd64-1.deb" "$base/VAIM-linux-amd64-1.deb" \
     --package fedora-44-x86_64 "$packages/$rpm" "$base/$rpm"
   ```

   For a new release, substitute its version, filenames, and URLs. When adding a platform to an existing release, include every previously offered platform in the new manifest. For a Debian packaging revision built with the same executable, give the revised package its own download URL. Keep the previous URL available for clients that already received an offer. Beta.6 uses Debian revision `1.0.0~beta.6-1` for Ubuntu. Installed beta.6 clients already report the current app version and can install a package revision manually.

4. Download the public assets without signing in and compare their byte counts and SHA-256 checksums with the signed entries. Copy the verified manifest to the repository root, commit `latest.json`, and push it to `main`. This change makes the update visible. To recover from a faulty release, stop offering it in the feed and ship a corrected build with a higher version. Changing the feed does not downgrade installations.
5. Fetch the [production feed](https://raw.githubusercontent.com/garrettmickley/VAIM/main/latest.json) without credentials. The raw URL can briefly serve its cached copy after a push. Confirm the signature, version, target list, and downloads through that URL before notifying testers.
6. For releases after beta.5, open a previous updater-enabled copy and choose **My VAIM → Check for updates…**. Verify the offered version, accept, and confirm the restarted app shows the new version and opens the existing profile. Repeat on each shipped platform.

A failed automatic check retries after 15 minutes. A manual check shows connection or verification errors. A Mac installation needs write access to its enclosing folder. For a non-admin Mac user, install the bootstrap copy in the user's Applications folder. On Linux, the system installer requests authorization. VAIM's profile is stored separately from the installed program.
