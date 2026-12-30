# VAIM — Veilid Analog Instant Messenger

I miss opening my buddy list and seeing who was around. Sometimes I’d catch a friend I hadn’t talked to in weeks. Sometimes I’d check their away message and find a song lyric that told me exactly how their afternoon was going. A little window in the corner of my desktop was enough to start a conversation.

That’s why I built VAIM. It’s a desktop instant messenger modeled on the Windows XP-era version of AIM. You pick a screen name, add your friends, and double-click a buddy to open an IM. You can upload your own buddy icon, choose a font color your friends will recognize, hear someone sign on while you’re doing something else, and put up an away message when you step out.

I wanted that experience back, and I wanted it to work without a company running the chat service. So I built VAIM in Rust and used Veilid, a decentralized network, to connect people.

## How it works

The first time you sign on, you choose a screen name and a local password. VAIM creates your identity on your computer and encrypts your saved profile, including your Buddy List. Your password unlocks that profile on your device. There’s no central account or email signup. You also get an offline recovery key to keep somewhere private in case you forget your password.

Say you want to add your friend Seanald. You click **Add Buddy**, copy your invite, and send it to Seanald through a channel you already use. You can also copy your invite right from your empty Buddy List once you’re online. Seanald pastes it into VAIM, and you get a buddy request to accept. You only need to make that introduction once. The next time you’re both signed on, you can see each other in your buddy lists and start chatting.

When you send Seanald a message, VAIM encrypts it so Seanald’s app can open it. Other computers on the Veilid network help carry it there without needing to read it. There’s no central VAIM server collecting everyone’s messages. You’ll see **Sending…** while VAIM waits for a receipt. If delivery stays unconfirmed, you can click **Retry** beside the message. When a check mark appears beside your IM, you know it reached Seanald’s app.

VAIM is built for live conversations, so you both need to be signed on to exchange messages. If Seanald puts up an away message, you can still send an IM and get an automatic reply. Lock VAIM when you step away and your conversations will be waiting when you unlock it. Signing off clears the conversation on your computer. Your buddy list, preferences, and favorite away messages stay there for next time.

*Modern privacy, analog soul.*

When you move to a new computer, you can take your screen name, Buddy List, and saved away messages with you in an encrypted backup. Restore the file during setup and your friends can still reach you using the invites they already have.

## Under the hood

I wrote the desktop app in Rust. The Buddy List and IM windows use egui, a Rust library that lets me draw the controls myself. That’s how the little toolbar above your message can look like something from the Windows XP days even when you’re typing on a Mac. The eframe framework runs the interface, Rodio plays the buddy sounds, and Tokio handles network work in the background so you can keep typing while VAIM looks up a friend.

I chose Veilid because I wanted two friends to be able to find each other again without either of them having to run a server. Each copy of VAIM runs its own Veilid node. Seanald’s invite gives your app the key to a record in Veilid’s distributed hash table. Think of it as a place where his app can post its current private route. If his laptop goes to sleep at home and wakes up on another network, his app can publish a fresh route in that same record. Your copy of VAIM already knows where to look.

VAIM also signs each message with your Ed25519 key and encrypts the signed packet for your buddy. At the other end, Seanald’s app opens the packet and checks the signature against the identity from your invite. The check mark in your IM window comes from a separate acknowledgment his app sends back.

## Download the beta

VAIM 1.0.0-beta.8 is available for macOS (Apple Silicon and Intel), Windows x64, Ubuntu 24.04 (AMD64 and ARM64), and Fedora 44 x86-64. Pick the package for your computer under **Assets** on the [beta.8 release page on GitHub](https://github.com/garrettmickley/VAIM/releases/tag/v1.0.0-beta.8).

If you have beta.5, beta.6, or beta.7, VAIM can offer beta.8 when you open the app. You can also choose **My VAIM → Check for updates…**. If you have beta.4 or earlier, quit VAIM, install the current package, and sign back in with your usual password. Choose **Later** if you’re still talking to someone.

## What’s new in beta.8

Say Seanald switches Wi-Fi just as you send him an IM. If he still appears online and his app hasn’t confirmed it after 12 seconds, VAIM checks for a new route and tries once more. If he already got the message during this session, his app sends another receipt without giving him a second copy or playing the sound again.

On a Mac, click VAIM’s Dock icon to bring back your minimized windows. You can also pick one conversation from the **Window** menu. Long messages and links wrap inside the IM window, even when you keep it narrow.

You can read the full [VAIM changelog on GitHub](https://github.com/garrettmickley/VAIM/blob/main/CHANGELOG.md) to see what’s changed since beta.1.
