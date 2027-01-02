# ChoirBird roadmap in phases

ChoirBird was called Cantor until 2026-11-23. The paid editions are planned
as sister apps: BandBird (band) and ConductorBird (conductor), next to
ChoirBird (choir).

Decided 2026-11-23:

- The Cantor client is AGPL-3.0, with an app store permission
  (`LICENSE-EXCEPTIONS.md`).
- Paid editions (Cantor Choir, Cantor Band, Cantor Conductor) are sold later
  by a business, at first a Swedish sole trader (**enskild firma**).
- The firm is **not registered yet**.

Background: `docs/monetization-feasibility.md`.

Rule for this roadmap:

- Work that **needs the firm** is held back. That means taking money, signing
  contracts, processing other people's data as a service, paid cloud
  accounts, or publishing in the App Store under a business name.
- Everything else can be built now, in the open, as part of the AGPL client
  and as server code. Code written now still counts later.

Each phase lists its exit check, so "done" means something you can observe.

**Checked against the repository on 2027-01-02.** Every row was compared
with the code, the tests (`tools/trace.sh`), the tags, the store documents
and plan section 7. Rows carry a dated note where the state had moved. Work
that was built without a roadmap row is listed under "Built since December
2026". Current versions: ChoirBird 1.2.14 (build 436) on TestFlight,
1.2.14 on Google Play testing (see phase A), ConductorBird 1.2.12 for Mac
on nikielhard.se and in the Microsoft Store.

## Next up (2027-01-02)

In order; none of it needs the firm.

1. **Android gaps** (phase A): open-with for score files, playback with the
   screen off, the back button, a TalkBack walkthrough, AAC export.
2. **Google Play production:** the closed test with 12 testers for 14 days,
   then the application for production access (product owner).
3. **Device checks of December's work** (plan section 7, "Not verified"):
   the recording features on an iPad and between two devices, ConductorBird
   on x64 Windows, VoiceOver and TalkBack.
4. **Spotify on Android as a spike** (`docs/spikes/spotify.md`): follow the
   phone's music player through Android's media session; keep it only if
   the measured error is steady.
5. **iPhone home screen redesign** (1.1 or later, below), mock-up first.

## Phase 0: open client, no firm needed (now)

