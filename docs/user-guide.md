# Getting started with VAIM

VAIM is a desktop instant messenger for catching a friend while you’re both online. The first time you use it, set aside a few minutes together. You’ll each pick a screen name, exchange one invite, and say hello. After that, your friend will be waiting in your Buddy List each time you sign on.

## Install VAIM on your Mac

1. Open the Apple menu and choose **About This Mac**. If you see **Chip** followed by an Apple chip name, use `VAIM-macOS-arm64.zip`. If you see **Processor** followed by an Intel name, use `VAIM-macOS-x86_64.zip`. Each friend should choose the ZIP for their own Mac.
2. Double-click the ZIP in Finder, then drag **VAIM.app** into **Applications** and open it. The app includes the software it needs to connect to Veilid. You can skip installing Rust, Docker, or a separate Veilid service.
3. Type the name you’d like your friends to see in **Screen Name**, then click **Sign On**. VAIM creates your identity on this computer without asking for an email address or password. Give it time to connect. When you see **Online** beside your screen name, you’re ready to invite someone.

If macOS says it can’t verify the developer, first confirm you received the alpha from a source you trust. After attempting to open it, go to **System Settings → Privacy & Security**, find the notice for VAIM, and choose **Open Anyway**. If your Mac specifically reports malware or damage, stop there. [Apple’s guide to opening downloaded apps](https://support.apple.com/en-us/102445)

The packaged alpha currently comes in the two Mac editions above. Windows and Linux build instructions are in the [project README](../README.md).

## Add your first buddy

Only one of you needs to share an invite. Suppose you’re inviting Sam.

1. **On your computer**, click **Add Buddy**, then **Copy My Invite**. Paste the whole invite into a private email or message to Sam. It begins with `vaim1.`. Your screen name alone won’t get Sam to your Buddy List.
2. **On Sam’s computer**, Sam signs on, waits for **Online**, clicks **Add Buddy**, and pastes your invite into **Paste your friend's VAIM invite**. Sam can leave the group as **Buddies** or type a group name, then click **Add Buddy** in the dialog.
3. **Back on your computer**, look near the top of your Buddy List for the message that Sam wants to add you. Click **Accept**. You’ll now appear on each other’s lists. On the **Online** tab, double-click Sam’s name to open an IM, type a message, and press **Enter** or click **Send**.

![VAIM’s Buddy List in the offline demo. cassetteKid is online, paperSatellite is away, and pixelPilot is offline.](images/buddy-list.png)

The screenshot shows sample buddies from the demo. Your own list starts empty. A green dot means a buddy is online, a yellow note means they’re away, and an empty circle means they’re offline. Hover over a name to read its status. A group marked **Buddies (2/3)** has two of its three members online, including anyone who is away.

## Have a conversation

Each buddy gets a separate IM window. Use the toolbar above the typing area to change your font, color, bold, or italics. **Enter** sends the message and **Shift+Enter** starts a new line. A **✓** beside your message means your friend’s app received it. They may still be away from their keyboard.

If you see **Unconfirmed · Retry**, VAIM hasn’t received a delivery confirmation. Wait until you’re both online again and click **Retry** beside the original message. That lets your friend’s app recognize a repeat if the first copy already arrived. If your friend is offline, you can type a draft and send it yourself when they return.

Closing an IM window keeps its conversation and draft available until you sign off. Double-click the buddy again to pick up where you left off. **My AIM → Sign Off** or quitting VAIM clears your local conversations and drafts. Your friend’s copy lasts for their own session.

## Set an away message or edit your profile

Click **Away…** at the bottom of the Buddy List. Give the message a **Name** you’ll recognize later, such as “Dinner,” then type what you want your friends to read, such as “Back around eight.” Click **Save and Go Away**. You can still receive IMs. Each buddy gets your automatic reply the first time they message you during that away period. Click **I’m Back** when you return. Next time, you can pick “Dinner” from **Saved messages**.

For something you’d like buddies to see whenever you’re online, choose **My AIM → Edit Profile…**, pick a buddy icon, write a little about yourself, and click **Save Profile**. To read a friend’s profile or away message, select their name and click **Get Info**. You can silence the arrival, departure, and IM sounds under **My AIM → Mute sounds**.

## Organize your Buddy List

To move a friend into a group, click **List Setup**, select their name, then choose **Move to Group…**. Enter a group name and click **Move Buddy**. Switch back to **Online** to open conversations by double-clicking. The arrow beside a group folds or expands its list.

To block someone, right-click their name (Control-click on a Mac) and choose **Block Buddy**. This removes them from your list, clears your IM window with them, and stops VAIM from answering their messages or presence requests. You can also choose **Block** on an incoming buddy request. To reconnect later, open **My AIM → Blocked Buddies…**, find the entry by its short ID, and click **Unblock**. You’ll need to add each other again through an invite.

## When something doesn’t work

**Copy My Invite is unavailable.** Check the status beside your own screen name. A count such as **Connecting · 82 peers** means VAIM has found other computers on Veilid and is still setting up your connection. Keep the app open until it says **Online**. This can take several minutes. If it says **Local demo**, quit and open VAIM normally to use real invites.

**My buddy is pending, or Send is unavailable.** Have both people check their own connection first. For a pending buddy, the person who shared the invite needs to accept the request in their Buddy List. For an existing buddy, both apps need to be online and the message box needs to contain text. An away buddy can still receive your IM. After Wi-Fi drops or a computer wakes from sleep, leave the window open so your draft stays available while VAIM reconnects.

**I changed my screen name or moved to another Mac.** On the same computer, you can enter a new screen name at sign-on and keep your buddies. Your local profile holds the identity behind that name, along with your Buddy List, saved away messages, and preferences. Starting fresh on another Mac creates a new identity, even if you type the same name. Exchange a new invite so friends can reach you there. Keep your profile files private and share only the invite from **Copy My Invite**.
