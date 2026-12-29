# ChoirBird on the App Store

Everything App Store Connect asks for in a full release, in English (primary
language) and Swedish. Character limits are App Store Connect's; the counts
are checked by `tools/store/check_text.py` (run it after any edit).
Screenshots: see "Screenshots" at the end. No app preview video for now.

## App information (once per app)

| Field | Value |
|---|---|
| Name | ChoirBird |
| Bundle ID | se.nikielhard.choirbird |
| SKU | choirbird-ios |
| Primary language | English (U.S.) (set when the app record was created; the texts below are written in British spelling and are fine for en-US) |
| Primary category | Music |
| Secondary category | Education |
| Content rights | Contains no third-party content (the bundled Lacrymosa is Mozart, public domain; users bring their own scores) |
| Age rating | 4+ (no objectionable content; every answer "None"/"No"; no unrestricted web access; no user-generated content shared with others) |
| Price | Free, all countries (no In-App Purchases) |
| Copyright | 2026 (fill in: the legal name of the copyright holder) |
| Licence agreement | Apple's standard EULA. The source code is AGPL-3.0 with the app store permission in `LICENSE-EXCEPTIONS.md`; this does not need a custom EULA |
| Support URL | https://nikielhard.se/en/choirbird |
| Marketing URL | https://nikielhard.se/en/choirbird |
| Privacy Policy URL | https://nikielhard.se/en/choirbird/privacy |
| Swedish Privacy Policy URL | https://nikielhard.se/se/choirbird/privacy |
| App icon (1024 px) | Taken from the build (`ChoirBird.appiconset/AppIcon-1024.png`, with dark and tinted variants); nothing to upload |

All four URLs above and the source link answered HTTP 200 on 2026-11-25.

## App Privacy ("nutrition label")

- **Data collection:** "No, we do not collect data from this app."
- Reason: ChoirBird makes no network calls (enforced by the UI harness),
  has no accounts, analytics, ads or tracking. `PrivacyInfo.xcprivacy`
  declares no collected data types and no tracking; it lists file
  timestamps (C617.1) as the only required-reason API.
- Note recognition and title reading run on the device.

## Accessibility Nutrition Labels

### What App Store Connect asks, and what to tick (2026-11-25)

App Store Connect › ChoirBird › App Accessibility › iPhone and iPad. Answer
per device; the answers are the same for iPhone and iPad. Tick a feature
only when people can do the app's **common tasks** with it (Apple's rule:
for ChoirBird, open a piece, play it, choose your part in the mixer, turn
pages, use the library).

| Label | Tick now? | Why |
|---|---|---|
| Dark Interface | **Yes** | Dark skin across the whole app; the music page is light grey on black |
| Sufficient Contrast | **Yes** | Text ≥ 4.5:1 and music pages ≥ 7:1 in all three skins (harness `skins`, `a11y`) |
| Reduced Motion | **Yes** | With Reduce Motion on, animations stop (splash, page curl, transitions) |
| Larger Text | Not yet | Built (see below), but only tried at 200 % in WebKit, not with iOS Dynamic Type on a device |
| VoiceOver | Not yet | Every control has a name (0 axe findings) but nobody has done the common tasks with VoiceOver on a device |
| Voice Control | Not yet | Not tried |
| Differentiate Without Color Alone | Not yet | Voice lines carry their names and state words as well as colour, but not reviewed against Apple's criteria |
| Captions, Audio Descriptions | Leave off | The app has no video |

To add a label later: do the common tasks on the iPad and the iPhone with
that feature on, note the result in `docs/IMPLEMENTATION_PLAN.md`, then tick
it. The labels can change without a new app version.

### Accessibility features in ChoirBird

What the app does today (checked in the UI harness, `tools/ui_harness/a11y.js`
and `skins.js`, on every release; the harness runs the real UI in WebKit):

- **Named controls.** Every button, slider and toggle has an accessible name
  in Swedish and English (for example "Solo Alto", "Mute Bass", "Next page").
  Toggles report their state (pressed / not pressed); progress for "Read the
  notes" is announced as a status. axe-core (WCAG 2.2 A and AA rules) finds
  0 problems on every screen, in all three skins and both languages.
- **Text size.** The app follows the iOS text size (Dynamic Type) and has its
  own setting in About › Text size: 90 %, 100 %, 125 %, 150 %, 200 %. All
  sizes are in rem, so the whole interface grows; the reader's controls stay
  on screen at 200 %.
