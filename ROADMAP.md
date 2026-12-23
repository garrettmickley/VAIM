# VAIM roadmap

VAIM is a desktop messenger for catching a friend while you’re both online. The first stable release should make it easy to invite that friend, tell when they’re available, and keep a conversation going through an ordinary afternoon. After 1.0, the plan is to give people more ways to express themselves, meet through mutual buddies, and spend time together. The versions below describe the intended order. For changes included in a particular build, see the [changelog](CHANGELOG.md).

## Beta.6 — Buddy List improvements and the first in-app upgrade

The beta.6 work includes persistent Buddy List groups, a fix that keeps the Away Message window open after deleting a saved message, **About VAIM**, a visible Veilid peer count, and the gold envelope desktop icon. It also brings forward two ideas from later milestones. An empty Buddy List offers to copy your first invite, and a pending request says whose acceptance you’re waiting for. A bold buddy name and a small envelope mark an unread conversation until you bring its window into focus.

Beta.5 introduced signed in-app updates. Check the first upgrade from an installed beta.5 on each supported Mac, Windows, Ubuntu, and Fedora package. Accept the update, reopen the existing profile, and exchange an IM with Seanald using the buddy relationship you had before the upgrade. The [release guide](docs/updates.md) covers the package and feed checks.

## Beta.7 — The first conversation

Give two newcomers on different networks the download link and watch them get from an empty Buddy List to their first IM. Can the person sharing an invite find **Copy My Invite**? Can the person receiving it find **Add Buddy**? While VAIM connects or waits for acceptance, can each person tell what to do next? Use the beta.6 guidance as the starting point and revise the screens where people hesitate. The milestone is two people exchanging an IM without a walkthrough.

## 1.0 — Dependable daily messaging

Pair macOS, Windows, and Linux machines on separate networks. Leave an IM open with a draft, put one computer to sleep, change Wi-Fi, and finish the conversation after reconnecting. Unplug a monitor mid-chat and check that the window, draft, and connection survive the display change. Retry an unconfirmed message and check that Seanald sees it once.

