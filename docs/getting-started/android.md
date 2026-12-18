# Android app

Streamline as an app on your Android phone (Android 8 or later, 64-bit ARM), connected to
your household's Streamline server. It's the same Streamline as in the browser, with your
server's address and a key of its own instead of a browser session.

!!! note "Online only, for now"
    The app needs the server: without a connection, changes aren't kept (as in the browser).
    Working offline like the [desktop app](desktop.md) may come later.

## Install

Download `streamline-android-<version>-arm64.apk` from the
[release](https://github.com/Laurits7/Streamline/releases) on the phone and open it. Android
asks once to allow installing apps from your browser or file manager. Updates install the
same way, over the old version.

## Sign in

On first start, enter your server's address (the one you open in the browser, for example
`https://todo.example.org` or `streamline.lan:3000`), your user name and password. The phone
signs in once and keeps its own key; the password isn't stored. The key is listed under
**Settings → Account → API tokens** as *Android app*, and **Sign out of this phone** removes it.

A server address without `https://` means plain `http://`, fine on your home network. Away
from home, use HTTPS (see [HTTPS](https.md)).

## Notifications

Reminders, planning prompts and the other notifications you turned on in **Settings →
Notifications** show as phone notifications while the app runs, also in the background until
Android stops it. Android asks once whether the app may show notifications.

To get them even when the app is closed, the installable web app (open Streamline in Chrome,
then *Install app*) uses push notifications instead; the two can be used side by side.

## Not in the app yet

- Downloading exports and backups: use the browser.
- Working offline.

## Build it from source

You need Rust with the `aarch64-linux-android` target, the Android SDK and NDK (set
`ANDROID_HOME` and `NDK_HOME`), Java 17, Node and the Tauri CLI (`cargo install tauri-cli`).
Then:

```sh
(cd web && npm ci && npm run build)
cd crates/android
cargo tauri android build --apk --target aarch64
```

Without a signing key (`gen/android/keystore.properties`, see
[Releasing](../development/releasing.md#android-signing-key)) the release APK is unsigned and
won't install; `cargo tauri android build --apk --debug` makes one signed with a debug key for
testing.
