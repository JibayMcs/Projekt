---
title: Install Projekt
description: Install Projekt on Windows or Linux, and keep it up to date.
sidebar:
  order: 2
---

On Windows, an installer does everything in a few clicks. On Linux, an `install.sh` script does the same. In both cases, Projekt is installed **for your account only**, without administrator rights: this is what lets it update itself. You can also unzip an archive if you prefer a portable folder.

Projekt writes almost nothing elsewhere: its preferences (for example whether to check for updates) go in its configuration folder (`~/.config/projekt` on Linux), and during an update it creates a temporary folder next to its own folder, deleted afterwards.

Everything is on the [Downloads](../../telechargements/) page.

## Windows

**What you need:** 64-bit Windows 10 or 11, and a recent graphics card driver (DirectX 12 or Vulkan). The easiest way: install the latest driver from the maker of your card (NVIDIA, AMD or Intel).

### With the installer (recommended)

The installer is in French for now. The French labels are given below.

1. Download `Projekt-<version>-windows-x64-setup.exe` and double-click it.
2. Choose what you want to install:
   - **Projekt (obligatoire)**, the app itself (required), in `%LOCALAPPDATA%\Programs\Projekt` by default;
   - **Raccourci sur le bureau**, a desktop shortcut (a Start menu shortcut is always created);
   - **Dossier Claude**, the Claude folder: the files that connect Claude to Projekt;
   - **Plugin VST3 Projekt Link**, copied to the common Windows VST3 folder. This box is unchecked by default: if you check it, Windows asks for administrator rights for this step only.
3. Click **Installer** (install), then **Terminer** (finish).

To uninstall: Settings, Apps, Installed apps, Projekt, Uninstall.

### With the zip archive (portable)

1. Download the Windows archive.
2. Right-click it, then choose "Extract All". Pick a simple folder, for example `C:\Projekt`.
3. Keep the folders as they are. The program needs the files next to it (the video DLLs, the examples).
4. Double-click `projekt.exe`.

### The SmartScreen warning

On first launch, Windows may show "Windows protected your PC". This is normal for a program it does not know yet.

1. Click **More info**.
2. Click **Run anyway**.

Windows remembers it afterwards. If your antivirus also blocks the file, add the Projekt folder to its exceptions.

### Laptops with two graphics cards

Many laptops have an integrated card (Intel, AMD) and a powerful one (NVIDIA, AMD). Projekt asks for the powerful one. To check, open a command prompt in the Projekt folder and type:

```
projekt.exe --info
```

The line shown gives the chosen card and the graphics backend in use. If it is the integrated card, go to Settings, System, Display, Graphics, and choose "High performance" for `projekt.exe`.

## Linux

1. Download the `tar.gz` archive.
2. Extract it:

   ```
   tar xzf <archive-name>.tar.gz
   ```

3. Install Projekt for your account, without sudo:

   ```
   sh Projekt/install.sh
   ```

   The script copies Projekt to `~/.local/opt/projekt`, creates the `~/.local/bin/projekt` command, the application menu entry and the icons. You can safely run it again, for example after downloading a new archive. If `~/.local/bin` is not in your `PATH`, it tells you: start Projekt from the application menu instead.
4. To uninstall:

   ```
   sh ~/.local/opt/projekt/install.sh --uninstall
   ```

   Your preferences (`~/.config/projekt`) are kept.

Without installing, you can also run `./projekt.sh` from the extracted folder. This launcher tells the program where to find the ffmpeg libraries shipped in `lib/`: running `./projekt` directly does not find them. The `README.txt` file in the archive sums up these commands.

You need a graphics driver that supports Vulkan or OpenGL (the standard drivers of your distribution are enough). Video uses ffmpeg: if it is missing, the error message of the Video node tells you.

## Check that everything works

In a command prompt on Windows, from the Projekt folder:

```
projekt.exe --version
projekt.exe --info
```

On Linux, in a terminal (after `install.sh`, the `projekt` command is enough; otherwise use `./projekt.sh` from the extracted folder):

```
projekt --version
projekt --info
```

The first one shows the version number. The second one shows your graphics card. If it shows an error, go to [FAQ and troubleshooting](../depannage/).

## Automatic updates

At startup, Projekt checks whether a newer version exists. If there is one, it offers it to you: you don't need to go back to the website.

- **Nothing changes without your approval.** Projekt announces the new version, and you decide.
- **To check by hand**, open the **Help** menu, then click **Check for updates…**.
- **To turn off the check at startup**, open the **Help** menu and uncheck **Check for updates at startup**. This is useful on a stage computer without internet: Projekt then never looks on its own, and **Check for updates…** is still available.

- **What the update replaces.** It replaces the files in the Projekt folder, whether you installed it with the installer, with `install.sh` or from the archive: this is why the folder must stay writable by your account, which is what the installer and `install.sh` do. On Windows, the `Projekt Link.vst3` plugin and the `Claude` folder are not touched: to update them, run the latest installer again (or copy them again from the archive).

Tip: don't update right before a show. Do it a few days earlier, and test your projects.

## What next?

Move on to your [first project](../premier-projet/).
