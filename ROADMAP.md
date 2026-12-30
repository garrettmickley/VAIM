# VAIM roadmap

VAIM is a desktop messenger for catching a friend while you’re both online. The priority for 1.0 is making it easy to invite that friend, tell when they’re available, and keep a conversation going through an ordinary afternoon.

After 1.0, we plan to build two personalization features directly into VAIM. Both release dates are tentative.

| Version | Feature | Tentative release date |
| --- | --- | --- |
| 1.1 | Custom sounds and sound packs | February 12, 2027 |
| 1.2 | Custom themes and skinning | April 2, 2027 |

See the [1.0 readiness review](docs/1.0-readiness.md) for test results and remaining checks. The [changelog](CHANGELOG.md) lists what’s in each build.

## Beta.8 — Messaging reliability

Test the first invite, message, and receipt when a buddy changes networks. Check that pending requests recover, that a missing receipt prompts one automatic retry while the buddy appears online, and that a manual retry gives the recipient a single copy in the same session. Keep an unsent draft open through each interruption.

## 1.0 — Dependable daily messaging

Pair macOS, Windows, and Linux machines on separate networks. Leave an IM open with a draft, put one computer to sleep, change Wi-Fi, and finish the conversation after reconnecting. Unplug a monitor mid-chat and check that the window, draft, and connection survive the display change. Retry an unconfirmed message and check that Seanald sees it once.

Restore an encrypted backup on a fresh installation and have Seanald reach the restored profile through the original invite. Check that locking and unlocking VAIM preserves the session, and that signing off clears transcripts and drafts while keeping the Buddy List. The [desktop acceptance checks](README.md#build-and-acceptance) describe these flows in more detail.

If testers still miss messages while juggling separate IM windows, bring **Next Unread IM** into 1.0. The shortcut should focus the next unread conversation when the user asks, so an incoming message can wait while they finish typing.

## 1.1 — Custom sounds and sound packs

Under **My VAIM → Personalization → Sounds**, choose an audio file for an incoming IM, a buddy signing on, or a buddy signing off. Preview each sound, silence an individual event, or restore its original sound. **Mute sounds** silences everything, including previews.

Save a set of sounds as a pack and share it with a friend. If you pick a snare hit for incoming IMs, only you hear it when Seanald writes to you. He can import your pack, preview it, and decide whether to use it on his own profile. A pack contains only audio files and event settings.

## 1.2 — Custom themes and skinning

Under **My VAIM → Personalization → Themes**, create a skin for the Buddy List and IM windows with a visual editor. Choose colors, fonts, toolbar icons, and background images. Preview changes live, keep the familiar desktop layout, and make it easy to return to the classic VAIM look.

Export a theme as a pack containing only artwork and appearance settings. Friends can import it, preview it, and choose whether to apply it. Each person sees their own theme even when they’re chatting with someone who uses a different one.

## Ideas on hold

The add-on system is on hold. VAIM will handle sound and theme packs directly. Neither format will run code. We can revisit programmable add-ons if people want to build features that go beyond personalization.

Profile questionnaires, mutual introductions, away message roundups, timed returns, an “Up for a chat” status, buddy alerts, invite-only group chat, and recipient-approved file transfers are open ideas without release dates or version numbers. The same goes for private buddy notes and nicknames, searching the current conversation and its links, a buddy icon shelf, and a shared doodle pad.

## Earlier beta milestones

### Beta.6 — Buddy List improvements and the first in-app upgrade

The beta.6 work includes persistent Buddy List groups, a fix that keeps the Away Message window open after deleting a saved message, **About VAIM**, a visible Veilid peer count, and the gold envelope desktop icon. It also brings forward two ideas from later milestones. An empty Buddy List offers to copy your first invite, and a pending request says whose acceptance you’re waiting for. A bold buddy name and a small envelope mark an unread conversation until you bring its window into focus.

Beta.5 introduced signed in-app updates. Check the first upgrade from an installed beta.5 on each supported Mac, Windows, Ubuntu, and Fedora package. Accept the update, reopen the existing profile, and exchange an IM with Seanald using the buddy relationship you had before the upgrade. The [release guide](docs/updates.md) covers the package and feed checks.

### Beta.7 — The first conversation

Give two newcomers on different networks the download link and watch them get from an empty Buddy List to their first IM. Can the person sharing an invite find **Copy My Invite**? Can the person receiving it find **Add Buddy**? While VAIM connects or waits for acceptance, can each person tell what to do next? Use the beta.6 guidance as the starting point and revise the screens where people hesitate. The milestone is two people exchanging an IM without a walkthrough.
