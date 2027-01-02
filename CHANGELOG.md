# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [0.1.7] - 2027-01-02

### Added

- Turn on **Colorful Channels** in **General → App** to see channel icons in the colors you chose in Zulip. In **Feed**, the channel and topic above each message have a light tint of that color. [`34e3694`](https://github.com/airstrike/canard/commit/34e36942e8d5f5cd3aa3b6c2cdcf1c74e2831e9a) [`2baafce`](https://github.com/airstrike/canard/commit/2baafcee246404cfb63faf549011c8872169b69b) [`aecdeed`](https://github.com/airstrike/canard/commit/aecdeed3a66814eb8ea9f6305773a83bd92297f9)
- Open the member list in **Recent** and **Feed** with the same button at the top as in channels. [`430e60b`](https://github.com/airstrike/canard/commit/430e60bea995979e8f31fb94dd79ee183f948bda)
- You can now follow links like #391 to an issue if your organization’s admins set them up in Zulip. [`70e79fa`](https://github.com/airstrike/canard/commit/70e79fa055549839e63db5b0cd9939e3dab339b5)
- On macOS, turn on **Keep Running in Menu Bar** in **General → App → Window** to close the window without quitting Canard. Click the menu bar icon to hide or show the window or right-click it to open or quit Canard. [`c979876`](https://github.com/airstrike/canard/commit/c979876baa4d192be9a6923e00ee0500c9dd320a) [`cb245b8`](https://github.com/airstrike/canard/commit/cb245b89c6bd2b43df4ca48b50a17e609a50e45c)

### Changed

- In **Recent**, you now see the total unread count in one badge to the right of each topic. It’s red if someone mentioned you in an unread message and gray otherwise. [`b3c2fef`](https://github.com/airstrike/canard/commit/b3c2fef2540fbadaac67b86bb5fba101b10129f9)
- All unread badges are now round and have ∞ in place of counts above 99. [`779ad8a`](https://github.com/airstrike/canard/commit/779ad8a5911d103cbeb235ff8b5f2df3ac4a4f6b)
- Right-click a thread or post in the sidebar and choose **Open in Split View** to read it beside its channel. You only see **Open in Full View** when you already have it open beside its channel. [`743b530`](https://github.com/airstrike/canard/commit/743b53045f0b2a8a4570d50fbf84d289880aca74)
- On Windows and Linux, if you start Canard again, you get the existing window instead of a second copy of Canard. [`2120ac8`](https://github.com/airstrike/canard/commit/2120ac8b23fa5bf6e4370c24b8327f5d942a4e66)

### Fixed

- You no longer see the messages and date shift when you clear the red **NEW** marker on the first message of the day. [`de6553b`](https://github.com/airstrike/canard/commit/de6553b8be86cedb7a32e365a168bcbd398c1c1d)

## [0.1.6] - 2026-12-30

### Added

- You can now update the Linux AppImage with a tool like AppImageUpdate. If you’re on 0.1.5 or earlier, you’ll need to download the next AppImage by hand once. [`ae3ef79`](https://github.com/airstrike/canard/commit/ae3ef79c941ffd006fb554cbb6ca390dd4baadc6)

## [0.1.5] - 2026-12-27

### Added

- Open an image and use **←** and **→** or click the on-screen arrows to browse images in the same message. The keys are listed under **Messages** in **Keyboard Shortcuts**. [`82a94ab`](https://github.com/airstrike/canard/commit/82a94ab79b8615b182dab462dcdfd414e3cdb664) [`97f32e8`](https://github.com/airstrike/canard/commit/97f32e842cd6d46fc4d36ed7f35d9e342443b31a) [`c89f3f7`](https://github.com/airstrike/canard/commit/c89f3f7b32bc63a2fdce8d0b6855df0fe2cff57c)
- Click a pasted image to preview it before sending, even while it uploads. Use the arrows to browse images in the same draft. Press **Esc** to resume typing where you left off. [`f72efcb`](https://github.com/airstrike/canard/commit/f72efcb4f3e13e9b83df493f8f61ba7c25e4e4ce) [`2004cff`](https://github.com/airstrike/canard/commit/2004cff1543cacc41739bc5c95d6608f618073a2) [`70d4164`](https://github.com/airstrike/canard/commit/70d41644b4f45fa57325d688dc72081778b40055)
- Press **Shift+Esc** to mark all channels on the current server as read immediately. Direct messages and other servers keep their unread counts. The shortcut does nothing in Direct Messages or People. [`ea46837`](https://github.com/airstrike/canard/commit/ea46837ac54f8f5223d0b85392fbce19b8cce3a9) [`3b22e85`](https://github.com/airstrike/canard/commit/3b22e85ebfcfd467c0b1243830e4ee47ab3d0fb0)
- Use **Back** and **Forward** at the top left of the window or the side buttons on your mouse to retrace visits to channels, topics, Recent, Feed and direct messages across organizations. [`21f3c58`](https://github.com/airstrike/canard/commit/21f3c58d27beb65f085d23a27d5dad909b3823eb) [`ffd4e8d`](https://github.com/airstrike/canard/commit/ffd4e8dea449c62460c65d14749fda835d3d8b7b)
- Open **Recent** at the top of the channel list to see topics in order of their latest message. Filter by text or show only unread topics. [`674e675`](https://github.com/airstrike/canard/commit/674e675879c69abb8dfdd7e518d197c825b2b785) [`f3e15fb`](https://github.com/airstrike/canard/commit/f3e15fb9f00a02bedf335716fb08ae701ecd8454)
- **Feed** brings unmuted channel messages together in chronological order. Click a message to open its original topic. Browsing Recent or Feed leaves your unread counts alone. [`674e675`](https://github.com/airstrike/canard/commit/674e675879c69abb8dfdd7e518d197c825b2b785) [`f3e15fb`](https://github.com/airstrike/canard/commit/f3e15fb9f00a02bedf335716fb08ae701ecd8454)
- In **Recent** and **Feed**, hovering over a channel increases the contrast of its #, name and chevron. Click the # or channel name to open the whole channel. Click the chevron or topic name to open that conversation. [`e8d8cdc`](https://github.com/airstrike/canard/commit/e8d8cdc76c298939155cf89020ff662c634e6553) [`8cdcf23`](https://github.com/airstrike/canard/commit/8cdcf23b26d1cc5eda58714f338730caed9a8164) [`b2a5b32`](https://github.com/airstrike/canard/commit/b2a5b320b80ae28215560a198164ac773681aa55)
- Right-click empty space in the channel list to toggle **Hide Muted Channels**, **Hide Recent** or **Hide Feed** for that organization. You can also right-click Recent or Feed to hide it, then uncheck it in the channel list menu to bring it back. [`674e675`](https://github.com/airstrike/canard/commit/674e675879c69abb8dfdd7e518d197c825b2b785)

### Changed

- The server menu’s **Mark All Channels as Read** still asks for confirmation and leaves individual and group DMs unread. **Mute Organization** now silences only channel notifications. DMs follow your personal notification settings. [`caf0ca8`](https://github.com/airstrike/canard/commit/caf0ca89f4175a4b5b01e0035f07e4a816de6136)
- Messages fade into the composer as you scroll. When someone types, the background behind the typing indicator turns solid so the text stays readable. It fades back when they stop. [`c6be127`](https://github.com/airstrike/canard/commit/c6be1276d4dc315b746d0ae45c66857bda2abd59) [`523f02c`](https://github.com/airstrike/canard/commit/523f02cdbbacb4e4858e8d4c0e86582ae43f0949)
- Selected text in messages, drafts and text fields now has a softer tint of the theme’s accent color. The highlight adjusts to the background to keep the text readable. [`09b733d`](https://github.com/airstrike/canard/commit/09b733de2f68292c0d16b3101e20266fb90a0714) [`b609c3c`](https://github.com/airstrike/canard/commit/b609c3cd10af4a42b12683ff4d0ab512ce197a9a)

### Fixed

- Mouse Back and Forward now work even when the control under the pointer handles the press. Canard also recognizes browser keys and, on macOS, horizontal swipe gestures and **⌘[** and **⌘]**. [`d1178b8`](https://github.com/airstrike/canard/commit/d1178b87a15dbe631789d2dd16ba8960ec819dfd)
- Unread DM avatars stay centered in the left sidebar and their badges stay visible as conversations appear and disappear. [`7a1f560`](https://github.com/airstrike/canard/commit/7a1f560632d815bd6a111ec4461ce178666d561c)
- The account bar and composer now share a solid color from the current theme, so the sidebar boundary no longer shows through the account bar. [`f97276a`](https://github.com/airstrike/canard/commit/f97276a2c89fc9c2d08a06c178c1c5fde289c256) [`f2c74f4`](https://github.com/airstrike/canard/commit/f2c74f4ea6c01ecde523b397aceb54983af405fb)

## [0.1.4] - 2026-12-27

### Added

- Turn on **Compact Chat** in **General → App** to see more messages at once in channels, threads and direct messages. Each message starts with a clickable name and an optional 24-hour timestamp, with no avatar. [`5f3e43d`](https://github.com/airstrike/canard/commit/5f3e43d06ded492c9a3ddd76dd7a56f9369a8dfb) [`0cc0f83`](https://github.com/airstrike/canard/commit/0cc0f835ebfe0d6121f8defc94da0b71603e4c41)
- Compact Chat shows presence icons beside names in channel and group DM member lists. It hides avatars and keeps role badges. [`3f1a663`](https://github.com/airstrike/canard/commit/3f1a6635498ecc809d09be2f5e9ae80dfb4ecafa)
- Compact Chat puts your status below the channel list and lines up your draft with the messages above. The server icons have the full height of the window. [`3155b96`](https://github.com/airstrike/canard/commit/3155b96f2664559915e18d5570f9ead3202ba5c3) [`0759d84`](https://github.com/airstrike/canard/commit/0759d84bc22bf87ca15709fecc9c3ab5a75372a0) [`3c32644`](https://github.com/airstrike/canard/commit/3c32644f5f1c0fd49a99e8181744381bc699c2dc) [`1ad5b67`](https://github.com/airstrike/canard/commit/1ad5b67965e4adf112870a1da5d2c1daa675a7e4)
- Turn off **Show Timestamps** in either chat layout to hide message times. Hover over a message to see its time beside the reply and reaction buttons. [`2f33957`](https://github.com/airstrike/canard/commit/2f33957872b5d385fd94f07f8dcb61a3ea0ad543)
- Choose **Blood** for a near-black background, warm text and crimson accents inspired by Hemoglobin for VS Code. You can also choose Blood just for code highlighting. [`5a3ace1`](https://github.com/airstrike/canard/commit/5a3ace119e256eaaf19023f80bd53279d7e0d18e)
- Choose **Interface Font** and **Code Font** separately in **Appearance → Fonts**. Search installed fonts and Google Fonts. Click the **×** to the left of a custom font to restore Hanken Grotesk for the interface or IBM Plex Mono for code. Canard downloads Google fonts when you select them and keeps them available offline. [`b740061`](https://github.com/airstrike/canard/commit/b7400611b392708676f1474707917709d80f267e) [`3626796`](https://github.com/airstrike/canard/commit/3626796bf0eb87fc63c1e1d9046eba94a6f55810) [`9c9904d`](https://github.com/airstrike/canard/commit/9c9904d106ff21c94f80e7f8de0d6970f95b2ab6) [`7e46f1c`](https://github.com/airstrike/canard/commit/7e46f1c9d2ce46a6f22117f4f206cb6d3049a4ab)
- In **Appearance → Fonts → Advanced**, choose **Interface**, **Messages** or **Code** to adjust size and weight. Messages and code also have letter spacing and line height controls. The sample conversation stays visible when you collapse **Advanced**. Use **×** to reset one value or **Restore all defaults** to reset all three groups and keep your chosen fonts. [`2554b78`](https://github.com/airstrike/canard/commit/2554b78d68e23e29e9f7855f10209c10ff03baf4) [`dca1488`](https://github.com/airstrike/canard/commit/dca14889e19849ce0552ba0de40afc648aacabe7) [`caf3d8f`](https://github.com/airstrike/canard/commit/caf3d8f3951e745f4e433190f3695900b4edf183) [`eaa7ee1`](https://github.com/airstrike/canard/commit/eaa7ee12bbd839fe392898db601d41e23b6ed373) [`effc919`](https://github.com/airstrike/canard/commit/effc919ad7bb2b7521bcbfb0e37f35e6a134e334)
- Choose Regular, Medium, Semibold or Bold independently for the interface, messages and code in **Appearance → Fonts → Advanced**. Drafts follow the message weight. Inline code now uses the same weight as code blocks, Regular by default. [`fbe2081`](https://github.com/airstrike/canard/commit/fbe20812abf3f3631b0fe28cd815e53c9684aded) [`676d165`](https://github.com/airstrike/canard/commit/676d165376f0753e6918fbd2406b5e452472254a)
- If you have trouble with GPU graphics, turn on **Use Software Rendering** in **General → App**. You can switch back without restarting Canard. [`2f33957`](https://github.com/airstrike/canard/commit/2f33957872b5d385fd94f07f8dcb61a3ea0ad543) [`b4c624a`](https://github.com/airstrike/canard/commit/b4c624ac1b28497fa8f2f7e1e8f27384361ced3d)

### Changed

- Settings now groups **Theme** and **Fonts** under **Appearance**. Find chat and rendering controls under **General → App**. [`7d9ef2a`](https://github.com/airstrike/canard/commit/7d9ef2ac1decb4fbd410f333bbfb729854dd46b6)

- In narrow windows, Settings shows section names without icons so larger text has more room. [`886e22f`](https://github.com/airstrike/canard/commit/886e22ffb7d9c025bf327c4ea32df23fa28c4fe0)
- You can now find **Colorful Names** in **General → App**, just above Compact Chat. [`0cc0f83`](https://github.com/airstrike/canard/commit/0cc0f835ebfe0d6121f8defc94da0b71603e4c41)
- Long names in quoted replies stay on one line so you can still see the quoted text. [`5f3e43d`](https://github.com/airstrike/canard/commit/5f3e43d06ded492c9a3ddd76dd7a56f9369a8dfb)

## [0.1.3] - 2026-12-26

### Changed

- You now see a tooltip only after you point at something for half a second. In the Appearance settings, you still see the names of themes and colors right away. [`33b86f3`](https://github.com/airstrike/canard/commit/33b86f3209a64e6f0b4b3a769979b85fd6c91b35)
- When you point at the gear, you now see a circle behind it instead of a square. [`3b8507e`](https://github.com/airstrike/canard/commit/3b8507efeb73a2da6ce139aad79f6ebe0816053d)
- You can now read Rust code in messages right away. The colors appear as soon as the highlighter loads. [`96c8973`](https://github.com/airstrike/canard/commit/96c897373a1c2cb28aefa5983cd0176fefa3de4a)
- Messages, reactions, statuses and the emoji picker now use Canard’s own drawings for all Unicode 18.0 emoji. Country flags also work on Windows. [`83ac303`](https://github.com/airstrike/canard/commit/83ac303999703d0fd41ca552b426c4a0ce09f877) [`dd339ec`](https://github.com/airstrike/canard/commit/dd339ec0b69bbb2ef29dc9f21b945343f5b0636d)

### Fixed

- When you opened a picture, you could see the conversation through the “Open in Browser” button. [`e0d75c6`](https://github.com/airstrike/canard/commit/e0d75c6e983456d9245c377a2a39658e7b3c5c83)
- When you opened a direct message, pictures from the channel you left kept loading, so pictures in the direct message could take longer to appear. [`908efa3`](https://github.com/airstrike/canard/commit/908efa3b0621611f8103493d1a74a6f3bfee9185)
- When someone wrote to a topic with different capital letters, such as “Lunch” instead of “lunch”, you didn’t see the message in the open topic, and the sidebar could show the topic twice. [`70faa41`](https://github.com/airstrike/canard/commit/70faa41513291ac56ff95bf33dd9f7324bbad384)
- New and moved messages now appear in the right topic whether your server sends the name as `topic` or `subject`. [`d02333c`](https://github.com/airstrike/canard/commit/d02333c49cd5bd8d380c9c5356cafa05f3529e78) [`4777db3`](https://github.com/airstrike/canard/commit/4777db3343a1271b25ca17779fe19a1f5c61ea60)
- When you opened the emoji picker, the bottom row of emoji could be cut off. [`ac74e85`](https://github.com/airstrike/canard/commit/ac74e85b1c53a79a6bb44d0fab233f85540ebeb9)

## [0.1.2] - 2026-12-24

### Added

- When you reply to a message, you now see it highlighted in the conversation. [`82b9753`](https://github.com/airstrike/canard/commit/82b97534c8d18594e3d809877c406f714e38adf6)
- You now see messages from Zulip’s GitHub integration as cards. [`011e643`](https://github.com/airstrike/canard/commit/011e643d09a2af8ab98af3e7a419d1ee903d660a)
- Press Ctrl+Tab or Ctrl+Page Down to go to the next section of the settings. Add Shift to Ctrl+Tab, or press Ctrl+Page Up, to go back. [`8260ff6`](https://github.com/airstrike/canard/commit/8260ff639da5d73b29f26d09cafddc6f96bb1e81)
- You can now make a custom theme for dark mode and another for light mode. With Same as Device on, you can use both. [`a5cd40a`](https://github.com/airstrike/canard/commit/a5cd40a5d983a9e82ca6b6e33d38d659d14ae06a)

### Changed

- The “Gradient” setting is now called “Apply Gradient”. You can find it right below “Same as Device”. [`ef2c344`](https://github.com/airstrike/canard/commit/ef2c3449c073f1083ca81fa94d03642397b5c2d2)
- The “Replying to” bar is now easier to see. Click it to go to the message you’re replying to. [`82b9753`](https://github.com/airstrike/canard/commit/82b97534c8d18594e3d809877c406f714e38adf6) [`cbd86b6`](https://github.com/airstrike/canard/commit/cbd86b6984723b202bf9d22a3008d1d32c653bd3)
- In the Appearance settings, you now see the accent color of every theme, in a small corner of its tile. The border of the tile has the hue of the theme. [`97137fe`](https://github.com/airstrike/canard/commit/97137fe1baa8b0d2886ac491fb22704ecbeca0f4) [`c603bad`](https://github.com/airstrike/canard/commit/c603bad16bebf5e4095a7634e5f0ef26b169a518)

### Fixed

- On macOS 26, the app icon was blurry in the Dock. It’s now sharp. [`f6fbc7f`](https://github.com/airstrike/canard/commit/f6fbc7fe3101805b8e07f55f2260fd9bb4cc0cf4)
- When you clicked a reply, a search result or a link to a message, you saw the whole conversation load again. You now go straight to the message. If it’s an older one, you can keep reading while it loads. [`eb808bb`](https://github.com/airstrike/canard/commit/eb808bb8d7abc8c054f220c832026d29fe9ea3f8)
- You could lose your place in a conversation when the “new messages” bar appeared or disappeared. [`eb808bb`](https://github.com/airstrike/canard/commit/eb808bb8d7abc8c054f220c832026d29fe9ea3f8)
- In link previews, you could see codes such as `&#39;` instead of an apostrophe. [`47ed24c`](https://github.com/airstrike/canard/commit/47ed24cc09a9f085913c965c9402f96fb77346ec)
- When you pasted a picture, you had to click the message box again before you could type. [`09f928a`](https://github.com/airstrike/canard/commit/09f928a1de833e68cdb942ebe81cdfb8010281b5)
- When you pointed at “Jump to Present”, the messages behind it reacted too. The cursor is now a hand over the button. [`f5de605`](https://github.com/airstrike/canard/commit/f5de605e756f624946a8a2798b2155d25fe11610)
- In some themes, you couldn’t see a change when you pointed at a filled button. [`825978b`](https://github.com/airstrike/canard/commit/825978b3ec61546784fdb443cccb8a51959c8517)
- In the settings, you could point at a button without seeing it change. [`16e53ef`](https://github.com/airstrike/canard/commit/16e53ef4791f88c5353cb238e8586e86e14fa538)
- When you searched the settings for “preview”, you saw Notifications instead of Link Previews. You now see the best match first. A search for “gradient” no longer lists every theme. [`752d7f6`](https://github.com/airstrike/canard/commit/752d7f6e45c118025b28b30363bc57f39e0eadc1)

## [0.1.1] - 2026-12-23

### Added

- Hover over a reaction to see who reacted. [`dd3ce50`](https://github.com/airstrike/canard/commit/dd3ce50d2c625c12fbab6339f9079439430e8d46) [`a2514e9`](https://github.com/airstrike/canard/commit/a2514e9f3d454ea1faebb62ffbfdaad99e096fda)
- If more than three people reacted, open the Reactions dialog from there to see everyone grouped by emoji. [`a2514e9`](https://github.com/airstrike/canard/commit/a2514e9f3d454ea1faebb62ffbfdaad99e096fda)
- When you open Canard, the window is the same size and in the same place as when you last used it. On Linux with Wayland, only the size is the same. [`0d22ff3`](https://github.com/airstrike/canard/commit/0d22ff3a354b9b788085896831182b66823493c0)
- On Linux and Windows, you now see an icon beside the settings button when a new version is available. Click it to open the download page. [`296bb71`](https://github.com/airstrike/canard/commit/296bb71909a93ea4a86005eb90db7ed5ace7f6a5)
- You can now choose Tokyo Night Ultra and Tokyo City in Classic themes and in the Code Theme list. [`cf59aac`](https://github.com/airstrike/canard/commit/cf59aac3cace63dd5649843362b2f9580cc7c17c)

### Changed

- On macOS, you now choose when to download a new version. Click the icon beside the settings button once to download the new version and restart Canard. You can see how much you’ve downloaded in the ring around the icon. [`be3f68e`](https://github.com/airstrike/canard/commit/be3f68ea5ab2c772d5d69ba3f8e78d766915f13b) [`296bb71`](https://github.com/airstrike/canard/commit/296bb71909a93ea4a86005eb90db7ed5ace7f6a5)
- The setting for automatic downloads is now called “Notify me about new versions”. [`296bb71`](https://github.com/airstrike/canard/commit/296bb71909a93ea4a86005eb90db7ed5ace7f6a5)
- You can now use gradients with any built-in theme. They’re on by default. For flat colors, turn off “Gradient” in Appearance. [`a79d6e2`](https://github.com/airstrike/canard/commit/a79d6e2be7e0779d94f2b3043c63fc7514362d79) [`5e846e0`](https://github.com/airstrike/canard/commit/5e846e04520d8121f76491d11931ebd6cefba644)
- In Paper Light, you now see keywords such as `pub fn` in warm gray instead of purple. Only macros are purple. [`fdbef2e`](https://github.com/airstrike/canard/commit/fdbef2eafae9b52bab995290239865eda2dc3df0) [`17d11bb`](https://github.com/airstrike/canard/commit/17d11bbb5861aca11829d18bfe60430680b27e46)
- In Rust code blocks, you can now tell function calls like `HashMap::new` and macros apart from other names by color. In the Paper and icedcn themes, `self` is now red. [`7859359`](https://github.com/airstrike/canard/commit/78593593892f6e3943253b33781555445c951a4d)

### Fixed

- Custom emoji in reactions were tiny if the picture was wide or tall. They’re now larger and have the same proportions as the original picture. [`57a67b3`](https://github.com/airstrike/canard/commit/57a67b3d32a3e60080dc75a1393ef2a9025aa2ef)
- In the line above a reply, you now see the text of each link in the link color instead of raw Markdown. [`d74e164`](https://github.com/airstrike/canard/commit/d74e16416aee7a98a9869e1e81a8966f372da736)
- When two people had the same name, you could see the wrong profile picture and name color in the line above a reply. [`1ea145a`](https://github.com/airstrike/canard/commit/1ea145afad7e58e557bbe1c625e0ae987dd58b4e)
- You can now click the line above a reply to go to the original message. Before, nothing happened when you clicked it. [`1ea145a`](https://github.com/airstrike/canard/commit/1ea145afad7e58e557bbe1c625e0ae987dd58b4e)
- You can now dismiss the “New” line in a conversation by pressing Esc or sending a message. [`8e757f8`](https://github.com/airstrike/canard/commit/8e757f8cbe44ee61b0f45e56a2a8d61af5375821)
- In Classic themes and the Code Theme list, you now see code in the colors each theme’s authors chose. In Dracula, for example, keywords are pink and strings are yellow. [`3e110ac`](https://github.com/airstrike/canard/commit/3e110aca42d6ec83600db1d09c6f3d10bbf3802c) [`cf59aac`](https://github.com/airstrike/canard/commit/cf59aac3cace63dd5649843362b2f9580cc7c17c)
- In some Classic themes, you now see colors closer to those each theme’s authors chose. You’ll notice the biggest difference in the page and text colors in Tokyo Night Light and Oxocarbon. [`cf59aac`](https://github.com/airstrike/canard/commit/cf59aac3cace63dd5649843362b2f9580cc7c17c)
- In code blocks, you now see `//` in the same color as the rest of the comment. [`3b2e9bd`](https://github.com/airstrike/canard/commit/3b2e9bd57e7b11c1d510477f4c48d34986879173)

## [0.1.0] - 2026-12-23

First public release.

### Added

- Sign in to several Zulip servers at once and read all your direct messages in one inbox.
- Choose Chat, Unrolled, List or Gallery for each channel or for the whole server.
- Open any topic as a thread beside the chat.
- Press <kbd>Cmd</kbd> <kbd>K</kbd> to jump to a channel or a person.
- Pick your own colors and choose a separate theme for code.
- Download Canard for macOS on Apple silicon, Windows or Linux. You can get automatic updates on macOS only.

[unreleased]: https://github.com/airstrike/canard/compare/v0.1.7...HEAD
[0.1.7]: https://github.com/airstrike/canard/compare/v0.1.6...v0.1.7
[0.1.6]: https://github.com/airstrike/canard/compare/v0.1.5...v0.1.6
[0.1.5]: https://github.com/airstrike/canard/compare/v0.1.4...v0.1.5
[0.1.4]: https://github.com/airstrike/canard/compare/v0.1.3...v0.1.4
[0.1.3]: https://github.com/airstrike/canard/compare/v0.1.2...v0.1.3
[0.1.2]: https://github.com/airstrike/canard/compare/v0.1.1...v0.1.2
[0.1.1]: https://github.com/airstrike/canard/compare/v0.1.0...v0.1.1
[0.1.0]: https://github.com/airstrike/canard/releases/tag/v0.1.0
