# Developing ChoirBird

How to build, test and run ChoirBird. The rules (what never to commit, naming,
licences) are in `AGENTS.md`. How the code fits together is in
`docs/ARCHITECTURE.md`.

## Requirements

| Tool | Version used | For |
|---|---|---|
| macOS | 26+ (27 used) | iOS builds, Apple Vision tests |
| Rust | stable (rustup) | everything |
| Node + npm | 20+ | UI |
| Xcode | 26+ (iOS SDK 27.2 used) | iOS builds |
| tauri-cli | 2.x (`cargo install tauri-cli`) | `cargo tauri ios …` |
| xcodegen | `brew install xcodegen` | regenerating the Xcode project |
| Python 3 | 3.9+ | `tools/licenses.py`, OMR tools |
| cargo-llvm-cov | installed by `tools/coverage.sh` | coverage gate |

```sh
export PATH="$HOME/.cargo/bin:/opt/homebrew/bin:$PATH"
git clone https://github.com/hkhard/ChoirBird && cd ChoirBird
(cd app/ui && npm ci)
cargo test --workspace
```

Linux works for the core crates (`cargo test --workspace`). The Apple Vision
test only runs on macOS; elsewhere `recognize` returns `Unsupported`.

## Core crates

```sh
cargo test --workspace                       # all requirement tests
cargo test -p cantor-library lib_03          # one crate, filtered by requirement id
cargo clippy --workspace --all-targets -- -D warnings
bash tools/trace.sh                          # requirement -> test map (--strict fails on P0 gaps)
bash tools/coverage.sh                       # fails if a core crate is under 85%
```

## App backend and UI

```sh
(cd app/src-tauri && cargo test --lib && cargo clippy -- -D warnings)
(cd app/ui && npm run dev)                   # UI in a browser, backend calls fail (no Tauri)
(cd app/ui && npm run build)                 # production bundle for Tauri
(cd app/src-tauri && cargo tauri dev)       # desktop window with the real backend (starts vite itself)
```

### Swedish and English (NFR-10)

`node tools/i18n_check.mjs` is the test `nfr_10_sv_en_localisation_complete`.
It fails if a key in `app/ui/src/lib/i18n.svelte.ts` lacks Swedish or English,
if `t()` names a missing key, or if a Svelte file has literal user-visible text
(text between tags, `aria-label`, `title`, `placeholder`, `alt`, `label`, or a
literal string passed to `ask`/`confirmBox`/`alert`). Names such as Cantor and
PDF are allowed (see `ALLOW` in the script). CI runs it in the UI job.

### UI harness (scenarios and accessibility)

`tools/ui_harness` runs the real UI in Playwright WebKit at iPad mini size.
The Tauri backend is replaced by an in-memory mock (`mock.js`), and all
network traffic is blocked.

```sh
OUT=$TMPDIR/pw bash tools/ui_harness/run.sh harness   # feature scenarios
OUT=$TMPDIR/pw bash tools/ui_harness/run.sh a11y      # axe WCAG 2.2 AA, keyboard, 200% text
OUT=$TMPDIR/pw bash tools/ui_harness/run.sh all
```

Screenshots are written to `$OUT/shots`, and a failing step saves
`fail-<step>.png`.

**Scores:** the harness needs no private scores. It uses the public fixture
`fixtures/scores/mozart-lacrymosa/` (MusicXML unzipped from the `.mxl`, the
PDF, and `measures.json`). Regenerate the measure map with
`cargo run -q -p cantor-score --example layout_boxes -- <mxl> > measures.json`.
Forks and outside contributors can run it as is (done 2026-11-23).

## iPad

The app is iPad-only today (`tauri.conf.json`: `bundle.iOS`).

- **Signing:** builds are signed with the development team in
  `app/src-tauri/tauri.conf.json` (`bundle.iOS.developmentTeam`) and
  `gen/apple/project.yml` (`DEVELOPMENT_TEAM`).
- **Your own builds:** set your own team id and bundle identifier
  (`identifier`), then regenerate the project:

```sh
cd app/src-tauri/gen/apple && xcodegen generate
```