Restore an encrypted backup on a fresh installation and have Seanald reach the restored profile through the original invite. Check that locking and unlocking VAIM preserves the session, and that signing off clears transcripts and drafts while keeping the Buddy List. The [desktop acceptance checks](README.md#build-and-acceptance) describe these flows in more detail.

If testers still miss messages while juggling separate IM windows, bring **Next Unread IM** into 1.0. The shortcut should focus the next unread conversation when the user asks, so an incoming message can wait while they finish typing.

## 1.1 — Plugin system

Let anyone write a plugin, try it in VAIM’s offline demo, and share it without rebuilding VAIM. Publish a versioned plugin API, a starter project, and a guide to packaging the code and assets in one file. Include a manifest that names the plugin and its author, lists the plugin and API versions, and explains what access it needs.

Build a prototype of Custom Sounds alongside the plugin system to test the API before publishing it. Both official plugins, Custom Sounds and Skinning, should use the same public API available to community developers. If either needs a new capability, document it and make it available to everyone.

Under **My VAIM → Plugins…**, let people import a file, review its permissions, and choose whether to enable it for their own profile. They can disable or remove it there, too. Sharing a plugin never installs it for a friend. Buddies can keep chatting without knowing which plugins anyone else uses.

Run plugins in a sandbox and give them only the local events and actions the user approves. Keep message text, drafts, buddy identities, profile data, and Veilid keys and routes private. The first API should prevent plugins from sending messages, accessing the network, reading arbitrary files, or launching programs. Pause plugins while VAIM is locked and clear their session state at sign-off.

Try Lua as a candidate for the first prototype. Before choosing a runtime, test on macOS, Windows, and Linux that VAIM can stop a plugin that hangs or uses too much memory while keeping the conversation open and the draft intact.

## 1.2 — Custom Sounds plugin

Release Custom Sounds as VAIM’s first official plugin. Let people add their own audio files, preview them, and choose a sound for each event. Start with a buddy signing on, a buddy signing off, and an incoming IM. Each event should be easy to silence or reset to its default. VAIM handles playback so **Mute sounds** still works. Disabling or removing the plugin restores the original sounds.

If you pick a snare hit for incoming IMs, only you hear it when Seanald sends you a message. You can export your sounds as a pack to share with him, and he decides whether to import and use it. A sound pack contains only audio files and event settings.

## 1.3 — Skinning plugin

Release Skinning as VAIM’s second official plugin. Give it a visual editor so people can create skins for the Buddy List and IM windows without writing code. Let them choose colors, fonts, toolbar icons, and background images. Show changes in a live preview and keep the familiar desktop layout. Disabling or removing the plugin restores the classic appearance.

Let creators export a skin as a file containing just the artwork and appearance settings. A friend can import the file, preview the skin, and decide whether to apply it. Applying a skin changes only your own windows. Your buddies still see their own chosen appearance, even when they open an IM with you.

## 1.4 — Profile questionnaires

Give the profile editor a few optional prompts such as *Currently listening to*, *Ask me about*, and *Website*. Let people write their own prompts alongside their existing profile text. If Seanald adds *Next show*, a buddy opening **Get Info** has something specific to ask him about.

## 1.5 — Mutual introductions

Add **Introduce Two Buddies…** to the Buddy List. Pick two people and write a short note explaining why they might want to meet. For example, Seanald might know two musicians who use the same sampler. Each recipient can accept or decline privately. VAIM exchanges their invites only after both accept, and the introduction gives them a subject for their first conversation.

## 1.6 — Away messages and buddy alerts

Start with **Away Message Roundup**. Open one window to read the current away messages buddies are sharing, then double-click a name to open an IM. Add an opt-in **Up for a chat** status with a short line of text, so a buddy can tell when an interruption would be welcome.

Add a one-time **Notify me when this buddy signs on** alert to the buddy’s menu. Give away messages an optional return time, too. Someone heading to lunch could choose **Return in 30 minutes** and have VAIM return them to Available if they’re still signed on and their computer is unlocked.

## 1.7 — Invite-only group chat

Let a few friends start a temporary room together. Each person receives an invitation and can see who is in the room before joining and while chatting. Keep group transcripts session-only, as they are for one-to-one IMs. A useful first trial is for two newly introduced buddies to invite Seanald into their conversation.

## 1.8 — Recipient-approved file transfers

Start with one file sent to one online buddy. If Seanald sends a demo recording, show its filename, size, and **Accept** and **Decline** controls before the download begins. Both people should see progress and be able to cancel. A successful first transfer ends with the recipient able to open the file they agreed to receive.

## Ideas saved for later

**Private buddy nicknames and notes.** Revisit these after introductions, when a screen name may belong to someone you’ve only met once. Keep your nickname and a note such as “Met at the synth meetup” private to you. Show the buddy’s own screen name alongside the nickname in **Get Info**.

**Find in Conversation and Links from This Chat.** Give an IM window a keyboard search for the current session and a view of links shared in that chat. If Seanald sent three tracks this afternoon, you should be able to find them while the conversation is still available. Signing off should clear the search contents and links along with the transcript.

**A buddy icon shelf.** Keep favorite icons in the profile editor so people can switch between them without hunting for the original GIF.

**A shared doodle pad.** After group chat and file transfers, try a small drawing window that two buddies can open from an IM. A pencil, an eraser, a handful of colors, and the option for either person to save a PNG would be enough to try it with friends.

**More plugin examples.** Try a plugin that plays a drum pattern one incoming IM at a time. VAIM tells the plugin that a new IM arrived, the plugin picks the next sample from its kit, and VAIM handles playback. Another plugin could put the number of unread conversations in the Buddy List title using just the count.