- **Dark Interface and three reading skins.** Light (black on white), Sepia
  (black on warm paper) and Dark (light grey on black), chosen in the
  library or following the system setting. The PDF page itself is recoloured
  in Dark.
- **Contrast.** The brand coral is used in a darker shade for text on light
  backgrounds; text and controls meet WCAG AA (4.5:1), music pages 7:1.
- **Reduced Motion.** With Reduce Motion on, the flapping-bird splash becomes
  a still picture, the book-like page curl and transitions are switched off.
- **Not only colour.** Each voice in the mixer is named (Soprano, Alto, ...);
  My part, Mute and Solo are words or letters with a pressed state, not just
  a colour.
- **Keyboard and switch-friendly page turns.** Arrow keys, Page Up/Down,
  Space and Enter turn pages or play/pause (also used by Bluetooth page-turn
  pedals); the keys can be changed in Pedal settings. Keyboard focus is
  always visible.
- **Big touch targets in Performance.** Performance mode hides the editing
  controls and turns the whole left and right edges into page-turn areas.
- **Sound without the screen.** Playback continues with the screen locked and
  shows title and position on the lock screen.

**Not verified:** VoiceOver, Voice Control and Dynamic Type on a real iPad or
iPhone; Switch Control; full keyboard navigation through every dialog (Tab
reaches the library controls and focus is visible; deeper screens are not
tested by keyboard).

### Earlier assessment (kept for reference)

Claim only what was verified (see `docs/IMPLEMENTATION_PLAN.md`):

| Label | Claim? | Evidence |
|---|---|---|
| Dark Interface | Yes | Dark skin; music pages light grey on black |
| Sufficient Contrast | Yes | Skins ≥ 4.5:1 text, ≥ 7:1 music page (UI harness `skins`, `a11y`) |
| Reduced Motion | Yes | `prefers-reduced-motion` honoured (harness step) |
| Larger Text | Not yet | 200% text checked in WebKit only, not with iOS Dynamic Type on a device |
| VoiceOver | Not yet | Controls are named (axe 0 findings) but not tried with VoiceOver on a device |
| Voice Control | Not yet | Not tried |
| Differentiate Without Color | Not yet | Voice colours carry names too, but not reviewed |
| Captions, Audio Descriptions | Not applicable | No video |

## Version information (per version)

### English (U.S.)

**Subtitle** (30):

```
Hear your part, sing it better
```

**Promotional text** (170, can change without a new version):

```
Practise your part with the score you already have. ChoirBird plays every voice on its own line, follows the music bar by bar, and works offline. Free.
```

**Keywords** (100, comma separated, no spaces after commas; do not repeat
words from the name or subtitle):

```
choir,rehearsal,practice,sheet music,score,satb,musicxml,pdf,forscore,singing,learn,alto,tenor,bass
```

**Description** (4000):

```
ChoirBird is a practice app for choir singers. Open the score your conductor handed out and ChoirBird plays every voice on its own line, so you can learn your part at home, on the bus or on the way to rehearsal.

YOUR OWN SCORE
• The original PDF, exactly as printed. Page and bar numbers match everyone else's.
• Or the notes re-engraved from MusicXML, with transposition and parts you can hide.
• The bar being played is marked on the page, and the pages turn by themselves.

EVERY VOICE ON ITS OWN
• Soprano, alto, tenor, bass and piano each get a line with its own instrument.
• My part: your voice louder, the others softer. Without me: sing along with everyone but you.
• Volume, mute and solo for each voice, and mixes you can save per piece.

MADE FOR REHEARSING
• Slow the tempo down without changing the pitch.
• Loop a tricky passage between two bars.
• Click, count-in and a pitch pipe for your first note.
• Tap a bar to start from there.

READ THE NOTES FROM A PDF
• Only have a PDF? ChoirBird can read the notes from it, here on your device, and then play every part. It takes about a minute per page and carries on while you do other things.

MARK YOUR MUSIC
• Pen, highlighter, text and stamps (breaths, dynamics, cues) right on the page, in layers you can switch.

ON STAGE
• Performance mode shows only the music, with a small bar for pages and the pieces of a setlist.
• Turn pages with a tap, a swipe like a book, or a Bluetooth page-turn pedal.
• Light, dark and sepia, for any light.

YOUR LIBRARY
• Import MusicXML, PDF and forScore files (.4sc and .4ss) from Files, AirDrop or "Open in ChoirBird".
• Setlists, search, tags and ratings. Sync through a folder in iCloud Drive or another cloud folder, and back up your whole library.
• Export practice tracks for your part.

PRIVATE AND OFFLINE
ChoirBird works without an internet connection, has no account and collects no data. Your scores stay on your device or in a folder you choose.

Mozart's Lacrymosa is included so you can try everything straight away.

ChoirBird is free software under the GNU AGPL-3.0. The source code of every version is linked in About ChoirBird.

For iPad and iPhone, in English and Swedish.
```