Build and install on a connected device:

```sh
(cd app/ui && npm run build)
cd app/src-tauri
cargo tauri ios build --target aarch64 --export-method debugging \
  --config '{"build":{"beforeBuildCommand":""}}'
xcrun devicectl list devices
xcrun devicectl device install app --device <UDID> gen/apple/build/arm64/Cantor.ipa
xcrun devicectl device process launch --device <UDID> <bundle id>
```

- The first launch after install can fail with a signature error. Retry
  after a few seconds.
- Launch fails while the device is locked.

### Notes on the iPad build

- **Demo scores:** `tools/bundle_demo_scores.sh` (run by `tools/ipad.sh`)
  fills `resources/scores` with exactly what `tools/demo-scores.txt` lists.
  Today that is Lacrymosa only. Run it before a manual `cargo tauri ios build`.
  Everything else is imported through Files or AirDrop.
- **Linking frameworks:** Apple frameworks used from Rust must be listed in
  `gen/apple/project.yml`, because the Rust code is a static library. Check
  the result with:
  `unzip -o Cantor.ipa -d x && otool -L x/Payload/Cantor.app/Cantor`.
- **Reading data off the device:**
  `xcrun devicectl device copy from --device <UDID> --domain-type appDataContainer --domain-identifier <bundle id> --source Documents/.perf.log --destination perf.log`.
  The log records timings and memory (`perf_mark`) and text recognition runs.

## Android

Tooling (macOS, Homebrew):

```sh
brew install --cask android-commandlinetools zulu@17
export ANDROID_HOME=/opt/homebrew/share/android-commandlinetools
export JAVA_HOME=/Library/Java/JavaVirtualMachines/zulu-17.jdk/Contents/Home
sdkmanager "platform-tools" "platforms;android-36" "build-tools;36.0.0" "ndk;28.2.13676358"
export NDK_HOME=$ANDROID_HOME/ndk/28.2.13676358
rustup target add aarch64-linux-android armv7-linux-androideabi x86_64-linux-android i686-linux-android
```

Build and run a debug APK (from `app/src-tauri`):

```sh
CARGO_TARGET_DIR=../../target-android cargo tauri android build --debug --apk --target aarch64
adb install -r gen/android/app/build/outputs/apk/universal/debug/app-universal-debug.apk
adb shell am start -n se.nikielhard.choirbird/.MainActivity
```

Notes:

- `gen/android` is committed; Tauri copies `resources/` into
  `gen/android/app/src/main/assets/` on each build, and that folder is
  git-ignored (it may hold private scores, as on iOS).
- On first start after an install or update, `android_assets.rs` copies the
  bundled scores and the SoundFont out of the APK into app data.
- minSdk is 26 (Android 8), the first version with AAudio.
- The system WebView may be older than current Chrome. pdf.js is the legacy
  build for that reason (harness step `and_02`).
- Debug the web view with Chrome DevTools:
  `adb forward tcp:9333 localabstract:webview_devtools_remote_$(adb shell pidof se.nikielhard.choirbird)`,
  then open `http://localhost:9333/json`.
- Emulator: `sdkmanager "emulator" "system-images;android-36;google_apis;arm64-v8a"`,
  `avdmanager create avd -n choirbird-tab -k "system-images;android-36;google_apis;arm64-v8a" -d pixel_tablet`,
  `$ANDROID_HOME/emulator/emulator -avd choirbird-tab`.

On-device note recognition (LIB-10, homr) on Android, a development build
with the 123 MB of models inside the APK (a Play asset pack comes later):

```sh
bash tools/bundle_homr_models.sh                 # models into resources/homr (git-ignored)
bash tools/omr/homr_port/fetch_ort_android.sh    # Microsoft's libonnxruntime.so, SHA-512 checked
mkdir -p gen/android/app/src/main/jniLibs/arm64-v8a
cp ../../vendor/onnxruntime-android/arm64-v8a/libonnxruntime.so gen/android/app/src/main/jniLibs/arm64-v8a/
ORT_LIB_PATH=../../vendor/onnxruntime-android/arm64-v8a ORT_PREFER_DYNAMIC_LINK=1 \
  CARGO_TARGET_DIR=../../target-android cargo tauri android build --debug --apk --target aarch64 \
  --features homr --config tauri.homr.conf.json
```

