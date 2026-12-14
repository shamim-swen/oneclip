<p align="center">
  <img src="docs/icon.png" width="112" alt="OneClip icon">
</p>

<h1 align="center">OneClip</h1>

<p align="center">
  <b>Clipboard history for macOS, in your menu bar.</b><br>
  Everything you copy — text and images — searchable and one keystroke away.
</p>

<p align="center">
  <a href="https://github.com/YOUR_USERNAME/oneclip-rust/releases/latest"><b>⬇ Download the latest release</b></a>
  &nbsp;·&nbsp; macOS 11+ &nbsp;·&nbsp; Apple Silicon &amp; Intel &nbsp;·&nbsp; Written in Rust
</p>

<p align="center">
  <img src="docs/hero.png" alt="OneClip popup opening from the menu bar" width="820">
</p>

---

## Features

- **Lives in the menu bar** — click the clipboard icon, or press **⌘⇧V** from any app.
- **Text and images** — screenshots and copied pictures are kept too, with thumbnails.
- **Instant search** — just start typing; the search box is always focused.
- **Paste straight back** — click an item or press **↵** and it's pasted into the app you were using.
- **Quick keys** — **⌘1 … ⌘9** paste the first nine items.
- **Star what you reuse** — starred items survive **Clear**.
- **Grouped by day** — "Today", "Yesterday"… with "just now", "5 min ago" timestamps.
- **Light & dark mode** — follows your Mac's appearance.
- **Starts at login** — runs quietly in the background; no Dock icon, no window.
- **Fast with long histories** — only the rows on screen are loaded, so it stays light on memory.
- **Private** — everything stays on your Mac, in a local SQLite file. No network, no account.

<p align="center">
  <img src="docs/themes.png" alt="OneClip in dark and light mode" width="820">
</p>

## Installation

<p align="center">
  <img src="docs/install.png" alt="Install steps: download, move to Applications, run one command" width="820">
</p>

**1. Download** `OneClip.zip` from the [latest release](https://github.com/YOUR_USERNAME/oneclip-rust/releases/latest).

**2. Unzip it** (double-click the zip) and **move `OneClip.app` into your `Applications` folder**.

**3. Open Terminal** (press ⌘ Space, type *Terminal*, press Return), paste this line and press Return:

```bash
xattr -dr com.apple.quarantine /Applications/OneClip.app
```

**4. Open OneClip** from Applications. The clipboard icon appears in your menu bar — enjoy! 🎉

> [!NOTE]
> **Why step 3?** OneClip isn't signed with a paid Apple Developer ID, so macOS blocks apps like it
> after a download ("OneClip can't be opened" or "is damaged"). That command removes the
> *downloaded from the internet* flag. You only need to do it once per Mac (and again after
> installing a new version).

### Allow auto-paste (recommended)

To paste for you, OneClip needs permission to press ⌘V. The first time you paste, macOS opens
**System Settings › Privacy & Security › Accessibility** — turn on **OneClip**.
Until then, OneClip still copies the item, and you press ⌘V yourself.

## Usage

| Action | How |
| --- | --- |
| Open / close OneClip | Click the menu bar icon, or **⌘⇧V** |
| Search | Just type |
| Paste an item | Click it, or select it and press **↵** |
| Paste item 1–9 | **⌘1** … **⌘9** |
| Copy without pasting | **⌘↵** or right-click |
| Star / unstar | **⌘S** or the ☆ button |
| Delete an item | **⌘⌫** or the 🗑 button |
| Switch All / Text / Images / Starred | **Tab** / **⇧Tab** |
| Move the selection | **↑ ↓**, **Page Up / Down** |
| Clear the search, then close | **esc** |
| Close | **✕** in the top-right corner, or click anywhere else |
| Clear history | **Clear** (click twice) — starred items are kept |

Hover any item to see its full text (or a larger image) and the exact time you copied it.

<p align="center">
  <img src="docs/search-and-settings.png" alt="Searching, and the settings menu" width="820">
</p>

### Settings

Click **⋯** in the popup, or right-click the menu bar icon:

- **Paste automatically** — paste into the app you were using (on by default).
- **Open at login** — start OneClip when you log in (on by default).
- **Quit OneClip**

OneClip keeps the last **500** items plus everything you've starred. Copying something again
moves it back to the top instead of adding a duplicate.

## Uninstall

1. Right-click the menu bar icon › **Quit OneClip**.
2. Delete `OneClip.app` from Applications.
3. Optionally remove its data and login item:

```bash
rm -rf ~/Library/Application\ Support/OneClip
rm -f ~/Library/LaunchAgents/dev.local.oneclip.plist
```

## FAQ

**The menu bar icon doesn't show up.**
On Macs with a notch, a crowded menu bar can hide icons. Quit a few menu bar apps, or hold ⌘ and
drag other icons to make room.

**Auto-paste stopped working after updating.**
macOS ties the Accessibility permission to the exact app build. In **System Settings › Privacy &
Security › Accessibility**, remove OneClip with **−**, then add it again with **+**.

**⌘⇧V clashes with "Paste and Match Style" in another app.**
OneClip uses ⌘⇧V everywhere while it's running. You can still open OneClip from the menu bar icon.

**Where is my history stored?**
In `~/Library/Application Support/OneClip/history.db`. It never leaves your Mac.

## Build from source

Requires Rust 1.89+ and the Xcode Command Line Tools (`xcode-select --install`).

```bash
git clone https://github.com/YOUR_USERNAME/oneclip-rust.git
cd oneclip-rust
./build-mac.sh
```

This produces a universal app (Apple Silicon + Intel) in `target/OneClip.app`, and a
`target/OneClip-<version>.dmg`.

### Publishing a release

Zip the app with `ditto` (it keeps the app's signature intact — some zip tools break it):

```bash
cd target
ditto -c -k --keepParent OneClip.app OneClip.zip
```

Then create a new GitHub release and upload `OneClip.zip`.

### Developing on Linux

The UI also runs as a plain window off macOS (no menu bar icon or hotkey), which is handy for UI work:

```bash
ONECLIP_DEMO=1 ONECLIP_DATA_DIR=/tmp/oneclip cargo run      # sample data
ONECLIP_DEMO=2000 ONECLIP_DATA_DIR=/tmp/oneclip cargo run   # + 2000 rows to test scrolling
ONECLIP_THEME=light ...                                     # force light mode
```

## Built with

[egui / eframe](https://github.com/emilk/egui) · [tray-icon](https://github.com/tauri-apps/tray-icon) ·
[global-hotkey](https://github.com/tauri-apps/global-hotkey) · [arboard](https://github.com/1Password/arboard) ·
[rusqlite](https://github.com/rusqlite/rusqlite) · icon from [Lucide](https://lucide.dev)