| Work | Exit check |
|---|---|
| `LICENSE` (AGPL-3.0), `LICENSE-EXCEPTIONS.md` (app store permission), `CONTRIBUTING.md` (CLA v1), licence fields | Files present; `Cargo.toml` / `package.json` say `AGPL-3.0-only` (done 2026-11-23) |
| Dependency licence allow-list in CI, `THIRD_PARTY_NOTICES.md` | `tools/licenses.py` passes; fails on an LGPL crate (tested); CI fails if the notices are stale (done 2026-11-23) |
| About shows the licence and where the source is | UI scenario `about licence` (done 2026-11-23) |
| **Make the repository public** (needed before anyone outside your own devices gets a build: AGPL 6(d)) | Before step: check history for private scores and secrets (`scores/`, `resources/scores/` are ignored; verify with `git log --all -- '*.pdf' '*.mxl' '*.musicxml'`), then flip `hkhard/Cantor` to public, or push a clean copy **Done (checked 2027-01-02):** `gh repo view` says `hkhard/ChoirBird` is PUBLIC. |
| Tag each build given to others; the About link points at that tag | Build script writes the tag into About **Done:** `tools/ipad.sh release` and `tools/android.sh release` refuse an untagged or dirty commit and write the tag into About; one version number everywhere since 2026-12-14 (NFR-14). |
| UI harness without private scores, so outside contributors and forks can run it | `run.sh` uses `fixtures/scores/mozart-lacrymosa` (MusicXML, PDF, measure map) and never reads `scores/`; CI no longer links private scores; 35 scenarios and 0 a11y findings (done 2026-11-23) |
| Clear or remove *The Anchor Song* (the song's copyright is Björk's; only the arrangement is ours) before the repository is public | Removed 2026-11-25: git-ignored, local only, scrubbed from the history on GitHub; its tests skip when absent |
| homr in the client (decided 2026-11-23: AGPL accepted, on-device note recognition) | `crates/homr` is AGPL-3.0-only without our app store permission and credits homr and its training data. Decided 2026-11-24: App Store builds may contain it once the repository is public and About links the exact source (homr's `LICENSE_FAQ.md`); the app stays free, the backend earns. Residual risk accepted and written down in `crates/homr/README.md` (the FAQ does not mention app stores; fallback: ship without the `homr` feature) |

Who: you. Cost: nothing.

## Phase P: the finished iPad app (now, first priority; no firm)

Decided 2026-11-23: before new features, make Cantor a finished, dependable
iPad app. "Finished" means a choir member could use it daily without help,
and it is ready to submit the day publishing is decided. Submitting it is
not part of this phase (see "held back").

| Work | Exit check |
|---|---|
| **Device check of everything marked "not verified"** in plan section 7: combine MXL+PDF, PDF cursor, voice sets by ear, real share sheet, Apple Pencil, lock-screen controls, keyboard and pedal, two-device sync, drag feel | Each item ticked by the product owner on the iPad mini, or turned into a bug with a test. **2026-11-25, product owner:** real share sheet OK, Apple Pencil OK, Getting started (first run) OK. Pedal: product owner comes back on it. Later the same evening (TestFlight 0.3.3): lock-screen controls OK, voice sets by ear OK, combine MXL+PDF with the cursor on the PDF OK. Still open: pedal (waiting for the pedal); two-device sync and drag feel are not blockers for 1.0 (bugs found later are fixed in an update) **2027-01-02:** the pedal is still the only open item from this list; the features added in December have their own open device checks (plan section 7). |
| **First run:** an empty library explains what to do (import, AirDrop, Files), Lacrymosa is there to try, a short hint for tap-to-play and the mixer | UI scenario from a fresh install; product owner check. **Done in the harness (2026-11-23); device and product owner check open** |
| **Robustness** (in progress: panic guard, corrupt-file tests per importer, atomic writes done 2026-11-23, NFR-13; device test open)**:** no panic crosses into the app (every command returns an error the user can read), damaged or unsupported files give a clear message, low-memory and backgrounding do not lose work | Fuzz/corrupt-file tests per importer; panic guard test; device test: background, kill, reopen. **Device test OK (product owner, 2026-11-25, 0.3.3):** play, background, force-quit, reopen: annotations and settings kept |
| **Performance on the iPad mini:** 60 fps for page turns, scrolling the library and the mixer; cold start and score open times logged | `.perf.log` numbers recorded in plan section 7, within NFR-01/03. **Measured 2026-11-25 (A17 Pro, 3 cold launches):** library and mixer scroll 60 fps with 0 dropped frames; page turns (tap and curl) 59.5 fps with one late frame per turn; open to first page 0.85-0.94 s; launch to library 0.33 s. Follow-up done the same evening: pages are drawn ahead, so the curl turn runs at 60 fps with 0 dropped frames and tap turns drop 1-2 frames in 8 (was one per turn); the curl shows the next page under the lifted sheet (no blank flash). **Product owner, 2026-11-25:** TestFlight 0.3.3 (179) installed on the iPad mini, page turns "work great" |
| **Accessibility on the device:** VoiceOver through library, reader, mixer; larger text; reduced motion | Product owner or VoiceOver walkthrough notes; axe stays at 0. VoiceOver walkthrough: waiting for the product owner's confirmation **2027-01-02:** no walkthrough is recorded in plan section 7; still open. |
| **Swedish and English complete** | `nfr_10_sv_en_localisation_complete` passes; no hard-coded strings in the UI. **Passes (2026-11-23), in CI** |
| **Long-session soak:** 2 hours of playback without drift or memory growth | `nfr_02_no_drift_gt_5ms`; memory probe in `.perf.log`. **Done 2026-11-25 on the iPad mini (A17 Pro):** 120 min, 40 plays of Lacrymosa on the speaker; audio clock vs wall clock 1.1 ms apart after 2 h (0.15 ppm), no trend; memory 55 MB throughout (see plan section 7) |
| **Release build:** version and build number from a git tag, shown in About with the source link; Release (not debug) configuration; final app icon and launch screen; `PrivacyInfo.xcprivacy` (no tracking, no data collected) | `tools/ipad.sh release` builds an archive; About shows the tag. **1.0.0 (build 195, tag `v1.0.0`) built and uploaded 2026-11-26** |
| **Store-ready material (not submitted):** description sv/en, screenshots of the iPad mini and 13", privacy statement, support page | Files in a new store folder under docs; submission waits for the decision below. **2026-11-26:** listing sv/en and 36 current screenshots uploaded, build 1.0.0 attached to App Store version 1.0.0, review contact, copyright, age 4+ and price in place; Submit for Review is the product owner's step **Later:** iOS 1.0.0 (195) was released on the App Store (plan section 7, 2026-11-29); updates since then go to TestFlight first, the latest being 1.2.14 (436) on 2027-01-01. |

Who: you plus agents. Cost: nothing.

## Phase 1: free features that the paid editions build on (no firm)

These ship in the free AGPL client and make the paid services worth having
later. Sharing-with-instructions and Band groundwork were moved to phase 5
(2026-11-23) so phase P comes first.

| Work | Exit check |
|---|---|
| Note recognition on a desktop (Audiveris, as today), cleanup of the `cantor-omr` CLI so a choir director can run it | A non-developer turns a PDF into a playable score with one command, documented. **Done 2026-11-23 except the user test:** `cantor-omr convert … --set NAME` and `cantor-omr doctor`, guide `docs/guides/pdf-to-cantor.md`; Lacrymosa PDF gives 30/30 measures and a set that imports. Not yet tried by a director or on an iPad. |
| Arrangement per system (planned 2026-11-30, LIB-13 follow-up, mainly for ConductorBird): today one staff layout holds for the whole score, but a staff can change player from one system (line) to the next (piano intro, then choir; a solo line taken by the flute). Save, per score and per system, which instrument plays each staff, so playback, the mixer and the conductor's part view know who plays every note. Defaults carry over from the previous system; ask only where the staves change. ConductorBird edits it and sends it with the signed set; ChoirBird reads it | A score with a changing system plays each note on the instrument set for its system; the arrangement survives reconverting the staff layout and travels with a conductor's set. Done 2026-12-01 as LIB-14: `cantor_score::apply_arrangement` (systems from `<print new-system>`, choice per system, carry forward until the next choice or a clef change, "only this system", whole-bar rests where a part does not play), "This system is…" in the reader's ••• menu, a systems list with change markers in Staves, carried in the set as `<stem>.arrangement.json` (read-only for the receiver). Tests `lib_14_*`; EP 69 by hand not done (no reading of it on this machine) |

Who: you. Cost: nothing.

## Phase A: Android (started 2026-11-26; no firm)

Decided 2026-11-26 (product owner): the same app on Android phones and
tablets, package `se.nikielhard.choirbird`, Android 8 and later (minSdk 26,
needed for AAudio). homr comes along, with its models in a Play asset pack.
No OCR. Published on Google Play under the product owner's own account,
free like the iOS app. Fixes to iOS 1.0.x come first.

| Work | Exit check |
|---|---|
| **Project and first run on the emulator** | `gen/android` builds an APK; library, Lacrymosa, PDF, playback and cursor work on the Pixel Tablet emulator (Android 16, WebView 133). **Done 2026-11-26:** bundled resources come out of the APK once per version (`and_01`); the PDF opens on older WebViews (`and_02`, pdf.js legacy build); ChoirBird launcher icon |
| **Real device** (the product owner's Samsung) | Same checks by hand; NFR-01 latency ≤ 20 ms and page-turn fps measured and written in plan section 7. **2026-11-26, Galaxy S10 (Android 12, WebView 147):** library, Lacrymosa PDF, playback and cursor work; audio buffer 2 ms (96 frames) after turning on AAudio low-latency mode, output delay 25 ms (was 215 ms on the deep-buffer mixer). Page-turn fps not measured yet |
| **Files:** open-with for `.mxl`, `.musicxml`, `.pdf`, `.4sc`, `.cantorset`, `.cantorbackup`; a sync folder through the Storage Access Framework; share sheet; backups | Each one done by hand on the device, plus a Rust test per parser path **Checked 2027-01-02: mostly open.** The manifest has one view filter, for `choirbird://` links; no file type opens ChoirBird from another app. A backup is saved through the system's save screen (DATA-01, 2026-11-30). No sync folder through the Storage Access Framework. |
| **Background playback** (PLAY-12): MediaSession with lock-screen controls | Plays on with the screen off; play/pause from the lock screen **Checked 2027-01-02: not built.** No MediaSession or playback service in `gen/android`. |
| **Android back button, insets, TalkBack** | Back closes dialogs, then the reader; nothing under the status or navigation bar; TalkBack walkthrough of library, reader, mixer **Checked 2027-01-02:** insets done (2026-11-30, `and_06`). No back handler of our own in the Kotlin code, and no TalkBack walkthrough is recorded. |
| **homr on Android:** ONNX Runtime for Android, PDF pages via `PdfRenderer`, models as a Play asset pack | A PDF becomes a playable score on the device. **2026-11-26, Galaxy S10:** works in a development build (models inside the APK, ONNX Runtime 1.31.1 from Microsoft's AAR, CPU): the product owner's one-page camera scan became 10 measures (voice and piano) in 65 s, then played with the cursor on the scan. Still to do: the Play asset pack for the models, a release-size APK/AAB, more pages and scores **Done since:** `tools/android.sh release` puts the models in a Play asset pack (123 MB) and the release bundle is R8-shrunk; in the builds on Play testing. More pages: the memory fix of 2026-12-27 (LIB-10). |
| **Practice-track export** | WAV first, then AAC through MediaCodec **Checked 2027-01-02:** WAV works (the Play listing says so). AAC is written with Apple's AudioToolbox only (`app/src-tauri/src/m4a.rs`); MediaCodec is not built. |
| **Scan to PDF (LIB-12) on Android** with Google's ML Kit document scanner. **Decided 2026-11-26 (product owner): option (a)**, ML Kit accepted as a reviewed exception (ML Kit Terms of Service, proprietary but free, runs on the device in Google Play services; recorded in `tools/licenses.py` REVIEWED and `THIRD_PARTY_NOTICES.md`). Option (b), an open scanner in Rust, stays possible later. **2026-11-26:** the scanner opens from Import on the S10, and cancelling returns to ChoirBird with nothing added | A scan of a real sheet on the S10 becomes a PDF score |
| **Release:** upload key, AAB, Play internal testing, sv/en listing, Data safety form (no data collected) | Internal testers install from Play. **2026-11-26 (product owner: "this is v1.0 for Android"):** listing text sv/en, data safety and content answers in `docs/store/google-play.md`; 36 screenshots (phone, 7" and 10" tablet, sv/en), feature graphics and icon from `tools/store/make_play.sh`; privacy policy covers Android and Google's scanner (live on nikielhard.se); `tools/android.sh release` builds the signed AAB of tag `android-v1.0.0`. Personal Play account: production needs a closed test with ≥ 12 testers for 14 days first. Upload to the Console is the product owner's step (browser automation unavailable) **2026-12-28:** 1.2.11 (406) completed on Internal testing and Closed testing through `tools/store/play_upload.rb`. **2027-01-02:** 1.2.14 (438), tag `android-v1.2.14`, completed on both tracks and read back with `play_upload.rb status`. Production is empty: it waits for the 14-day closed test with 12 testers and Google's production access. |
| **Next Android version (1.0.1 or 1.1): Play Console warnings on 1.0.0 (208)**, reported 2026-11-27 under "User experience". (1) *Edge-to-edge may not show for all users:* apps targeting SDK 35+ are drawn edge to edge from Android 15, so insets must be handled. We target SDK 36 and `MainActivity` already calls `enableEdgeToEdge()`, but the UI pads only by `env(safe-area-inset-*)`, which Android WebViews before about 140 report as 0. (2) *Deprecated edge-to-edge APIs or parameters:* Play names no call; likely candidates are `Window.setStatusBarColor` / `setNavigationBarColor` / `LAYOUT_IN_DISPLAY_CUTOUT_MODE_*` called inside `androidx.activity` 1.10.1 `enableEdgeToEdge()`, the Tauri-generated `WryActivity`/`TauriActivity`, or ML Kit's scanner theme (`Theme.Black.NoTitleBar.Fullscreen`). (3) *Remove resize and orientation limits for large screens:* Android 16 ignores them on tablets and foldables. Our own activity has none; the merged manifest has `screenOrientation="portrait"` on ML Kit's `GmsDocumentScanningDelegateActivity` (from `play-services-mlkit-document-scanner` 16.0.0) | Find the exact deprecated calls from the Play report's stack details or by grepping the merged dex (`apkanalyzer dex packages` or `strings`); update `androidx.activity` and ML Kit, and drop the deprecated calls from our code and generated code. Pass the real system-bar and cutout insets to the web page as CSS variables (from `ViewCompat.setOnApplyWindowInsetsListener`), with `env(safe-area-inset-*)` as the fallback. Override the ML Kit delegate's orientation in our manifest with `tools:replace="android:screenOrientation"` set to `unspecified`, if the scanner still works. Check on an Android 15 and an Android 16 emulator (phone, Pixel Tablet, foldable, gesture and 3-button navigation, both orientations) and on the S10 (Android 12) that nothing sits under the status bar, navigation bar or cutout; harness step `and_06 …` checks the inset variables; the next Play pre-launch report shows none of the three warnings **Done 2026-11-30 (not uploaded yet):** (1) `MainActivity` passes the system-bar and cutout insets to the page (`ChoirBirdInsets.get()` on load, pushed on change); the UI pads by `--sai-*`, which fall back to `env()`. On the Android 16 Pixel Tablet emulator (WebView 133, where `env()` is 0) the page gets top 24 px, bottom 32 px and the library pads by them, in the release build too. (2) `enableEdgeToEdge()` dropped (it sets the deprecated bar colours); below Android 15 `WindowCompat.setDecorFitsSystemWindows(window, false)` instead. The release APK's dex has 0 calls to `setStatusBarColor`, `setNavigationBarColor`, `setNavigationBarDividerColor` or `layoutInDisplayCutoutMode`. (3) ML Kit's delegate activity overridden to `screenOrientation="unspecified"` and a translucent theme; the merged manifest says -1. Found on the way: in the R8 release build the scanner failed with a NullPointerException (ML Kit internals renamed); keep rules added in `proguard-rules.pro`, and the release build now opens the scanner. Harness `and_06` passes. Not checked: Android 15 emulator, foldable, 3-button navigation, the S10 (it has the Play build, whose signature differs), the next Play pre-launch report **Uploaded since:** these fixes are in every build from 1.2.x on Play testing. Whether the pre-launch report is now free of the three warnings has not been read back. |

## Version 1.1 or later: noted for redesign

Kept as they are for 1.0 (decided by the product owner 2026-11-26), to be
updated and optimised in 1.1 or later:

| Work | Exit check |
|---|---|
| **iPhone library header and landscape layout.** Today (0.9 and later): on iPhone in portrait the layout and About pills share a row with the colour picker on the row below; in landscape the mark and title shrink, the subtitle hides and all three pills sit on one row; the library pads by the safe areas on every side so nothing sits under the notch / Dynamic Island. The product owner does not like how it is done (screenshot from an iPhone 16 in landscape, 2026-11-26). | A redesigned iPhone home screen (portrait and landscape) agreed with the product owner from a mock-up first; checked on the iPhone 16 in both orientations; harness step `lib_11 the layout, colour and About pills…` updated to the new design; a11y 0 at 200% text |
| **Columns layout polish on iPad** (drag feel, hold time before a list opens, slide speed, card density) once there is real use | Product owner and testers comfortable with it on device; numbers in plan section 7 |

## Phase 2: server code, written and run privately (no firm, no customers)

The org server can be **developed and tested** before the firm exists. It is
not offered to anyone else until phase 4.

**State 2027-01-02: this phase was built in another shape, and it is live.**
The server is the clearinghouse (a Cloudflare Worker with D1 and R2 in the
repository's `server` folder, design in `docs/conductorbird.md`), deployed
on the product owner's own Cloudflare account since 2026-11-30. So the
sentence above no longer holds: conductors outside the household can use
it. See "Held back" at the end.

- **The server's licence is your choice.** It is a separate program, so it
  can be closed. You hold all of its copyright.
- **Exception: an AGPL engine on the server** (Audiveris, homr). Its source
  must be offered to users of that service.

| Work | Exit check |
|---|---|
| Org model: organisation, members, roles (Conductor, section leader, member) | API tests **Built differently:** the server knows choirs, conductors and invitations (Worker tests, run by hand, not in CI). Members, parts, groups and roles live in ConductorBird's register (COND-23, 2026-12-09), not on the server. |
| Push setlists, practice sheets and instructions to members (reusing `.cantorset` and the `sync` crate's merge rules) | Two simulated devices plus a server converge to the same library hash (same as `data_02`) **Done:** signed sets published by ConductorBird and fetched by ChoirBird through the clearinghouse, a shared folder or peer to peer (COND-06, COND-20; `cond_06_publish_join_pull_*`, `bash tools/choir_e2e.sh`). |
| Client sign-in, optional; offline use unchanged | UI scenario: signed out, everything works as today **Done in substance:** ChoirBird has no account; a member joins a choir with a link and a code. Only the conductor has an account (COND-16). |
| Server note recognition (Audiveris + homr in a container, AGPL source published) | PDF in, MusicXML and measure map out, on the 13 sample scores **Parked** (plan section 8). Note recognition runs on the device instead (homr on iOS, Android, Mac and Windows). |
| Singing renders on a GPU, with a cache per score, part and voice | One part rendered and cached; a second request is served from the cache **Parked** (plan section 8). |

Who: you. Cost: your own test hosting only (a free tier or your own Mac).

## Phase F: the firm (held back until you decide)

Steps outside the code, in order:

1. Register the **enskild firma** with Bolagsverket and Skatteverket
   (F-skatt, VAT if the turnover needs it).
2. **Transfer the copyright** in Cantor (client and server) from you to the
   firm.
   - A short written assignment. For an enskild firma, you and the firm are
     legally the same person, so this mainly documents ownership.
   - It matters more if you later move to an aktiebolag.
3. Update `CONTRIBUTING.md`: "Maintainer" becomes the firm (the CLA already
   allows this).
4. **Apple Developer Program** in the firm's name.
   - An individual account shows your personal name as the seller.
   - An organisation account needs a legal entity with a D-U-N-S number.
   - In Sweden an enskild firma usually counts as an individual. Check
     whether an organisation account is possible, or whether an aktiebolag is
     needed for the App Store seller name.
5. **Lawyer review** (phase L below).

Nothing in phases 3 and 4 starts before steps 1–3.

**State 2027-01-02:** nothing in the repository says the firm is registered,
and `CONTRIBUTING.md` still names the product owner as Maintainer. Parts of
phases 3 and 4 have started all the same, by product owner decisions in
December (see those phases). The product owner should confirm under which
name the Stripe account and the stores run, and either register the firm or
change the rule above.

## Phase L: legal review (needs a budget, best done with the firm)

One review covering:

- The section 7 app store wording and the CLA.
- Verovio (LGPL-3.0) in a statically linked app.
- homr in App Store builds (decided 2026-11-24 to ship once the source is
  public; review the residual app store risk written in
  `crates/homr/README.md`) and whether the weights' training data licences
  need more than the attribution in About.
- Apple guideline 3.1.3(c) for choir seats.
- Terms of service, privacy policy and a DPA template for organisations
  (GDPR).

## Phase 3: paid services, beta (needs the firm)

| Work | Needs from the firm | Exit check |
|---|---|---|
| Hosting in the EU (Cloudflare or similar) on the firm's account | Account, card, DPA with the host | Server reachable; data stays in the EU **2027-01-02:** the Worker runs on the product owner's personal Cloudflare account, not a firm's. No DPA is recorded. |
| Conductor beta with 1–3 choirs (free, but under terms) | Terms of service, privacy policy | A real choir uses push setlists for a concert cycle **2027-01-02:** ConductorBird is available (Mac download, Microsoft Store); no choir's concert cycle is recorded. |
| Server note recognition for beta choirs | Same | Accuracy and failure rate measured on their scores |
| Singing renders: a listening test with choir members | Same, plus consent for recordings | A pass mark agreed in advance (e.g. most members would use it) |

## Phase 4: sales (needs the firm and phase L)

| Work | Exit check |
|---|---|
| Conductor as an organisation subscription with member seats (web checkout; App Review consulted on 3.1.3(c) first) | First paying organisation **2027-01-02:** built and switched on without phase L. Stripe Managed Payments, 90 days free, then €9.95 a month or €95 a year (COND-15); live prices deployed 2026-12-13 and the checkout returns live links (`docs/stripe.md`). No live webhook delivery has been seen, so no paying organisation yet. |
| Choir and Band as individual subscriptions (in-app purchase plus web at the same price) | IAP approved in App Review **2027-01-02:** not started; ChoirBird is free on every platform. |
| Prepared S/A/T/B voices as content | Recorded with consent under the firm's licence |
| On-device note recognition: being built now (homr port, `crates/homr`); public store release waits for the homr permission question above | The same accuracy gate as the server, on device **Done:** ships in ChoirBird for iOS and Android and in the Mac and Windows apps; bars that may be wrong are marked (LIB-10, 2026-12-27: 95.9 % of wrong bars marked on the unseen test). |

## Phase 5: moved here from phase 1 (2026-11-23, after phase P)

Moved here on 2026-11-23 so the iPad app is finished first. Core code for
BAND-01..03 and SET-03..05 was already committed by then (tests pass), with
a first UI; product owner review and device checks wait for this phase.
Same exit checks as before.

| Work | Exit check |
|---|---|
| Account-free sharing between members: `.cantorset` with practice sheets and instructions (a text page per piece, with a voice part per member) | A director sends a set by AirDrop or Files; a member opens it and sees the instructions and their part highlighted (UI scenario plus a device test) **Done in the harness (2026-12-01, SET-03, COND-01):** instructions and notes per set and per score travel with the set. Device test between two real devices open. |
| "Instructions" page per score and setlist (text, links, rehearsal marks such as "t. 12" that jump to the bar), synced and in backups | Saved, synced through folder sync, shown in the reader **Partly:** text per set and per score is saved, synced and shown (SET-03). Rehearsal marks that jump to a bar are not built. |
| Practice tracks per part exported with the set | Opening the set offers "practise my part" without a re-render **Core only:** SET-05 is in the store, sync and `.cantorset` v2 since 2026-11-23; "practise my part" on opening a set is not in the UI. |
| Band groundwork: PRD BAND requirements first, then chord symbols (`<harmony>`) parsed, transposed with key-aware spelling and shown; per-player instrument transposition (C, B♭, E♭, F) with sound at concert pitch; optional chord comping playback | PRD entries written first (no BAND requirements exist yet), then tests **2027-01-02:** the PRD has BAND-01..05. `tools/trace.sh` counts tests for BAND-01 (4), BAND-02 (5) and BAND-03 (7); BAND-04 and BAND-05 have none. No product owner review or device check. |

## Built since December 2026 (no roadmap row until now)

All of it is described, with its tests and what is not verified, in plan
section 7.

| Work | State on 2027-01-02 |
|---|---|
| **ConductorBird** (COND-01..25): the conductor's edition from the same code. Signed sets, invitations with a rehearsal code or QR, rehearsal notes, note editing (COND-22), member register with groups and roles (COND-23), library and choir folders kept apart (COND-19) | Built; harness and Rust tests per requirement. Not verified: a real choir through a concert cycle, two real computers syncing a register |
| **Computers:** ChoirBird and ConductorBird for Mac and Windows (DESK-01, COND-18), menus in the UI language, zoom with trackpad, wheel and keys (VIEW-09) | ConductorBird 1.2.12 for Mac is notarized and on nikielhard.se, and updates itself after asking (COND-25). Windows installers come from CI, unsigned. Not verified: x64 hardware, a real Windows computer for the zoom |
| **Microsoft Store** (COND-24, `docs/microsoft-store.md`) | ConductorBird published 2027-01-01. ChoirBird 1.2.12 sent in 2026-12-31, waiting for certification |
| **Conductor plans** (COND-09, COND-14, COND-15, `docs/stripe.md`) | Stripe Managed Payments live since 2026-12-13; see phase 4 |
| **The score follows a real recording** (PERF-04): own file with tapped bar marks, bars found by listening, a song from Apple Music on iPhone, iPad and Mac, the recording travels with a set | In 1.2.13 and 1.2.14. Not verified, and it matters: no real choir recording tried, the Apple Music parts barely tried on devices, MusicKit still to be switched on for both app ids by the account holder. Spotify: investigated, not built (`docs/spikes/spotify.md`) |
| **Reading:** 1, 2 or 3 systems at a time per page (VIEW-10), help and a five-step introduction (HELP-01..03), add scores from inside a setlist, rename and delete setlists (SET-01) | Built, harness steps pass. Not verified on devices or with a screen reader |
| **Data safety:** low disk space refused with a clear message (DATA-04), Android library kept across reinstalls (DATA-01), note reading no longer runs out of memory (LIB-10) | Built and tested; not tried on a nearly full device |
| **Peer-to-peer sharing with a wake-up push** (COND-20): a choir through ChoirBird travels between devices without a folder; a push wakes the sender (Firebase on Android, APNs on iOS) | Built; `cond_20` tests pass. Not verified between real devices. On 2027-01-02 the iOS entitlements file has an uncommitted local change (`aps-environment`), left as it is |

## What is held back right now

- **Overtaken in part (2027-01-02):** conductor plans can be bought through
  Stripe since 2026-12-13, and the clearinghouse serves anyone who installs
  ConductorBird. The list below is the rule as decided on 2026-11-23; the
  product owner should confirm which lines still stand.
- Taking any payment, including donations to the firm. (Personal sponsorship
  of an open-source project is a separate tax question; ask Skatteverket.)
- Running the server for anyone but yourself.
- Signing hosting or Apple agreements in a business name.
- Publishing to the App Store under a business seller name. (Decided 2026-11-25: ChoirBird 1.0, free, may be published under the product owner's personal developer account, seller shown as his name; the legal review of phase L is not a blocker for the free 1.0.)
- Collecting members' practice data or voice recordings.