Afterwards `bash tools/bundle_homr_models.sh --clear` keeps the models out
of builds without the feature. PDF pages are rendered by Android's
PdfRenderer (`PdfPlugin.kt`); homr runs on the CPU.

## Note recognition for PDFs (desktop)

PDFs and forScore files have no note data. `cantor-omr` reads them with
Audiveris (installed separately) and writes, per piece, MusicXML, the
original PDF, a measure map and MIDI, named after the printed title:

```sh
cargo run --release -p cantor-omr -- doctor     # what is installed, what is missing
cargo run --release -p cantor-omr -- convert scores/*.4sc scores/*.pdf --out scores/out [--set "Name"]
```

`--set` also writes a `.cantorset` to AirDrop. The old form
`cantor-omr <out-dir> <files>...` still works. The guide for directors is
[guides/pdf-to-cantor.md](guides/pdf-to-cantor.md).

Scan cleanup, Tesseract languages and two-page spreads are covered in
`tools/omr/README.md`. The on-device engine study is in
`docs/omr-engine-comparison.md`; its spike code is in `tools/omr/spike/`.

## Singing (parked)

`tools/soulx/` renders a part with SoulX-Singer on a Mac GPU (MPS) and
checks the pitch. See `docs/spikes/singing-engines.md`. Not part of the app
today.

## CI

`.github/workflows/core.yml` runs on a self-hosted macOS runner:

- **Core job:** fmt, clippy, tests, app backend tests, the licence check,
  traceability and the coverage gate.
- **UI job:** the UI harness and the accessibility audit.

The runner has the label `cantor` and is installed at `~/dev/cantor-runner`
as a launchd service (`./svc.sh status|stop|start`). The core job reads
private forScore samples from the maintainer's machine (`CANTOR_SAMPLES`);
the tests that need them skip when they are missing. The UI job uses only
public fixtures.

## Releasing a build to anyone else

AGPL section 6 applies as soon as anyone else gets a build: they must be able
to get the exact source. Before handing out a build:

1. Make sure the source for that commit is public (see `docs/ROADMAP.md`,
   phase 0).
2. Tag the commit, and check that About → Licence points at it.
3. Run `python3 tools/licenses.py` and confirm `THIRD_PARTY_NOTICES.md` is
   current.

### TestFlight

1. NFR-14: set the version in `app/src-tauri/tauri.conf.json` (one number
   for every platform and both editions; the release scripts refuse a tag
   that differs), commit, then tag the commit (`git tag -a v0.2.0 -m …`,
   push the tag).
2. App Store build of the tag in a clean worktree: `tools/ipad.sh release
   app-store-connect` (version = tag, build number = commit count; the
   bundled demo is Lacrymosa only).
3. Upload the archive with Xcode's signed-in account:
   `xcodebuild -exportArchive -archivePath gen/apple/build/cantor-app_iOS.xcarchive
   -exportOptionsPlist upload-options.plist -exportPath out -allowProvisioningUpdates`,
   where the options plist has `method = app-store-connect`,
   `destination = upload`, `teamID = 33ZQ6Q226L`. If Xcode says "Failed to
   Use Accounts", the signed-in Apple Account has lapsed: add
   `-authenticationKeyPath AuthKey_<key_id>.p8 -authenticationKeyID <key_id>
   -authenticationKeyIssuerID <issuer_id>` with the API key from
   `~/.appstoreconnect/choirbird-asc.json` (write the `.p8` to a private
   temporary folder and delete it afterwards). Used for 1.0.1 (216).
4. External testers are allowed now that the repository is public (AGPL 6):
   About links the exact tag of the build. Texts for App Store Connect are
   in `docs/store/testflight.md`.

