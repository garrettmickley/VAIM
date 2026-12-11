# Ship an in-app update

A release has a signed JSON file at a permanent HTTPS address and one installer per supported system. The installed app checks the file at startup and hourly. The publisher selects the release by publishing the signed file after the packages are available. Testers with an earlier build install the first updater-enabled copy from their existing Drive link.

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
   export VAIM_UPDATE_PUBLIC_KEY="$(python3 packaging/update-feed.py --public-key --key "$HOME/vaim-release.pem")"
   cargo build --release --locked
   ```

The production channel currently signs on the release Mac. The repository stores the public verification key in `VAIM_UPDATE_PUBLIC_KEY`. To offer another release with this setup, follow **Publish each release manually** below. Use the exact public download URLs from the published release. GitHub changes the tilde in prerelease RPM filenames to a period.

## Automate GitHub announcements

The announcement workflow lives in `.github/workflows/update-feed.yml` in the VAIM repository. Set the repository variable `VAIM_UPDATE_PUBLIC_KEY` to the public key embedded in the builds. Store the matching private PEM in the repository Actions secret `VAIM_RELEASE_KEY`. Keep access to the repository's release and workflow settings limited to maintainers.

Attach tested installers to a draft GitHub Release and click **Publish release**. The workflow signs the packages present in that release and commits the feed. VAIM picks it up on its next check. To add another platform, attach its package to that release and run **Announce VAIM release** with the same tag. The desktop tag workflow calls the announcement workflow directly after publishing a release. The manual signing steps below also work if you prefer keeping the release key offline.

## Publish each release manually

1. Set the new application version, update the packaging version fields, build and test the installers, and collect this release’s verified packages in their own directory. The updater compares semantic versions, including beta numbers. An existing installation only offers a strictly newer version.
2. Upload the packages to a GitHub Release with a versioned tag such as `v1.0.0-beta.5`. Publish the release and copy each installer’s direct download URL. The Windows update payload is the Inno Setup EXE, and the Mac payload is the ZIP containing VAIM.app. Linux uses the matching system package.
3. Sign the release using one `--package TARGET FILE HTTPS_URL` for each platform ready to receive the update. Start with the platforms you have tested. This example covers Apple Silicon.

   ```sh
   python3 packaging/update-feed.py --key "$HOME/vaim-release.pem" \
     --version 1.0.0-beta.5 --output latest.json \
     --package macos-aarch64 ./VAIM-macOS-arm64.zip \
     https://github.com/garrettmickley/VAIM/releases/download/v1.0.0-beta.5/VAIM-macOS-arm64.zip
   ```

   Supported target names are `macos-aarch64`, `macos-x86_64`, `windows-x86_64`, `ubuntu-24.04-aarch64`, `ubuntu-24.04-x86_64`, and `fedora-44-x86_64`. To add another platform to the same release, sign a new manifest including the previously listed packages.

4. Commit **only the resulting latest.json** to the VAIM repository’s main branch. This change makes the update visible. To recover from a faulty release, stop offering it in the feed and ship a corrected build with a higher version. Changing the feed does not downgrade installations.
5. Open a previous updater-enabled copy and choose **My VAIM → Check for updates…**. Verify the offered version, accept, and confirm the restarted app shows the new version and opens the existing profile. Repeat on each shipped platform.

A failed automatic check retries after 15 minutes. A manual check shows connection or verification errors. A Mac installation needs write access to its enclosing folder. For a non-admin Mac user, install the bootstrap copy in the user's Applications folder. On Linux, the system installer requests authorization. VAIM's profile is stored separately from the installed program.
