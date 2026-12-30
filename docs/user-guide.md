# Getting started with VAIM

This guide covers VAIM **1.0.0-beta.8**. VAIM is a desktop instant messenger for catching a friend while you’re both online. The first time you use it, set aside a few minutes together. You’ll each pick a screen name, exchange one invite, and say hello. After that, your friend will be waiting in your Buddy List each time you sign on.

## Choose your download

Open the [beta.8 release on GitHub](https://github.com/garrettmickley/VAIM/releases/tag/v1.0.0-beta.8). Under **Assets**, choose the filename that matches your computer.

| Computer | Filename |
| --- | --- |
| Mac with an Apple M-series chip | `VAIM-macOS-arm64.zip` |
| Mac with an Intel processor | `VAIM-macOS-x86_64.zip` |
| Windows x64 | `VAIM-Windows-Setup.exe` |
| Ubuntu 24.04 on Intel or AMD x86-64 | `VAIM-linux-amd64.deb` |
| Ubuntu 24.04 on ARM64 | `VAIM-linux-arm64.deb` |
| Fedora 44 on Intel or AMD x86-64 | `vaim-1.0.0.beta.8-1.fc44.x86_64.rpm` |

If you already have beta.5, beta.6, or beta.7, you can install beta.8 from its update prompt. Finish your chats before restarting. If you’re installing a package yourself, quit VAIM first. Your Buddy List and settings stay in your profile. Reopen VAIM and sign on with your usual password.

Look for the gold envelope with blue motion lines on a navy background to reopen VAIM from the Dock, taskbar, or app launcher.

## Install VAIM on your Mac

1. Open the Apple menu and choose **About This Mac**. If you see **Chip** followed by an Apple chip name, use `VAIM-macOS-arm64.zip`. If you see **Processor** followed by an Intel name, use `VAIM-macOS-x86_64.zip`.
2. Double-click the ZIP in Finder, then drag **VAIM.app** into **Applications**, replacing your previous copy if prompted. If you use a non-admin account, put the app in the Applications folder inside your home folder so VAIM can install future updates. Open the app. The app includes the software it needs to connect to Veilid. You can skip installing Rust, Docker, or a separate Veilid service.
3. If this is your first installation, enter a screen name and choose a local password of at least 12 characters. Click **Continue**, save the recovery key in a private place such as your password manager, then confirm and click **Finish**. On later launches, enter your password and click **Sign On**. When you see **Online**, you can invite a friend.

If your alpha profile already has a password, sign on with it after upgrading. If you see **Protect Your Existing Profile**, choose a password and save the recovery key. Finishing setup encrypts your existing identity and Buddy List in place, so friends can keep using their original invites. Older backups made before the upgrade may still contain readable keys. A build that opens straight to the old screen-name-only sign-on predates this feature.

If macOS says it can’t verify the developer, first confirm you received the beta from a source you trust. After attempting to open it, go to **System Settings → Privacy & Security**, find the notice for VAIM, and choose **Open Anyway**. If your Mac specifically reports malware or damage, stop there. [Apple’s guide to opening downloaded apps](https://support.apple.com/en-us/102445)

## Run VAIM on Windows

Run `VAIM-Windows-Setup.exe` and follow the installer. If you used the portable ZIP for an earlier beta, quit that copy and open the installed VAIM from the Start menu. Sign on with your usual password, or follow the setup prompts to create your first profile.

## Install on Ubuntu or Fedora

On Ubuntu 24.04, run `dpkg --print-architecture` to choose your download. Open a terminal in the download folder and run `sudo apt install ./VAIM-linux-amd64.deb` for amd64 or `sudo apt install ./VAIM-linux-arm64.deb` for arm64.

On Fedora 44 x86-64, open a terminal in the download folder and run `sudo dnf install ./vaim-1.0.0.beta.8-1.fc44.x86_64.rpm`. On either distribution, run `vaim --version` to confirm the installation reports `VAIM 1.0.0-beta.8`, then open **VAIM** from the applications menu.

## Check for updates

You can read the [VAIM changelog](../CHANGELOG.md) before updating. For manual downloads, visit [GitHub Releases](https://github.com/garrettmickley/VAIM/releases).

If you have beta.4 or earlier, install the current download once. From beta.5 onward, VAIM checks when you open it and once an hour while it’s running. Choose **My VAIM → Check for updates…** to check immediately. When you’re current, VAIM says “No newer release for this computer.”

When an update is available, choose **Update and restart**. VAIM verifies the download before installing it. Restarting ends open chats and clears drafts, so choose **Later** if you want to finish a conversation first. Linux may ask you to approve the system package installation. Sign back in with your usual password after VAIM reopens.

## About VAIM and the peer count

Choose **My VAIM → About VAIM…** to see your installed version. **GitHub** opens the source repository, **Documentation** opens this guide, and **Support** opens GitHub Issues, where you can report a problem. The author credit links to Garrett Mickley’s website and the project’s MIT License.

The status beside your screen name shows how many Veilid network peers your app can see. For example, **Connecting · 8 peers** means VAIM is still getting ready. Once it reads **Online · 8 peers**, you can exchange invites and IMs. The count can change even when everyone on your Buddy List is offline. Hover over it for a reminder of what it measures.

## Add your first buddy

Only one of you needs to share an invite. Suppose you’re inviting Seanald.

1. **On your computer**, click **Add Buddy**, then **Copy My Invite**. You can also click **Copy My Invite** directly on the **Online** tab of your empty Buddy List. Wait for **Online** if the button is dimmed. Paste the whole invite into a private email or message to Seanald. It begins with `vaim1.`. Your screen name alone won’t get Seanald to your Buddy List.
2. **On Seanald’s computer**, Seanald signs on, clicks **Add Buddy**, and pastes the whole invite into **Paste your friend's VAIM invite**. The text scrolls sideways to keep the button in view. Seanald can paste while VAIM connects, leave the group as **Buddies**, and click **Add Buddy** in the dialog once the status reads **Online**.
3. **Back on your computer**, look near the top of your Buddy List for the message that Seanald wants to add you. Click **Accept**. You’ll now appear on each other’s lists. On the **Online** tab, double-click Seanald’s name to open an IM, type a message, and press **Enter** or click **Send**.

If you’re offline when Seanald clicks **Add Buddy**, you’ll show as **Pending** on Seanald’s list. The row reads **Waiting for [your screen name] to accept**. Seanald’s app sends the request right away, retries about once a minute while connected, and tries again when Seanald signs back on or reconnects. You both need to be online at the same time for the request to reach you. If your status is **Away**, the request appears in your Buddy List as usual and you can respond when you return.

![VAIM’s Buddy List in the offline demo. cassetteKid is online, paperSatellite is away, and pixelPilot is offline.](images/buddy-list.png)

The screenshot shows sample buddies from the demo. Your own list starts empty. A green dot means a buddy is online, a yellow note means they’re away, and an empty circle means they’re offline. Hover over a name to read its status. A group marked **Buddies (2/3)** has two of its three members online, including anyone who is away.

## Have a conversation

Each buddy gets a separate IM window. Use the toolbar above the typing area to change your font, color, bold, or italics. Press **Enter** or click **Send** when you’re ready. A check mark beside your message means your friend’s app received it. Hover over the mark to see **Delivered**. Your friend may still be away from their keyboard.

Your IM or automatic away reply shows **Sending…** while VAIM waits for the other app to acknowledge it. A check mark confirms receipt. If your buddy still appears online after 12 seconds without a receipt, VAIM looks up their connection again and tries once more. If sending fails or the original 30 seconds run out, **Unconfirmed · Retry** becomes available. A late confirmation still changes the status to a check mark.

If you see **Unconfirmed · Retry**, VAIM hasn’t received a delivery confirmation. Wait until you’re both online again and click **Retry** beside the original message. VAIM checks for a new route to your buddy and reuses the original message ID. If your friend already received it in this session, their app sends another receipt without displaying the message or playing the sound again. If your friend is offline, you can type a draft and send it yourself when they return.

Closing an IM window keeps its conversation and draft available until you sign off. Double-click the buddy again to pick up where you left off. **My VAIM → Sign Off** or quitting VAIM clears your local conversations and drafts. Your friend’s copy lasts for their own session.

A bold name and a small envelope in your Buddy List mean there’s an unread IM or automatic away reply. Bring Seanald’s IM window into focus to clear his envelope. Other buddies’ envelopes stay until you view their conversations. IMs received while VAIM is locked follow the same rule after you unlock it.

### Links, long messages, and minimized chats

**Open a link.** Click an underlined address in an IM, an automatic reply, or a buddy’s profile or away message in **Get Info**. You can also try a link in your own away message preview. VAIM recognizes addresses beginning with `https://`, `http://`, and `www.`. It opens them in your default browser only when you click. For a `www.` address, VAIM adds `https://`.

**Write a longer message.** The typing area starts taller. Drag the divider above the formatting toolbar up to see more of your draft or down to see more of the conversation. When the draft no longer fits, a scrollbar appears on the right. Use it to review earlier lines. **Shift+Enter** starts a new line without sending, and **Enter** sends the whole message.

**Bring back a minimized chat.** On the **Online** tab of the Buddy List, double-click the buddy’s name. You can also select the name and click **IM**, or right-click it and choose **Send IM**. VAIM brings back just that conversation with your draft intact. On Linux, a Wayland desktop may highlight the window instead of bringing it forward. If that happens, select the highlighted window.

**Find the Buddy List on a Mac (unreleased).** Click VAIM’s Dock icon once to restore all minimized VAIM windows. If you minimized the Buddy List, it comes to the front. To bring back just one window, choose its name from the **Window** menu while VAIM is active. You can also right-click the Dock icon to check for a window by name.

## Set an away message or edit your profile

Click **Away…** at the bottom of the Buddy List and type a message, such as “Back around eight.” Use the toolbar to choose Sans or Mono, pick a color, or turn on bold and italics. For a one-time message, click **Go Away**. Buddies can read it in **Get Info**, and each buddy receives it as an automatic reply the first time they send you an IM during that away period. Click **I’m Back** when you return.

To keep a favorite, check **Save for later** and give it a name, such as “Dinner.” Click **Save** to keep it for another day or **Save and Go Away** to use it now. Next time, pick “Dinner” from **Saved messages** to bring back its text and formatting. To start fresh, choose **New Message** from the same list. A new message starts with your current IM font settings and keeps any changes you make in the away editor separate from your IMs.

To make a change, choose **My VAIM → Away Message…**, select the saved message, and edit its name, text, or formatting. Click **Save Changes**. If you’re already using that message, buddies see the update in **Get Info**, and anyone who has already received your automatic reply won’t get a second one. You can also revise a one-time message while away by opening the same window, changing the text, and clicking **Update Away**.

To remove a favorite, select it under **Saved messages**, click **Delete…**, then confirm with **Delete**. If you’re using it, the message stays active for the rest of this away period.

For something you’d like buddies to see whenever you’re online, choose **My VAIM → Edit Profile…**, write a little about yourself, and click **Save Profile**. To read a friend’s profile or away message, select their name and click **Get Info**. You can silence the arrival, departure, and IM sounds under **My VAIM → Mute sounds**.

## Upload or collect a buddy icon

New profiles start without an icon. Open **My VAIM → Edit Profile…**, click **Upload…**, and choose a GIF or JPEG from your computer. The image must measure exactly **48×48 or 50×50 pixels** and be **under 7,168 bytes**. A preview shows what your buddies will see, including any GIF animation.

![The beta Edit Profile window with the Upload button beside “No buddy icon” and Save Profile below the profile text.](images/edit-profile.png)

Click **Save Profile** to share the icon with your online buddies. **Cancel** or closing the editor keeps your last saved choice. If you already had an icon before upgrading, you can keep it, upload a replacement, or click **Remove Icon** and save. VAIM keeps uploaded artwork in your encrypted profile and backup, so you can move the original file after saving.

When a friend has an icon, it appears beside the typing area in their IM window. To collect it, select their name while they’re online or away, open **Get Info**, and click **Save Buddy Icon As…**. You can pass the saved file along or upload it as your own. Friends using the earlier four-symbol alpha still see a symbol until they upgrade.

## Lock VAIM or recover your password

Choose **My VAIM → Lock VAIM** before stepping away. The Buddy List and IM windows disappear, but you stay online. Friends can still send messages and receive your away reply. Enter your password and click **Unlock** to return to your conversations and drafts. Setting an away message alone leaves the windows visible. Signing off or quitting clears the session.

VAIM listens for the computer’s session-lock event on macOS, Windows, and Linux desktops that report locking through systemd-logind. If your Linux desktop does not report those events, use **Lock VAIM** before you leave. While VAIM is locked and online it still keeps the information needed to receive messages in memory.

Use **My VAIM → Change Password…** while signed on to choose a new password. You’ll need your current password. If you forget it, choose **Use Recovery Key** on the unlock screen, enter the key and a new password, and save the replacement key. The old key stops working for the updated profile. Anyone with both your recovery key and profile file can unlock it. If you lose both your password and key, VAIM cannot reset them for you. A recovery key alone cannot restore the profile on a lost computer.

## Back up your profile or move to a new computer

On the old computer, sign on and choose **My VAIM → Back Up Profile…**. If this is your first backup since updating VAIM, wait for **Online** so VAIM can include the address your buddies already use. Choose a new filename and save the `.vaimbackup` file somewhere you can reach from the new computer, such as a USB drive. Save another copy after important changes to your Buddy List.

The backup includes your identity, Buddy List and groups, pending requests, blocked buddies, saved away messages, and preferences. Conversations and drafts last only for the current session. The file is encrypted with the password and recovery key you had when you made it. Keep those credentials separate from the file. Later password changes apply to future backups.

Sign off on the old computer. On the new one, open the updated VAIM and choose **Restore Encrypted Backup…** on the first setup screen, before creating a profile. Select the file, enter the password you used when you backed up, and click **Restore Profile**. You can also select **Use recovery key** and enter the key from that time. After restoring, sign on with the backup password or use the recovery key to set a new password. Your existing friends can reach you through their original invites.

Restore is available on a fresh installation with no local profile. Use the moved identity on one computer at a time. Both copies own the same address, and VAIM sends messages to whichever route that address currently publishes. Buddy List changes made on one computer stay on that computer until you make another backup.

## Organize your Buddy List

Open **List Setup** and click **Create Group…**. Enter a name such as Bandmates and click **Create Group**. The group appears immediately and stays on your list when it’s empty.

To move a buddy, select their name in **List Setup** and click **Move to Group…**. Choose a group, or choose **New Group…** and enter a name, then click **Move Buddy**. The same picker is available in **Add Buddy**.

To delete a custom group, open **List Setup → Delete Group…** and choose the group. VAIM shows how many buddies will move to **Buddies**. Click **Delete Group** to confirm or **Cancel** to keep the group. Open chats, drafts, and pending invites stay intact. **Buddies** is permanent.

Switch back to **Online** to open conversations by double-clicking. The arrow beside a group folds or expands its list.

To remove someone, select their name in **List Setup** and click **Remove Buddy…**. You can also use **People → Remove Buddy…** or right-click their name (Control-click on a Mac). Check the name in the confirmation window, then click **Remove Buddy**. This closes your IM with them and clears your local conversation and draft. Choosing **Cancel** keeps them. You can also remove a **Pending** buddy to stop VAIM from retrying your request. A request they already received may still appear on their computer.

Removal changes only your Buddy List. If they still have you on theirs, you’ll appear offline, and their IMs won’t reach you. You can add them again using their existing invite. If they send you a new buddy request, VAIM will ask you to accept it.

To block someone, right-click their name (Control-click on a Mac) and choose **Block Buddy…**. Check the screen name in the confirmation and choose **Block Buddy**. VAIM removes them from your list, clears your local IM window and draft with them, and stops answering their messages or presence requests. Choosing **Block** on an incoming request also asks for confirmation before VAIM dismisses it and blocks future contact. Choose **Cancel** to keep the buddy or request.

To reconnect later, open **My VAIM → Blocked Buddies…** and click **Unblock** beside the entry. New blocks show the last known screen name and short ID. Older blocks show the short ID alone. After unblocking, you can add each other again through an invite.

## When something doesn’t work

**Copy My Invite is unavailable.** Check the status beside your own screen name. A count such as **Connecting · 82 peers** means VAIM has found other computers on Veilid and is still setting up your connection. Keep the app open until it says **Online**. This can take several minutes. If it says **Local demo**, quit and open VAIM normally to use real invites.

**My buddy is pending, or Send is unavailable.** Have both people check their own connection first. For a pending buddy, the person who shared the invite needs to accept the request in their Buddy List. For an existing buddy, both apps need to be online and the message box needs to contain text. An away buddy can still receive your IM. After Wi-Fi drops or a computer wakes from sleep, leave the window open so your draft stays available while VAIM reconnects.

**I changed my screen name.** On the same computer, you can enter a new screen name at sign-on and keep your buddies. Your local profile holds the identity behind that name, along with your Buddy List, saved away messages, and preferences. To keep that identity on another computer, restore your encrypted backup during setup. Keep your profile files private and share only the invite from **Copy My Invite**.
