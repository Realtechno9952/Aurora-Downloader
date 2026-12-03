# 🚀 Aurora Downloader V2.0.0 Beta 5 · Aurora Downloader

A maintenance release focused on **improved cookie privacy, more reliable update detection, and a cleaner project structure**.

## ✨ What's New

- **🔢 Fractional beta versions:** The version system now supports half-step releases, allowing versions such as Beta 5.5. The update checker correctly recognises Beta 5.5 as newer than Beta 5.
- **🔄 Improved update checking:** Update checks now use the new Aurora Downloader GitHub repository, with a fallback to the previous repository name.
- **⚡ Aurora Engine:** Faster YouTube downloads via the Rust-based Aurora Engine. Splits video into 8 MiB parts, downloads 8 at once, and verifies every byte. Enable in **Settings > Advanced > Faster YouTube downloads**.
- **🧹 Project structure cleanup:** Removed deprecated `aurora/` directory and engine CLI components. Consolidated engine source under `host/engine/`. New CI workflow: `.github/workflows/engine.yml`.

## 🔐 Privacy & Security Improvements

- **Better cookie-file protection:** Temporary browser cookie files are now stored in a dedicated Aurora Downloader folder.
- **Restricted folder permissions:** The helper attempts to restrict access to the temporary cookie folder to the current Windows user.
- **Improved cleanup:** Old cookie files left behind by interrupted downloads are cleaned up. Cookie files are also blanked before deletion as a best-effort cleanup measure.

## 🛠️ Installer & Project Improvements

- **Reorganised installers:** `install.bat` and `uninstall.bat` have moved into the `host` folder.
- **Updated installation instructions:** The README now reflects the new folder structure and installation process.
- **Cleaner project structure:** Removed the old `tools` directory and updated project documentation.

## 🔄 Updating from Beta 4.5

1. Download and extract the new Beta 5 release.
2. Open the `host` folder.
3. Double-click `install.bat` to refresh the helper registration and regenerate the Chromium extension copy.
4. Reload the extension in your browser if necessary.

**Important:** The installer and uninstaller are now located inside `host`, rather than the project root.

## 🧪 Still in Beta!

Aurora Downloader V2.0.0 is still under development. You may encounter bugs or unexpected behaviour.

Found something broken? Have an idea? Let us know through [GitHub Issues](https://github.com/Realtechno9952/Aurora-Downloader/issues).

**Thanks for helping make Aurora Downloader better!** 🌌 make sure when we make the ones for beta 5, its in the same style.