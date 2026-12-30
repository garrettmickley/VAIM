# VAIM

Veilid Analog Instant Messenger is a Rust desktop messenger modeled on AIM 5.9 for Windows. Sign on, keep a narrow Buddy List beside your other windows, and double-click a friend to open a separate IM. VAIM uses its own network identities, invite format, artwork, and sounds.

![VAIM Buddy List showing which friends are online or away](docs/images/buddy-list.png)

If you want to come back and try VAIM with a friend, click **Star** at the top of this page.

## Download VAIM

[Download VAIM 1.0.0-beta.8](https://github.com/garrettmickley/VAIM/releases/tag/v1.0.0-beta.8) for macOS (Apple Silicon or Intel), Windows x64, Ubuntu 24.04 (AMD64 or ARM64), or Fedora 44 x86-64. The [installation guide](docs/user-guide.md#choose-your-download) lists the exact filenames.

## Try the offline demo

Run `cargo run --locked -- --demo` for an offline Buddy List with three sample friends. Double-click cassetteKid to try an IM or use Get Info on paperSatellite to read an away message. The demo uses a temporary profile and simulated replies.

## Version and updates

The sign-on window shows the installed version. From a terminal, run `vaim --version` to check it without opening a profile.

**My VAIM → About VAIM…** shows the installed version and links to the project, documentation, support, author, and license. The Buddy List also shows the number of Veilid peers your app can see while connecting and online.

Beta.5 is the first release with in-app updates. If you have beta.5, beta.6, or beta.7, use the update prompt to install beta.8. For beta.4 or earlier, quit VAIM, install the matching package, and sign on with your usual password. VAIM checks at startup and hourly. When a newer version is available for your computer, choose **Update and restart**, or choose **Later** to finish your conversation. You can check immediately under **My VAIM → Check for updates…**.

Find installers and release notes on [GitHub Releases](https://github.com/garrettmickley/VAIM/releases). The [VAIM changelog](CHANGELOG.md) covers every release since beta.1. See the [roadmap](ROADMAP.md) for planned features and tentative release dates.

## Using VAIM

For help installing VAIM, adding your first buddy, and using the desktop app, start with the [VAIM user guide](docs/user-guide.md).

Run `cargo run --locked` for the real client. On Ubuntu 24.04 the build requires the development packages listed in the desktop workflow. macOS requires Xcode Command Line Tools. Windows uses the MSVC Rust toolchain and Visual Studio C++ Build Tools.

VAIM uses the gold envelope from the sign-on banner as VAIM’s desktop icon. Look for it in the macOS Dock, Windows taskbar, or Linux app launcher.

Choose a screen name, create a local password, and save the offline recovery key. Returning users enter their password to sign on. Once the status reads **Online**, open **Add Buddy → Copy My Invite** and give the invite to a friend through a channel you already use. When they paste it into Add Buddy, their app sends you a request. Your name shows as **Pending** on their list until you accept. If you’re offline, their app retries about once a minute while connected. If you’re Away, you can accept the request from your Buddy List as usual.

Only one of you needs to share an invite. Once you’re online, choose **Copy My Invite**, send it privately to your friend, and click **Accept** when their request appears. If your friend sent you an invite, paste it into **Add Buddy** while VAIM connects. Click **Add Buddy** in the dialog once you’re online. Stay signed on together while you wait for your friend to accept.

Both people need to be signed on for live IMs. Press **Enter** or click **Send** to send a message. Use **My VAIM → Edit Profile** to set a buddy icon and formatted profile. Open **Away…** to write a one-time message or save a named favorite. You can edit or delete saved messages and use the same font, color, bold, and italic controls as in an IM.

Click underlined web links in IMs, away messages, and buddy profiles. The taller typing area scrolls when your draft outgrows it. Drag the divider above the toolbar to resize it, and press **Shift+Enter** for a new line. Double-click a buddy to restore a minimized chat with your draft intact. See the [IM controls](docs/user-guide.md#links-long-messages-and-minimized-chats) for details.

A bold screen name and an envelope identify buddies with unread IMs. Focusing a buddy’s conversation clears its envelope, even with sounds muted.

New profiles start without a buddy icon. Use **My VAIM → Edit Profile… → Upload…** to choose your own 48×48 or 50×50 GIF or JPEG under 7,168 bytes. Click **Save Profile** to share it with accepted buddies. They can see it beside the IM composer and use **Get Info → Save Buddy Icon As…** to save the original file, including GIF animation. Uploads stay in your encrypted profile and backup. To clear a previous choice, click **Remove Icon** and save.

Use **List Setup** to create groups, move buddies, or delete a group. Deleting a group moves its members back to **Buddies**. To remove a buddy or cancel a pending invite, select the name and choose **People → Remove Buddy…**. Confirming removes them from your list and clears your local conversation and draft. You can use their invite to reconnect later.

Choose **Block Buddy…** on a buddy or **Block** on an incoming request, then confirm the screen name. **My VAIM → Blocked Buddies…** lists new blocks by screen name and short ID. Choose **Unblock** to allow another invitation.

## Contributing

VAIM was created by [Garrett Mickley](https://garrettmickley.com/) and is licensed under the [MIT License](LICENSE). Issues and pull requests are welcome. For a bug report, include your OS, VAIM version, and steps to reproduce. Run `cargo test --locked` before submitting code.

## What stays on the computer

The profile stores your identity keys, buddies, pending requests, groups, saved away messages, and preferences. The password-protected build encrypts the local profile using Argon2id and XChaCha20-Poly1305. Store the recovery key separately from the profile. Choose **My VAIM → Back Up Profile…** to export an encrypted snapshot including the owner key for your Veilid address. On a fresh installation, choose **Restore Encrypted Backup…** before creating a profile. Use the password or recovery key from when you exported it. Share the invite produced by the app. Keep the profile directory private.

Closing an IM window keeps the conversation for this session. Signing off or quitting clears local transcripts and drafts. A peer’s copy follows that peer’s session. Outgoing IMs and automatic away replies show **Sending…** until the receiving app acknowledges them. VAIM then draws a check mark beside the message, independent of the chat font. If a receipt is still missing after 12 seconds and your buddy appears online, VAIM tries once more using a fresh route lookup. A send failure or 30 seconds from the original send without a receipt enables **Retry**. Both automatic and manual retries keep the original message ID so a buddy in the same session sees one copy and hears one arrival sound. A late receipt still confirms delivery.

VAIM uses Veilid 0.6.0. A pending invitation gets a fresh route lookup on each attempt. When Veilid reports a dead remote route, VAIM discards it before the next send.

The embedded Veilid node publishes a private route in a persistent network address record. VAIM encrypts each application packet to its intended recipient and verifies the sender’s signature. If Veilid reports an invalid target or a lost connection during a send, VAIM looks up the buddy’s route again and retries once. Buddies exchange presence directly. VAIM refreshes buddy routes without a second network check on the same lookup and spaces out attempts to publish a route if Veilid is unavailable. Desktop windows wake for incoming events, animations, and scheduled checks. The app implements no central account directory or offline message service.

## Build and acceptance

See the [1.0 readiness review](docs/1.0-readiness.md) for the latest reliability checks and the remaining cross-platform trials. The [offline buddy-route benchmark](docs/route-benchmark.md) compares polling with experimental DHT watches on Veilid's in-process mock. It simulates route changes and missed notifications without contacting public nodes. Polling remains the desktop default.

The original 48×48 GIFs are in [src/assets/buddy-icons](src/assets/buddy-icons/). Older profiles refer to these files by their catalog position. Keep those positions when revising the artwork.

Run `cargo test --locked` for local tests. The opt-in `cargo test --locked public_network_exchange -- --ignored --nocapture` starts two temporary Veilid identities on the public network. They exchange an invite, an IM and its receipt, then transfer a 7,167-byte animated buddy icon and compare the received bytes with the original. Adding `--features veilid-core/mock-api` before the test name runs the same exchange on Veilid’s in-process test network. Run `cargo test --locked restart_preserves_invite -- --ignored --nocapture` on the public network to check that a buddy can still reach a migrated profile using its original invite after an encrypted backup is restored into a fresh data directory.

In the offline demo, open two IMs and leave a different draft in each. Minimize both, then double-click one buddy and use **IM** for the other. Check that each action brings forward only the selected conversation with its draft intact.

On macOS, minimize both IMs and the Buddy List. Check that the Dock icon’s shortcut menu lists all three by name. Click the app icon once and verify that all three return with the Buddy List in front and both drafts intact. Minimize them again and choose just the Buddy List from the Dock menu. Use **Window** to restore one IM, close it, and check that the closed chat disappears from the menu and stays closed on the next Dock click.

The standalone AppKit regression test opens temporary windows in a macOS desktop session and calls the same reopen handler. Run it from the repository root after building VAIM.

```sh
clang -fobjc-arc -framework AppKit src/macos_windows.m tests/macos_windows.m -o target/test-macos-windows
target/test-macos-windows
```

Paste a draft long enough to wrap, resize the typing area, and scroll back to the first line. Check that **Shift+Enter** adds a line and **Enter** sends the full draft. Send `Try (https://example.org/).` and click the underlined address. The browser should open `https://example.org/` without the closing parenthesis or period.

To check system locking on a desktop, sign on with a test profile, set an away message, and leave two IM windows open with drafts. Lock and unlock the computer. VAIM should ask for its own password and hide both windows. Have a buddy send an IM while VAIM is locked and confirm they receive the away reply. Unlock VAIM and check that the message and drafts are there. Sign off and back on to check that the conversations and drafts have cleared.

To check removal, narrow the Buddy List window and open **Remove Buddy…** from **List Setup**. Cancel and check that the buddy’s open draft is still there. Repeat from **People**, then close the confirmation window. Finally, right-click the buddy, choose **Remove Buddy…**, select a different name in the Buddy List, and confirm. Only the named buddy and their IM should disappear. Sign off and back on, then add them again using their original invite.

For a new version, add its entry at the top of [CHANGELOG.md](CHANGELOG.md) and commit it with the version changes. When you push the matching tag, GitHub Actions uses that entry as the release notes and publishes the packages after the platform checks pass. Follow the [release guide](docs/updates.md) to verify the public downloads and sign the update feed on the release Mac.

The desktop workflow builds a macOS app archive, a per-user Windows installer, and an Ubuntu 24.04 Debian package on native runners. For a local macOS release build, set the public updater settings from the [release guide](docs/updates.md), then run `cargo build --release --locked` followed by `sh packaging/macos.sh`. Packages appear in `dist`. macOS packages use ad hoc signing. With a running Docker engine, `docker build --build-arg VAIM_UPDATE_FEED --build-arg VAIM_UPDATE_PUBLIC_KEY -f packaging/Dockerfile.linux --output type=local,dest=dist .` builds the Ubuntu package for the engine’s architecture. `docker build --build-arg VAIM_UPDATE_FEED --build-arg VAIM_UPDATE_PUBLIC_KEY -f packaging/Dockerfile.windows --output type=local,dest=dist .` produces `dist/VAIM-Windows-x64.zip` with the portable executable. The native Windows workflow produces the installer.

For Fedora 44 on Intel or AMD 64-bit PCs, the desktop workflow builds an RPM and checks that it installs and reports its version in a fresh Fedora 44 container. To build the same RPM locally from the project root, run:

```sh
docker build --build-arg VAIM_UPDATE_FEED --build-arg VAIM_UPDATE_PUBLIC_KEY --platform linux/amd64 -f packaging/Dockerfile.fedora --output type=local,dest=dist .
```

On Fedora, open a terminal in the folder containing the GitHub download and run `sudo dnf install ./vaim-1.0.0.beta.8-1.fc44.x86_64.rpm` for beta.8. Then run `vaim --version` or open **VAIM** from the applications menu.

For cross-platform acceptance, pair Mac with Windows, Windows with Linux, and Linux with Mac on separate networks. Exchange invites, move a buddy to a group, and send formatted IMs in both directions. Set a one-time away message with a distinctive color, check it in **Get Info**, and send two IMs to verify a single reply in that color. Try a saved message, edit it while away, and check the updated text on the other computer. Delete the saved copy and verify the message stays active until you click **I’m Back**. Sleep and reconnect one machine with a draft open, retry an unconfirmed IM, and check for duplicate transcript lines and repeated arrival sounds. Sign off and reopen both clients to check that buddies persist and transcripts clear. Test blocking from the buddy context menu. Have a former AIM user try these actions without a walkthrough, and have a first-time user try the invitation flow.

The visual reference is Windows AIM 5.9.3861. The desktop sign-on form, bottom-row Send action and separate IM window follow the period screenshots. [AIM 5.9 sign-on and conversation windows](https://courses.cs.washington.edu/courses/cse481p/23sp/slides/Day%202_RW_updated.pdf) · [Period AIM 5.9 setup and buddy-list instructions](https://www.mvldesign.com/ichat3-aim5.9_video_conference_tutorial.html)
