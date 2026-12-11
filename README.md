<div align="center">
<img width="1200" height="475" alt="GHBanner" src="https://ai.google.dev/static/site-assets/images/share-ais-513315318.png" />
</div>

# AeroFast Pro

Fastener NPD engineering on the phone: cold-heading blank and cut-off sizing, tooling, heat treatment and
forging, the AI drawing scanner, the AI Co-Pilot, the 8D NPD engine and quality documents.

The app is written in Rust. The screens use [Slint](https://slint.dev). A few small Java classes handle what
Android offers only to Java: activity results, the share sheet, the clipboard and the Keystore.

The project started in AI Studio (https://ai.studio/apps/3ec9b983-8a5c-417d-8ab4-497ce3e6616d). The app in this
repository is the Rust rewrite, and GitHub Actions builds it.

## Download the APK

Every push to `main` builds a debug APK with GitHub Actions (`.github/workflows/build-apk.yml`).

- **Latest build:** [Releases → Latest APK](https://github.com/parandhama9999-creator/aero123/releases/tag/latest-apk). Open this on the phone, tap the `.apk`, and allow "install unknown apps" when asked.
- **Any build:** Actions tab → *Build APK* → pick a run → *Artifacts*.
- **Build on demand:** Actions tab → *Build APK* → *Run workflow*.

The app needs Android 8.0 or newer. The published APK contains no API key. Enter your Gemini key in the app
with the Key button at the top, which opens *AI provider & keys*.

Optional repository secrets (Settings → Secrets and variables → Actions):

- `DEBUG_KEYSTORE_BASE64`: the output of `base64 -w0 debug.keystore`. It keeps the signing key fixed, so each new APK installs over the previous one.
- `UPLOAD_KEYSTORE_BASE64`, `STORE_PASSWORD` and `KEY_PASSWORD`: with these set, each push to `main` also builds a signed release bundle (`.aab`) for Google Play. It is kept as a private run artifact.

## Updating from the Kotlin app

This app has the same app id as the earlier Kotlin version (`com.aistudio.aerofast.trmst`), so it replaces it.
When Android installs it as an update, the app keeps these settings on its first start:

- the part
- the language
- the shop defaults
- the machine setup
- the custom alloys

The Gemini key has to be entered again.

Android accepts an update only when it is signed with the same key as the installed app. If Android says
"App not installed", uninstall the old app first. Its settings are then lost.

## Project layout

| Folder | What it is |
|---|---|
| `app-rs/` | The app: Slint screens (`ui/`) and Rust code (`src/`) |
| `engine-rs/` | The calculation engine, a Rust library the app links. It is ported from the Kotlin engine and checked against that engine's answers on 900 golden parts (see `engine-rs/README.md`) |
| `android-rs/` | The Android package: manifest, icons and the Java glue |

## Build locally

**You need:**

- Rust (rustup)
- JDK 17
- the Android SDK with an NDK
- `cargo install cargo-ndk`

**Tests and a desktop window:**

```
cd app-rs
cargo test --release --lib     # app tests
cargo run --release            # the same app in a desktop window, data in ./.aerofast-data
cd ../engine-rs && cargo test --release   # engine tests, including the 900 golden parts
```

**The APK:**

```
rustup target add aarch64-linux-android armv7-linux-androideabi x86_64-linux-android
export ANDROID_HOME=<sdk> ANDROID_NDK_HOME=<sdk>/ndk/<version> ANDROID_JAR=<sdk>/platforms/android-<level>/android.jar
cd app-rs
cargo ndk -t arm64-v8a -t armeabi-v7a -t x86_64 -P 26 -o ../android-rs/build/rustJniLibs build --release --lib
cd ..
./gradlew :android-rs:assembleDebug   # android-rs/build/outputs/apk/debug/android-rs-debug.apk
```

A release build (`./gradlew :android-rs:bundleRelease`) is signed with the upload key. That key is either
`my-upload-key.jks` at the project root or the file named in `KEYSTORE_PATH`, with `STORE_PASSWORD` and
`KEY_PASSWORD` set. Never commit a keystore.

## Security

- AI provider keys are stored encrypted with a key held in the phone's Android Keystore. A key the phone cannot encrypt is kept in memory only and is never written to storage.
- No API key is built into the APK.
- App data is left out of Android backups (`allowBackup="false"`).
- The native library is built with LTO and stripped. That makes it much harder to read back than Kotlin bytecode.

### Production deployment

If you have already published your app in AI Studio, please
[request an upload key reset](https://support.google.com/googleplay/android-developer/answer/9842756#zippy=%2Crequest-an-upload-key-reset)
in Google Play Console.
