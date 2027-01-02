<div align="center">
  <img src="assets/icon.png" alt="Val's YouTube Downloader Logo" width="96" height="96" />

  <h1>Val's YouTube Downloader</h1>

  <p>
    <strong>A fast, lightweight, GPU-accelerated YouTube audio &amp; video downloader for Windows — built with Rust &amp; GPUI.</strong>
  </p>

  <p>
    <a href="https://valnahrok.github.io/Vals-Youtube-Downloader/"><img src="https://img.shields.io/badge/Website-Live-00f2fe?style=for-the-badge" alt="Website" /></a>
    <img src="https://img.shields.io/badge/100%25-Vibecoded-a855f7?style=for-the-badge" alt="100% Vibecoded" />
    <img src="https://img.shields.io/badge/Rust-2024-f97316?style=for-the-badge&logo=rust&logoColor=white" alt="Rust" />
    <img src="https://img.shields.io/badge/UI-GPUI%200.3-00f2fe?style=for-the-badge" alt="GPUI" />
    <img src="https://img.shields.io/badge/Platform-Windows%2064--bit-0078d4?style=for-the-badge&logo=windows&logoColor=white" alt="Windows 64-bit" />
    <a href="LICENSE"><img src="https://img.shields.io/badge/License-MIT-10b981?style=for-the-badge" alt="MIT License" /></a>
  </p>

  <br />

  <img src="assets/screenshot.png" alt="Val's YouTube Downloader Screenshot" width="820" />
</div>

<br />

## ✨ What It Does

**Val's YouTube Downloader** (`VYTD`) is a clean, native Windows desktop application for downloading single YouTube videos and full playlists directly to your PC — without bloated Electron runtimes, ads, or browser extensions.

Paste any YouTube URL (or click **Insert Link** to grab it straight from your clipboard), and the app takes care of the rest: fetching metadata, downloading streams in parallel, converting/merging with FFmpeg, and embedding high-resolution album cover art and audio tags automatically.

### Key Features

- **Single Videos & Playlists** — Paste a video or playlist link to queue items automatically with live speed, ETA, file size, and circular progress indicators.
- **Queue & Playback Controls** — Run up to **3 concurrent downloads**, pause/resume individual items, cancel active transfers, open downloaded files directly, or jump straight to their folder in Explorer.
- **Automatic Cover Art & Metadata Tagging** — Looks up high-res album artwork (iTunes, Deezer, or YouTube fallback) and writes clean **ID3v2.3** (MP3) and **Vorbis** (OGG) tags including title, artist, album, and embedded JPEG cover art.
- **Zero-Hassle Dependency Management** — Automatically downloads and manages `yt-dlp`, `FFmpeg`, and `Deno` in `%APPDATA%\ValsYoutubeDownloader\bin` on first launch, with a built-in updater and 24-hour startup update check cache.
- **Built-In Silent Auto-Updater** — Automatically checks GitHub Releases for new versions, shows localized release notes, verifies installer integrity via `SHA256SUMS.txt`, and installs updates silently with automatic app restart.
- **Native GPU-Accelerated UI** — Built on [GPUI](https://www.gpui.rs/) with a custom frameless Windows 11 titlebar, smooth toast notifications, an inline 5-tab Options panel, and **3 themes** (_Indigo_, _Dark_, and _Light_).
- **Automatic Language Detection** — Detects your Windows UI language on first launch (German on German Windows, English everywhere else) and can be switched anytime in Options.
- **Lightweight & Efficient** — Compact ~15.6 MB native executable, streaming file I/O with minimal memory footprint, and near-zero idle CPU usage.

---

## 🎵 Supported Formats & Qualities

| Format  | Type                | Available Quality Presets                                           | Metadata & Cover Art                      |
| :------ | :------------------ | :------------------------------------------------------------------ | :---------------------------------------- |
| **MP3** | Audio               | `128 kbps` · `192 kbps` · `320 kbps`                                | ID3v2.3 tags + embedded JPEG cover art    |
| **OGG** | Audio (Vorbis)      | `Normal (~128 kbps)` · `High (~192 kbps)` · `Very High (~320 kbps)` | Vorbis comments + embedded JPEG cover art |
| **MP4** | Video (H.264 / AAC) | `HD (720p)` · `Full HD (1080p)`                                     | Merged natively via FFmpeg                |

---

## 🤖 100% Vibecoded

This entire project — from the GPUI interface, custom frameless window chrome, and asynchronous download engine to the metadata tagger, icons, and Inno Setup installer — is **100% vibecoded** through iterative AI-assisted development.

Even though it was vibecoded end-to-end, it wasn't thrown together carelessly:

- Strict Rust linting with **0 warnings** under `clippy::all`, `clippy::pedantic`, and `clippy::nursery`
- Clean modular architecture (`src/downloader.rs`, `src/metadata.rs`, `src/updater.rs`, `src/app_updater.rs`, `src/settings.rs`, `src/ui/`)
- Unit-tested core logic (`cargo test`)
- Safe atomic settings writes, streaming downloads, and clean process lifecycle management

---

## 🚀 Installation

### Windows Installer (Recommended)

1. Download **`VYTD_<version>_x64.exe`** (e.g. `VYTD_1.1.4_x64.exe`) from the [Releases](../../releases) page.
2. Run the Inno Setup 6 installer (automatically matches your Windows language: German or English).
3. Launch **Val's YouTube Downloader** — on first startup, `yt-dlp`, `FFmpeg`, and `Deno` are fetched automatically.

---

## ❤️ Support & Credits

This started as a personal project, but it turned out so nice that anyone who wants to give it a try is welcome. If you like the player or find it useful, feel free to buy me a coffee to make up for all the headaches I've had arguing with the AI.

[![Support on Ko-fi](https://img.shields.io/badge/Support%20on-Ko--fi-ff5e5b?style=for-the-badge&logo=ko-fi&logoColor=white)](https://ko-fi.com/valnahrok)

Powered by great open-source tools:

- [yt-dlp](https://github.com/yt-dlp/yt-dlp)
- [FFmpeg](https://ffmpeg.org/)
- [Deno](https://deno.com/)
- [GPUI](https://www.gpui.rs/) & [lofty-rs](https://github.com/Serial-ATA/lofty-rs)

---

## 📄 License

This project is licensed under the **[MIT License](LICENSE)** — see the [LICENSE](LICENSE) file for details.

> Third-party tools (`yt-dlp`, `FFmpeg`, and `Deno`) are not bundled with this repository; they are downloaded separately at runtime and remain subject to their respective open-source licenses.

---

<div align="center">
  <sub>Developed with ❤️ by Valnahrok</sub>
</div>