**What's New in This Version** (4000; for 1.2.12, the first update after 1.0.0):

```
A big update since the first release.
• Join your choir: tap Choir and use the conductor's invitation code, link or QR code, or a shared Dropbox or Google Drive folder.
• Setlists from your conductor come straight from the conductor's computer or from others in the choir, not from a server. Renames and deletions follow along, and your annotations stay.
• Change what a part plays as: tap the instrument under the part's name in the Mixer.
• "Read the notes" reads PDFs and scans more accurately, reads a picture of an open book as two pages, and no longer closes the app on long scans.
• Help in the app, with search, and a short introduction the first time you open it.
• Add scores from inside a setlist, rename setlists, and choose what happens to the scores when you delete one.
• Tap the top of the screen to scroll back to the start.
```

### Swedish

**Subtitle** (30):

```
Hör din stämma, sjung säkrare
```

**Promotional text** (170):

```
Öva din stämma med noterna du redan har. ChoirBird spelar varje stämma för sig, följer musiken takt för takt och fungerar utan nät. Gratis.
```

**Keywords** (100):

```
kör,körapp,övning,repetition,noter,notblad,satb,musicxml,pdf,forscore,sång,sopran,alt,tenor,bas
```

**Description** (4000):

```
ChoirBird är en övningsapp för körsångare. Öppna noterna du fått av dirigenten så spelar ChoirBird varje stämma för sig, så att du kan lära dig din stämma hemma, på bussen eller på väg till repetitionen.

DINA EGNA NOTER
• Original-PDF:en, precis som den är tryckt. Sid- och taktnummer stämmer med alla andras.
• Eller noterna omsatta från MusicXML, med transponering och stämmor som du kan dölja.
• Takten som spelas markeras på sidan, och bladen vänds av sig själva.

VARJE STÄMMA FÖR SIG
• Sopran, alt, tenor, bas och piano får var sin rad med eget instrument.
• Min stämma: din stämma starkare, de andra svagare. Utan mig: sjung med alla utom dig själv.
• Volym, tyst och solo för varje stämma, och mixar som sparas per stycke.

GJORD FÖR ATT ÖVA
• Sänk tempot utan att tonhöjden ändras.
• Slinga ett svårt ställe mellan två takter.
• Klick, inräkning och stämton för din första ton.
• Tryck på en takt för att börja där.

LÄS IN NOTERNA UR EN PDF
• Har du bara en PDF? ChoirBird kan läsa noterna ur den, här på enheten, och sedan spela alla stämmor. Det tar ungefär en minut per sida och fortsätter medan du gör annat.

ANTECKNA I NOTERNA
• Penna, överstrykning, text och stämplar (andningar, dynamik, insatser) direkt på sidan, i lager som du kan byta mellan.

PÅ SCENEN
• Läget Framför visar bara noterna, med en liten list för sidor och styckena i en repertoarlista.
• Vänd blad med ett tryck, ett svep som i en bok eller med en bladvändarpedal.
• Ljust, mörkt och sepia, för alla ljus.

DITT BIBLIOTEK
• Importera MusicXML, PDF och forScore-filer (.4sc och .4ss) från Filer, AirDrop eller "Öppna i ChoirBird".
• Repertoarlistor, sökning, taggar och betyg. Synka via en mapp i iCloud Drive eller annan molnmapp, och säkerhetskopiera hela biblioteket.
• Exportera övningsspår för din stämma.

PRIVAT OCH UTAN NÄT
ChoirBird fungerar utan internet, har inget konto och samlar inte in några data. Dina noter stannar på enheten eller i en mapp som du väljer.

Mozarts Lacrymosa finns med så att du kan prova allt direkt.

ChoirBird är fri programvara under GNU AGPL-3.0. Källkoden för varje version länkas under Om ChoirBird.

För iPad och iPhone, på svenska och engelska.
```

