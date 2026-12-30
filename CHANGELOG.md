# VAIM changelog

Installers are available on [GitHub Releases](https://github.com/garrettmickley/VAIM/releases) starting with beta.5.

## 1.0.0-beta.8 — December 29, 2026

If your buddy still appears online and an IM or automatic away reply goes 12 seconds without a receipt, VAIM looks up their route again and tries once more. You can still click **Unconfirmed · Retry** after a send failure or 30 seconds from the original send. Both retries use the original message ID. Within the same conversation session, a repeat gets a fresh receipt without another message, sound, or away reply.

Pending buddy requests and acceptances now look up the current route each time. VAIM also drops routes that Veilid reports as unavailable. This release uses Veilid 0.6.0.

Long messages and links wrap inside narrow IM windows. The Buddy List scrollbar stays along the right edge of the window.

On macOS, clicking VAIM’s Dock icon restores all minimized windows and brings a minimized Buddy List to the front. The new **Window** menu lets you choose a single window by name without closing any chats.

## 1.0.0-beta.7 — December 23, 2026

If you’ve received an invite, you can paste it into **Add Buddy** while VAIM connects. The whole invite fits on one scrolling line, so the Add Buddy button stays in view. The Buddy List explains when to accept a request, that VAIM retries automatically, and how to start your first IM.

Double-click a buddy on the **Online** tab to restore a minimized IM window with your conversation and draft intact. The **IM** button and **Send IM** in the right-click menu also bring back just the chat you chose.

The IM typing area starts taller. Drag the divider above the formatting toolbar up or down to resize it. A scrollbar appears on the right when your draft no longer fits. **Shift+Enter** now starts a new line without sending the message.

Click an underlined web address in an IM, away message, or buddy profile to open it in your default browser. Links also work in automatic replies and the away message preview. VAIM recognizes `https://`, `http://`, and `www.` addresses and uses HTTPS for `www.` links.

## 1.0.0-beta.6 — December 11, 2026

Idle windows now redraw when something changes. Incoming IMs and update notices wake the app immediately. VAIM also does less work to refresh the Veilid peer count and look up buddy routes, and it spaces out retries if it can’t publish its own route. If a connection stalls, outdated presence checks expire so they don’t pile up ahead of your next IM.

**My VAIM → About VAIM…** shows the installed version and links to GitHub, the user guide, support, Garrett Mickley’s website, and the MIT License. The Buddy List now keeps the Veilid peer count visible after sign-on, using the existing connection refresh.

VAIM uses the gold envelope from its sign-on banner for the desktop app and its windows on macOS, Windows, and Linux. This replaces the lowercase “e” in the Mac Dock.

Create and manage your own groups in **List Setup**. Empty groups stay on your list, and deleting a group moves its members to **Buddies**. You can also delete a saved away message and continue working in the Away Message window.

You can copy your first invite directly from an empty Buddy List. When you add someone, their row shows whose acceptance you’re waiting for.

An unread IM or automatic away reply marks the buddy’s name in bold with a small envelope. Bringing that conversation into focus clears its envelope.

VAIM asks you to confirm before blocking a buddy or dismissing a request with Block. Blocked Buddies shows the last known screen name beside the short ID for new blocks. Older blocks can still be identified and unblocked by ID.

The revised Ubuntu packages install the X11 keyboard library VAIM needs on a fresh desktop. Their filenames end in `-1.deb`, and the app still reports `1.0.0-beta.6`.

## 1.0.0-beta.5 — December 10, 2026

This is the first release with in-app updates. If you’re upgrading from beta.1 through beta.4, quit VAIM, install the package for your computer, and sign back in with your existing profile. The release includes Apple Silicon and Intel Mac ZIPs, a Windows x64 installer, Ubuntu 24.04 packages for AMD64 and ARM64, and a Fedora 44 x86-64 RPM. [Download beta.5](https://github.com/garrettmickley/VAIM/releases/tag/v1.0.0-beta.5).

VAIM checks for new releases at startup and hourly while open. Choose **Update and restart** to download and install a verified package, or **Later** to keep chatting. You can also choose **My VAIM → Check for updates…**.

You can go away with a one-time message or save a favorite to use again. Saved away messages can be edited, renamed, or deleted. If you edit the one you’re using, your buddies see the update. Deleting its saved copy keeps your current message in effect until you change it or come back.

Away messages have the same Sans and Mono fonts, colors, bold, and italics as IMs. Your formatting appears in automatic replies. Buddies using beta.5 or later also see it in **Get Info**.

## 1.0.0-beta.4

You can remove a buddy from **List Setup**, the **People** menu, or the buddy’s right-click menu. Choose **Remove Buddy…** and confirm their name. This clears your local conversation and draft with them. They stay unblocked, and you can add them again using their original invite.

Removing a **Pending** buddy stops future invite retries. A request the other person already received may still appear on their computer.

## 1.0.0-beta.3

The delivery check mark beside an IM now displays even when the chat font lacks that symbol. Hover over the mark to see **Delivered**.

## 1.0.0-beta.2

VAIM sends a buddy request as soon as you add someone and retries about once a minute while you’re connected and the request is pending. It also retries when you reconnect, so you can use the same invite if your buddy was offline the first time.

## 1.0.0-beta.1

New profiles start without a buddy icon. You can upload a 48×48 or 50×50 GIF or JPEG under 7,168 bytes. Buddies can see it beside the IM composer and save the original file from **Get Info**, including any GIF animation. The offline demo also gained a fix for opening profile and IM windows in a fresh session.
