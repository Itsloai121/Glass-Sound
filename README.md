<div align="center">

<img src="assets/banner.svg" alt="Glass Sound: every sound in your browser, in one glass bubble" width="100%">

<br>

**A Brave extension that finds everything playing in your tabs and lets you control it from one floating bubble. Its brain is written in Rust.**

![Rust](https://img.shields.io/badge/Rust-WebAssembly-A855F7?style=for-the-badge) ![Platform](https://img.shields.io/badge/platform-Brave-A855F7?style=for-the-badge) ![Version](https://img.shields.io/badge/version-2.0.2-A855F7?style=for-the-badge) ![License](https://img.shields.io/badge/license-MIT-A855F7?style=for-the-badge)

| 166 KB | 63 of 63 | 17 | 0 |
|:---:|:---:|:---:|:---:|
| download | browser checks match version 1 | Rust unit tests | servers, accounts or trackers |

[Introduction](#-part-1--introduction) · [Use it safely](#-part-2--how-to-use-it-and-run-it-safely) · [How it works](#-part-3--deep-dive-how-it-works) · [Security & scope](#-part-4--security-scope--metadata)

<img src="assets/demo.gif" alt="The bubble opens into a glass window, a song's volume is lowered, the song is paused, and the bubble is dragged to the other side" width="85%">

<sub>The real extension on made-up sample pages.</sub>

</div>

---

## 💡 Part 1 · Introduction

### The problem

Something is playing, but in which tab? You click through ten of them to find one video, and turning a song down means leaving the page you are reading.

### The idea

One small glass bubble floats on every page and shows how many tabs are playing. Click it, and every player is there as a card with its picture, title and controls.

<img src="assets/one-bubble.svg" alt="Sound hides in many tabs. One bubble counts what plays. A click shows every player with pause, seek, volume and mute." width="100%">

| What you get | Why it helps |
|---|---|
| **A card for every tab with sound** | See what is playing, and where, at a glance |
| **Play, pause, seek, skip 10 seconds, loop** | Control a video without leaving your page |
| **A volume slider per tab** | Quiet music next to a loud lesson |
| **Previous and next track** | They do what the site's own buttons do |
| **Picture in picture** | Keep a video on top of everything with one click |
| **Pause all and Mute all** | Instant silence when someone calls |
| **A border that moves with the music** | You see that something plays without reading |

### The goal

> Control any sound in the browser in one click, without looking for its tab.

### Version 1 and version 2

Version 1 was written in JavaScript. Version 2 does the same things with its logic in Rust, which the browser runs as WebAssembly (a compact format for fast code). Both were tested with the same script, on the same computer.

| | Version 1 (JavaScript) | Version 2 (Rust) |
|---|:---:|:---:|
| **The same scenario in a real browser** | 63 results | the same 63 results |
| **JavaScript written by hand** | 1,378 lines | 140 lines |
| **Drawing the moving border, per second** | 61 to 74 ms | 62 to 65 ms |
| **Script time when a page opens** | 6.5 ms | 15.8 ms, once |
| **A tab opened in the background** | loads the bubble right away | loads nothing until you look at it |

<sub>Measured in December 2026 in a hidden Brave window. Rust is not faster everywhere: starting it costs each page about 10 ms more. What it brings is code where the compiler catches mistakes, and logic that can be tested without a browser.</sub>

<details>
<summary><b>More pictures</b></summary>

<br>

<img src="assets/panel.png" alt="The panel with a playing video and a live stream, made-up sample data" width="410">

<sub>Made-up sample data.</sub>

</details>

---

## 🚀 Part 2 · How to use it and run it safely

### What you need

| Requirement | Why |
|---|---|
| Brave | The browser it was made for and tested in |
| Nothing else | The download is ready to use |

### Install

**1.** Download `glass-sound-2.0.2.zip` from the [Releases page](https://github.com/Itsloai121/Glass-Sound/releases) and unzip it. Keep the `glass-sound` folder somewhere it can stay: Brave reads it from there.

**2.** Open this address in Brave:

```text
brave://extensions
```

**3.** Turn on **Developer mode** (top right), click **Load unpacked** and choose the `glass-sound` folder.

You should see the Glass Sound card in the list, and a purple bubble at the side of your open pages.

### Use it

| Do this | And this happens |
|---|---|
| Click the bubble, or the toolbar button | The window opens |
| Drag the bubble | It springs to the nearest side and stays there in every tab |
| Click a picture | You go to that tab |
| Press <kbd>Esc</kbd> or click outside | The window closes |
| Click **Hide bubble on …** at the bottom | No bubble on that site. The toolbar button still opens it |

### Run it safely

> [!WARNING]
> Glass Sound asks for access to **every website**, because sound can come from any of them. An extension with that access can see your pages, so only install a copy you trust: download it from this repo, or build it yourself.

- ✅ Compare the download's checksum with the one on the Releases page:

```powershell
Get-FileHash .\glass-sound-2.0.2.zip -Algorithm SHA256
```

- ✅ To limit it, open its **Details** in `brave://extensions` and change **Site access**.

> [!TIP]
> On Brave's own pages, such as settings, no extension may show anything. Click the toolbar button there, and the panel drops down from it.

<details>
<summary><b>Build it yourself</b></summary>

<br>

You need [Rust](https://rustup.rs). Add its WebAssembly target once:

```powershell
rustup target add wasm32-unknown-unknown
```

Then, in the project folder:

```powershell
cargo xtask
```

It ends with a line that starts with `Ready:`, and `dist\glass-sound` is the folder to load in Brave.

Run the unit tests:

```powershell
cargo test
```

Run the whole scenario in a hidden, muted Brave (Python 3, no packages):

```powershell
python tests\compare.py dist\glass-sound result.json
```

`result.json` lists what happened. Run it on two builds and compare the files. A line that starts with `never happened` is a failure.

</details>

<details>
<summary><b>Something went wrong?</b></summary>

<br>

| What you see | What to do |
|---|---|
| No bubble on one site | You may have hidden it there. Click the toolbar button, then **Show bubble on …** |
| No bubble on Brave's own pages | The browser doesn't allow it. Use the toolbar button |
| No bubble at all after moving the folder | Click **Load unpacked** again and choose its new place |
| A tab is missing from the list | Players appear once they make sound. A muted video doesn't count |
| "Next" is grey | That site offers no next track |
| Picture in picture shakes its button | The site or the video refused it |

</details>

---

## 🔬 Part 3 · Deep-dive: how it works

### The big picture

```mermaid
flowchart LR
    A["A video plays"] --> B["Watcher<br>in the page"]
    B --> C["Background"]
    C --> D["Panel<br>one card per tab"]
    D -- "your click" --> B
```

**1. The watcher finds players.** It waits for the browser's own "something plays" events and reads the title, picture, time and volume. It starts only when a page makes its first sound.

**2. The background connects everything.** It passes each report to the open panel, remembers the last one for later, and counts the playing tabs for the bubble.

**3. The panel draws the cards.** A click goes straight back to the right player. Between reports it works out the position of the progress bar itself, so pages don't have to send the time again and again.

**4. The bubble stays apart from the page.** It lives in a closed box (a shadow root), so a website can't restyle it by accident.

<details>
<summary><b>Where Rust ends and JavaScript begins</b></summary>

<br>

A browser starts every extension with JavaScript, so a little of it has to stay:

| File | Why it can't be Rust |
|---|---|
| `content.js` | Loads the Rust code into a page, only when it is needed |
| `background.js` | The browser wants every listener in place at once, before Rust has loaded |
| `panel.js` | Two lines that start the panel |
| `pip.js` | One line. Picture in picture only opens right after a real click, and this keeps it one |
| `page-hook.js` | Runs inside the website's own code, to find hidden players and the site's next and previous buttons |

Everything else is Rust: finding players, the bubble, dragging, the waves, the panel and the background.

</details>

<details>
<summary><b>How it stays light</b></summary>

<br>

- Players report when something changes. Only while the panel is open does a playing page also report every 5 seconds.
- The border is drawn only while the window is open. It slows to about 30 pictures a second when nothing plays, and stands still if your system asks for less movement.
- The panel loads when you point at the bubble, and is removed 30 seconds after closing.

</details>

<details>
<summary><b>What each file does</b></summary>

<br>

```text
crates/core/        the rules, with no browser in them (tested with cargo test)
  sound.rs          players, their order, times
  place.rs          where the bubble and its window go
  wave.rs           the shapes of the moving border
  art.rs            choosing a picture
crates/web/         the browser's functions, events and timers for Rust
crates/page/        runs in web pages
  watcher.rs        finds players and does what the panel asks
  bubble.rs         the bubble: dragging, opening, hiding
  bubble/border.rs  draws the waves
crates/app/         runs in the extension
  background.rs     connects pages and panels, counts, badge
  panel.rs          the panel, with panel/card.rs for one card
extension/          manifest, thin JavaScript, panel page and icons
xtask/              the build command
tests/compare.py    the browser scenario
```

</details>

---

## 🔒 Part 4 · Security, Scope & Metadata

### Security

| Question | Answer |
|---|---|
| **What does it read?** | Titles, pictures, times and volume of players, and the titles and addresses of your tabs |
| **What does it change?** | Only the players you control. It also puts hidden players into the page so that it can find them |
| **Does it use the internet?** | It has no server and sends nothing out. Covers and site icons load from the websites they belong to |
| **What does it keep?** | On your computer: the bubble's place, the sites where you hid it, and the number of playing tabs. The list of players stays in memory until Brave closes |

| Permission | Why |
|---|---|
| **All websites** | Sound can play anywhere, and the bubble shows everywhere |
| `tabs` | To show which tab plays, mute it and go to it |
| `scripting` | To reach tabs that were open before you installed it, and for picture in picture |
| `storage` | To remember the few things above |

To remove everything, click **Remove** in `brave://extensions` and delete the folder.

**Found a bug?** Open an [issue](https://github.com/Itsloai121/Glass-Sound/issues). **Found a security problem?** Report it privately from the repo's [Security tab](https://github.com/Itsloai121/Glass-Sound/security), so it can be fixed before everyone knows about it.

### Scope

| ✅ It does | ❌ It doesn't |
|---|---|
| Control video and audio on websites | Control other programs on your computer |
| Mute any tab, even a game | Pause or seek sound that has no player, such as a game's |
| Keep working on strict sites like GitHub and WhatsApp Web | Record, download or change the sound |

**Known limits:** tested in Brave on Windows only. Other Chromium browsers (version 103 or newer) may work but weren't tested. x.com could not be tested, because it refused the hidden test browser.

### Metadata

| | |
|---|---|
| **Version** | 2.0.2 |
| **Status** | Working |
| **Language** | Rust, with a little JavaScript, HTML and CSS |
| **Tested on** | Brave on Windows 11 |
| **License** | [MIT](LICENSE) |
| **Author** | [Itsloai121](https://github.com/Itsloai121) |

<details>
<summary><b>Changelog</b></summary>

<br>

| Version | What changed |
|---|---|
| **2.0.2** | The download no longer contains folder names from the computer it was built on. Nothing else changed |
| **2.0.1** | On Brave's own pages, the panel drops down from the toolbar button instead of opening a separate window |
| **2.0.0** | Rewritten in Rust. Same features and look. Background tabs load nothing until you look at them |
| **1.9.0** | The last JavaScript version |

</details>

---

<div align="center">

**More from Itsloai121**

[AUB Extension](https://github.com/Itsloai121/AUB_Extension): see how much of your Claude and ChatGPT limits you have used, right on the chat page
<br>
[DiskCanopy](https://github.com/Itsloai121/DiskCanopy): see which folders and files use up your disk

</div>