**Nyheter i den här versionen** (4000; för 1.2.12, den första uppdateringen efter 1.0.0):

```
En stor uppdatering sedan första versionen.
• Gå med i din kör: tryck på Kör och använd dirigentens inbjudningskod, länk eller QR-kod, eller en delad mapp i Dropbox eller Google Drive.
• Setlistor från dirigenten kommer direkt från dirigentens dator eller från andra i kören, inte från en server. Namnbyten och borttagningar följer med, och dina anteckningar finns kvar.
• Byt instrument på en stämma: tryck på instrumentet under stämmans namn i Mixern.
• "Läs in noterna" läser PDF:er och skanningar säkrare, läser en bild av en uppslagen bok som två sidor och stänger inte längre appen på långa skanningar.
• Hjälp i appen, med sökning, och en kort introduktion första gången du öppnar den.
• Lägg till noter inifrån en setlist, byt namn på setlistor och välj vad som händer med noterna när du tar bort en.
• Tryck högst upp på skärmen för att rulla tillbaka till början.
```

## App Review information

- **Sign-in required:** No.
- **Contact:** fill in as `First Last, +46 70 123 45 67` on this line, then
  run `python3 tools/store/export_deliver.py` and `fastlane deliver` again
  (App Store Connect requires first name, last name and phone with the notes).
- **Notes for the reviewer:** (answers Guideline 2.1 "Information Needed",
  2026-11-27; the screen recording is uploaded as the Attachment, see
  "Screen recording for App Review" below)

```
A screen recording is attached: ChoirBird 1.0.0 (195) on a physical iPhone 16 with iOS 27.2.1, with sound, starting with launching the app from the Home Screen.

1. PURPOSE AND AUDIENCE
ChoirBird is a practice app for choir singers (amateur and church choirs, students). Singers get printed or PDF sheet music from their conductor but cannot hear their own voice part on its own. ChoirBird shows the score and plays every voice (soprano, alto, tenor, bass, piano) on its own line, so a singer can make their own part louder, hear it alone, slow it down or loop a passage, and practise at home.

2. HOW TO USE IT (no login, no setup)
- No account exists. The app opens straight into the library.
- Sample file included: on first start the library shows "Getting started with ChoirBird". Tap "Try Lacrymosa" (Mozart, public domain, bundled in the app). Press Play: all voices play and the current bar is marked on the PDF page.
- Mixer: tap the sliders icon (top right). Tap a voice name, then "My part": that voice gets louder, the others softer. M = mute, S = solo.
- Practice controls (bottom bar or the ⌃ sheet on iPhone): tempo, Loop between two bars, Click, Count-in, Pitch (first note).
- Notation: the ••• menu › Notation shows the re-engraved score.
- Annotate: Annotate › Pen / Highlighter / Stamp to mark the page.
- Import: Library › + Import (MusicXML, MXL, PDF, forScore .4sc/.4ss) from Files, or share a file to ChoirBird. Another sample to import: https://github.com/hkhard/ChoirBird/raw/main/fixtures/scores/mozart-lacrymosa/mozart-lacrymosa-from-requiem-satb-with-piano.pdf
- Read the notes: open a PDF that has no notes (for example the imported PDF above) and tap "Read the notes" at the bottom. Recognition runs on the device, about a minute per page; then the score plays.
- Audio keeps playing with the screen locked on purpose (rehearsing), which is why the app declares the audio background mode.

3. EXTERNAL SERVICES
None. ChoirBird makes no network connections and has no server, accounts, analytics, ads, payments or AI services. Everything runs on the device: playback (a bundled SoundFont synthesiser), PDF display, note recognition (an open-source on-device model, homr, run with ONNX Runtime) and title reading (Apple Vision). The optional sync folder and backups are folders the user picks in the Files app (for example iCloud Drive); ChoirBird only reads and writes files there.

4. REGIONS
The app works the same in every region. The interface is in English and Swedish (chosen from the device language); all features and content are identical everywhere.

5. REGULATED INDUSTRY / THIRD-PARTY MATERIAL
Not a regulated industry. The bundled sample (Mozart's Lacrymosa, 1791) is in the public domain. Users bring their own scores. No in-app purchases, no paid content, no user accounts and no user-generated content shared with others. The app is free software (GNU AGPL-3.0); source code: https://github.com/hkhard/ChoirBird
```