First upload: ChoirBird 0.2.0 (build 0.2.0.110, tag `v0.2.0`), 2026-11-23,
"Upload succeeded". Latest: ChoirBird 1.2.14 (build 436, tag `v1.2.14`, `HOMR=1`), 2027-01-02,
the same way as 1.2.13 below: the recording comes with a shared set, the one-tap start, the tempo
fit and the floating controls. Before it: ChoirBird 1.2.13 (build 427, tag `v1.2.13`, `HOMR=1`), 2027-01-01,
for trying on a device: the score follows a recording (bar marks, finding bars by listening, a song
from Apple Music) and zoom to systems. `xcodebuild -exportArchive` refused ("requires a provisioning
profile with the Push Notifications feature"), so the signed IPA from `tools/ipad.sh release
app-store-connect` was uploaded as it was: `xcrun altool --upload-app -f gen/apple/build/arm64/ChoirBird.ipa
-t ios --apiKey <key id> --apiIssuer <issuer>` (the key is found in `~/.appstoreconnect/private_keys`).
Before that: ChoirBird 1.2.12 (build 412, tag `v1.2.12`, `HOMR=1`), 2026-12-29,
with the API key: the same code as 1.2.11 on iPad and iPhone (zoom is for computers only). App Store
version 1.2.12 was made through the API with What's New in sv and en and this build attached,
state "Prepare for Submission", manual release, not sent for review. Note: the API build
number is the full `1.2.12.412`, so filter on that, not on `412`. Before that: ChoirBird 1.2.11 (build 406, tag `v1.2.11`, `HOMR=1`), 2026-12-28,
with the API key: a part's instrument is changed from its mixer row. Before that: ChoirBird 1.2.10 (build 403, tag `v1.2.10`, `HOMR=1`), 2026-12-27,
with the API key: note reading no longer runs out of memory. Building both
stores from one worktree: run `git restore app/src-tauri/gen/apple` between
them, because the iOS build regenerates those files and the Android script
wants a clean tree. Before that: ChoirBird 1.2.9 (build 397, tag `v1.2.9`, `HOMR=1`), 2026-12-27,
with the API key. 1.2.8 was tagged but never uploaded: a fresh worktree used
the old committed `Info.plist` and entitlements, so the app lacked push.
`tools/ipad.sh release` now runs `xcodegen generate` first and refuses a
signed app without push or `choirbird://`. Earlier: ChoirBird 1.1.0 (build 223, tag `v1.1.0`, `HOMR=1`), 2026-11-30,
"Upload succeeded" with the API key: choir join (invite link, password or
rehearsal code, or a Dropbox/Google Drive folder through the Files picker),
conductor instructions and rehearsal notes. Before that: ChoirBird 1.0.0 (build 1.0.0.195, tag `v1.0.0`,
with on-device note recognition, `HOMR=1`), 2026-11-26, "Upload succeeded";
What to Test set and the build added to the external group with
`tools/store/testflight_notes.rb`, submitted for Beta App Review; attached to
the App Store version 1.0.0 with `tools/store/prepare_release.rb 1.0.0`
(sets the version string, attaches the build, reports readiness; does not
submit).
If `-exportArchive` says "Failed to Use Accounts" (Xcode's sign-in lapsed),
upload with the App Store Connect API key instead: write the key from
`~/.appstoreconnect/choirbird-asc.json` to a private `AuthKey_<id>.p8` and add
`-authenticationKeyPath <file> -authenticationKeyID <id>
-authenticationKeyIssuerID <issuer>`; delete the file afterwards.
Run the release build with `nohup` and a log file: it takes over a minute
even when cached and must not die with the shell. Processing and TestFlight availability are checked in
App Store Connect.
If the build itself fails with "No Accounts" and "Provisioning profile ...
doesn't include the Push Notifications capability", give `tauri ios build`
the API key: `APPLE_API_KEY=<key id> APPLE_API_ISSUER=<issuer>
APPLE_API_KEY_PATH=~/.appstoreconnect/AuthKey_<key id>.p8`; the export
options then also need `signingStyle = automatic`. Used for 1.2.6 (340).
Android on this Mac: the SDK and NDK are Homebrew's
(`ANDROID_HOME=/opt/homebrew/share/android-commandlinetools`, `NDK_HOME`
below it), not `~/Library/Android/sdk`.