## Screen recording for App Review

Asked for on 2026-11-27 (Guideline 2.1, Information Needed): a recording on
a physical device with the latest iOS (27.2.1), **starting with launching
the app**, showing the typical flow. ChoirBird has no accounts, no
user-generated content shared with others and no paid content, so those
parts are not needed. Record **build 1.0.0 (195), the one under review**,
installed from TestFlight (not a development build).

### Before recording (iPhone 16, iOS 27.2.1)

1. Install ChoirBird 1.0.0 (195) from TestFlight (delete the development
   build first if one is installed: same bundle id). Open it once, let it
   load, then swipe it away so the recording starts from a cold launch.
2. Settings › General › Language: English (the reviewer reads English).
3. Do Not Disturb on (no notifications in the video). Volume about 60 %,
   silent switch off: the system recording takes the app's sound.
4. Control Center: add Screen Recording if it is not there. Long-press the
   record button and turn **Microphone off** (app sound is recorded either
   way; the mic would add room noise).

### What to do on camera (about 2 minutes)

1. Start the recording from Control Center, go to the Home Screen and tap
   the ChoirBird icon (the launch must be in the video).
2. The library opens with "Getting started with ChoirBird". Pause a
   second so the text can be read.
3. Tap **Try Lacrymosa**. Close the short intro hint.
4. Press **Play**. Let it play about 10 s: the bar marker moves on the PDF
   and all voices sound.
5. Tap **⌃** (or the voices button) to open the practice sheet. Under
   Voices tap **Alto**, then **My part**: the alto gets louder. Tap **S**
   on Soprano for a few seconds (only the soprano), then tap S again.
6. Drag **Tempo** down to about 70 %, let it play 3 s, back to 100 %.
7. Close the sheet. **•••** › **Notation**: the re-engraved score with the
   playing bar. Back to **Original**.
8. Pause. **Annotate** › **Highlighter**, mark one bar; **Stamp** › *mf*,
   tap the page; **Done**.
9. Back to the library (top left). Tap **+ Import** to show the file
   picker with Files, then cancel.
10. Optional (shows the on-device note reading): Import the sample PDF
    (link in the notes, save it to Files first), open it, tap
    **Read the notes**, wait until it is ready, press Play.
11. Stop the recording from Control Center.

### Upload

The recording lands in Photos. AirDrop it to the Mac (or Photos › Export
Unmodified Original), then:

```
tools/store/review_video.sh ~/Downloads/final-choirbird.mov   # .mov or .mp4
```

It compresses the file with ffmpeg (H.264 + AAC, never upscaled, at most
1920 px high and 3 Mbit/s, refused above 50 MB, sound kept; a 2 min 38 s
888x1920 recording became 8 MB), uploads it
as the App Review **Attachment**, writes the notes above into the **Notes**
field, and prints what App Store Connect now has. Then in App Store
Connect: reply in **App Review** › the message ("Attached a screen
recording and added the requested information to the Notes") and press
**Resubmit to App Review** (or `--submit` on the script).

## Export compliance

`ITSAppUsesNonExemptEncryption` = NO is in the build's `Info.plist`, so no
question is asked per build.

## Putting it into App Store Connect

1. `bash tools/store/make_screenshots.sh` (from the repository root; no
   variables needed). It captures and frames the screenshots and builds the
   upload package in `store-out/` (git-ignored):
   - `store-out/final/<en|sv>/<slot>/`: the 36 screenshots.
   - `store-out/deliver/`: the same, laid out as `fastlane deliver`
     expects: `metadata/en-GB|sv/*.txt` (name, subtitle, promotional text,
     keywords, description, release notes, URLs), review notes,
     categories, and `screenshots/en-GB|sv/`. It stops unless all 36
     screenshots are there.
2. Fill in the copyright holder and the review contact in this file (see
   above), then `python3 tools/store/export_deliver.py` rebuilds the package
   without new screenshots.
3. Upload text and screenshots (API key JSON at
   `~/.appstoreconnect/choirbird-asc.json`, private; settings in
   `tools/store/Deliverfile`: version 1.0, no binary, no submission):

```
cd tools/store && fastlane deliver
```

   Or by hand: App Store Connect › ChoirBird › 1.0 › English (U.S.) /
   Swedish: paste each `.txt`, drag the screenshots into each display size.

4. In App Store Connect: App Privacy (no data collected), age rating
   questionnaire, price Free, the build (0.3.2 (159) or later), then
   Add for Review.

Status 2026-11-25: uploaded with `fastlane deliver` and read back from App
Store Connect: version 1.0 (Prepare for Submission) has the description,
keywords, promotional text and URLs in en-US and sv, name and subtitle in
both, categories Music / Education, and 6 screenshots in order in each of
the three display sizes per language (36). Not yet set: copyright, App
Review contact and notes, App Privacy, age rating, price, build. "What's
New" is skipped by App Store Connect for a first version.

## Product page header and search results (creative assets)

App Store Connect's creative assets (iOS 27 and later) are made by
`bash tools/store/make_banners.sh` (after `make_screenshots.sh`):

- `store-out/banners/universal-en.png` and `universal-sv.png`: 5244 × 2950,
  PNG, RGB, the universal asset (16:9) used for both the product page header
  and the search results. Key art (the ChoirBird mark, the name and one
  line: "Hear your part. Sing it better." / "Hör din stämma. Sjung
  säkrare.") sits inside Apple's art safe area, 1402 × 962 at (1921, 660);
  the script fails if it does not. Around it, on navy with faint staff
  lines, the real iPad mixer and iPhone score screens fill the auxiliary
  area. No prices, URLs, © or awards (Apple's rules).
- `header-<en|sv>.png`: a 3840 × 1646 header-only variant (safe area
  1646 × 661 at (1097, 493)), not uploaded.
- `*-safearea.png`: the same with the safe area outlined, for checking.

`bash tools/store/make_banners.sh --upload` uploads each language's
universal PNG to the app's Asset Library (App Store Connect API 4.5.1) and
places it as `PRODUCT_PAGE_HEADER_ASSET` and `APP_STORE_SEARCH_RESULTS_ASSET`
on the version being prepared (old placements of those types are replaced).

Status 2026-11-25: uploaded and read back: en-US and sv each have the header
and the search results asset, state ACTIVE, and their 18 screenshots.
They are reviewed with version 1.0. Not seen yet in App Store Connect's
product page preview.

## Screenshots

Made by `tools/store/make_screenshots.sh` (real UI in WebKit, public-domain
titles only, framed by `tools/store/compose.py` after the
aso-appstore-screenshots skill: navy background, coral action verb, cream
benefit line, drawn device frame). Headlines live in
`tools/store/headlines.json`. Output (not in git; regenerate any time):
`store-out/final/<lang>/<slot>/NN-name.png`, 6 per slot, 36 in total.

| App Store Connect slot | Folder | Size (portrait) |
|---|---|---|
| iPhone with Dynamic Island, large display (6.9") | `iphone-69` | 1320 × 2868 |
| iPhone with Dynamic Island, medium display (6.3", **required**) | `iphone-63` | 1206 × 2622 |
| iPad 13" display (**required**, the app runs on iPad) | `ipad-13` | 2064 × 2752 |

Upload `en/` to English (U.S.) and `sv/` to Swedish, in file order:

| # | English | Swedish | Shows |
|---|---|---|---|
| 1 | PRACTISE your part in your own score | ÖVA din stämma i dina egna noter | The PDF with the playing bar marked |
| 2 | HEAR every voice on its own | HÖR varje stämma för sig | Mixer, My part on the alto (iPhone: the alto row pops out) |
| 3 | FOLLOW the music bar by bar | FÖLJ musiken takt för takt | Re-engraved notation with the cursor |
| 4 | MARK breaths, dynamics and cues | MARKERA andningar, dynamik och insatser | Highlighter and an *mf* stamp on the PDF |
| 5 | KEEP your whole repertoire at hand | SAMLA hela repertoaren på ett ställe | Library with setlists |
| 6 | READ in any light, even on stage | LÄS i alla ljus, även på scenen | Dark skin |

App Store Connect accepts PNG or JPEG, RGB without alpha; the script checks
every file's size and mode.

Checked 2026-11-25: all 36 files at the exact size, RGB. Each headline was
read back from the finished image with Apple Vision (`cantor-ocr`): 32 of
36 match `headlines.json` letter for letter; the other 4 also match, but
Vision added the phone's own "9:41" status bar (2) or read the heavy "Ä" in
LÄS as "Ă" and the "I" as "L" (2, checked by eye).

**Not verified:** how the set looks in App Store Connect's own preview and on
a phone in the App Store; the status bar and device frame are drawn, not
taken from a device.
