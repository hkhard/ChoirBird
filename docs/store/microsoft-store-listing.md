# ChoirBird and ConductorBird in the Microsoft Store: what to paste

Everything Partner Center asks for in the first submission of each app, in
English (en-us, primary) and Swedish (sv-se). Identity, packaging and the
general steps are in `docs/microsoft-store.md`. Limits are Partner
Center's: description 10,000 characters, short description 1,000, product
features 20 lines of 200, search terms 7 of 30 (in total 21 words or less).

Packages: `ChoirBird.msixbundle` and `ConductorBird.msixbundle` (x64 and
Arm64) from the `ChoirBird-msix` and `ConductorBird-msix` artifacts of the
Windows workflow (`gh run download <run> -n ChoirBird-msix`). Upload the
unsigned bundle, not `*-test-signed.msixbundle`: the Store signs it.

Screenshots: `OUT=... bash tools/ui_harness/run.sh winstore` (and with
`LANG_UI=sv`) writes `win-choir-<lang>-1..3.png` and
`win-conductor-<lang>-1..3.png` at 1920 x 1080 into `$OUT/shots`.

## Common to both

| Field | Value |
|---|---|
| Category | Music (subcategory none) |
| Secondary category | Education |
| Markets | All markets |
| Visibility | Public, discoverable |
| Age rating (IARC questionnaire) | Category "Utility, productivity, communication or other". No violence, sex, language, drugs, gambling. Shares no user content publicly. ConductorBird: "users can interact or exchange content" Yes (the conductor sends setlists and notes to their own choir; not public). Location: No. Purchases: ConductorBird Yes, outside the Store (digital, the conductor plan) |
| Product declarations | Not accessible on Xbox. No "depends on Store-managed installs". Leave "customers can make backups to OneDrive" on |
| System requirements | Minimum Windows 10 version 2004 (19041), x64 or Arm64, 4 GB memory recommended. Internet: ChoirBird none; ConductorBird for sign-in, choirs and the plan |
| Copyright | © 2026 Hans Kästel Hård |
| Support contact | choirbird-support@nikielhard.se |
| Developed by | Hans Kästel Hård |

## ChoirBird (Store ID 9NVN3WZWJFBQ)

| Field | Value |
|---|---|
| Pricing | Free. No in-app purchases. No free trial |
| Privacy policy URL | https://nikielhard.se/en/choirbird/privacy |
| Website | https://nikielhard.se/en/choirbird |
| Swedish privacy policy / website | https://nikielhard.se/se/choirbird/privacy, https://nikielhard.se/se/choirbird |

### Notes for certification

```
ChoirBird is a free desktop app built with Tauri 2 (Rust and the system WebView2). It needs no account and no sign-in; open the bundled demo score (Mozart, Lacrymosa) in the library and press Play to try it.

Restricted capabilities:
- runFullTrust: ChoirBird is a full-trust desktop (Win32) app packaged as MSIX.
- unvirtualizedResources: the singer's library (scores, annotations, setlists) lives in %APPDATA%\se.nikielhard.choirbird. The same app is also offered as a direct download, and both must use the same library, so it is not virtualized. It is kept on uninstall on purpose, so a singer never loses their marked-up scores.

The app makes no network calls unless the user joins a choir with an invitation from their conductor. No ads, no analytics.
```

### English (en-us)

**Short description**

```
Practise your choir part with the score you already have. ChoirBird plays every voice on its own line, follows the music bar by bar and works offline. Free.
```

**Description**

```
ChoirBird is a practice app for choir singers. Open the score your conductor handed out and ChoirBird plays every voice on its own line, so you can learn your part at home before the next rehearsal.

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
• Click a bar to start from there.

READ THE NOTES FROM A PDF
• Only have a PDF? ChoirBird can read the notes from it, on your own computer, and then play every part.

MARK YOUR MUSIC
• Pen, highlighter, text and stamps (breaths, dynamics, cues) right on the page, in layers you can switch.

YOUR LIBRARY
• Import MusicXML, PDF and forScore files (.4sc and .4ss).
• Setlists, search, tags and ratings. Sync through a folder in OneDrive, Dropbox or another cloud folder, and back up your whole library.
• Export practice tracks for your part.

YOUR CHOIR
• If your conductor uses ConductorBird, join the choir with an invitation or the rehearsal code, and get setlists, instructions and rehearsal notes straight into ChoirBird.

PRIVATE AND OFFLINE
ChoirBird works without an internet connection and needs no account. It sends nothing unless you join a choir, and your scores stay on your computer or in a folder you choose.

Mozart's Lacrymosa is included so you can try everything straight away.

ChoirBird is free software under the GNU AGPL-3.0. Also for iPad and iPhone. In English and Swedish.
```

**Product features** (one per line)

```
Plays every voice of the score with its own instrument
Shows the original PDF with the playing bar marked
My part and Without me mixes for practising your own voice
Slower tempo without changing the pitch, loops, click and count-in
Reads the notes from a PDF on your own computer
Annotations with pen, highlighter, text and stamps
Setlists, forScore import and export, practice track export
Works offline, no account, sends nothing unless you join a choir
```

**Search terms**

```
choir
sheet music
rehearsal
satb
musicxml
singing practice
forscore
```

**What's new in this version**

```
The first version of ChoirBird for Windows.
```

### Swedish (sv-se)

**Short description**

```
Öva din körstämma med noterna du redan har. ChoirBird spelar varje stämma för sig, följer musiken takt för takt och fungerar utan nät. Gratis.
```

**Description**

```
ChoirBird är en övningsapp för körsångare. Öppna noterna du fått av dirigenten så spelar ChoirBird varje stämma för sig, så att du kan lära dig din stämma hemma före nästa repetition.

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
• Klicka på en takt för att börja där.

LÄS IN NOTERNA UR EN PDF
• Har du bara en PDF? ChoirBird kan läsa noterna ur den, på din egen dator, och sedan spela alla stämmor.

ANTECKNA I NOTERNA
• Penna, överstrykning, text och stämplar (andningar, dynamik, insatser) direkt på sidan, i lager som du kan byta mellan.

DITT BIBLIOTEK
• Importera MusicXML, PDF och forScore-filer (.4sc och .4ss).
• Repertoarlistor, sökning, taggar och betyg. Synka via en mapp i OneDrive, Dropbox eller annan molnmapp, och säkerhetskopiera hela biblioteket.
• Exportera övningsspår för din stämma.

DIN KÖR
• Använder din dirigent ConductorBird går du med i kören med en inbjudan eller repetitionskoden och får repertoarlistor, instruktioner och repetitionsanteckningar direkt i ChoirBird.

PRIVAT OCH UTAN NÄT
ChoirBird fungerar utan internet och behöver inget konto. Appen skickar ingenting om du inte går med i en kör, och dina noter stannar på datorn eller i en mapp som du väljer.

Mozarts Lacrymosa finns med så att du kan prova allt direkt.

ChoirBird är fri programvara under GNU AGPL-3.0. Finns också för iPad och iPhone. På svenska och engelska.
```

**Product features**

```
Spelar varje stämma i noterna med eget instrument
Visar original-PDF:en med takten som spelas markerad
Min stämma och Utan mig för att öva just din stämma
Lägre tempo utan att tonhöjden ändras, slingor, klick och inräkning
Läser noterna ur en PDF på din egen dator
Anteckningar med penna, överstrykning, text och stämplar
Repertoarlistor, import och export för forScore, övningsspår
Fungerar utan nät, inget konto, skickar inget om du inte går med i en kör
```

**Search terms**

```
kör
noter
körövning
stämma
satb
musicxml
forscore
```

**What's new**

```
Första versionen av ChoirBird för Windows.
```

## ConductorBird (Store ID 9NSSPNNBM9WR)

| Field | Value |
|---|---|
| Pricing | Free. Free trial: none in the Store (the plan's own trial is sold outside). No Store in-app products |
| Privacy policy URL | https://nikielhard.se/en/conductorbird/privacy |
| Website | https://nikielhard.se/en/conductorbird |
| Swedish privacy policy / website | https://nikielhard.se/se/conductorbird/privacy, https://nikielhard.se/se/conductorbird |
| Additional license terms | "The conductor plan is sold by Nikiel Hård and paid through Stripe, not through the Microsoft Store." |

Store policies 10.8.1 and 10.8.6 let a non-game PC app sell digital content
and subscriptions with its own payment system; say so plainly in the
description and the notes.

**In the public fields below, name ChoirBird only as an app in the Microsoft
Store (it is listed there), and never name other platforms, their stores or
our website.** Certification failed on 2026-12-22 under 10.1.5 ("promotes
acquiring software outside the Store", found: "ChoirBird - product
description"). `python3 tools/store/check_text.py --ms` checks this.

### Notes for certification

```
Changes since the last review (policy 10.1.5): the product description, short description and features no longer point to software outside the Microsoft Store. ChoirBird, our free companion app for singers, is mentioned once and is distributed through the Microsoft Store (Store ID 9NVN3WZWJFBQ, https://apps.microsoft.com/detail/9NVN3WZWJFBQ). Please also process the restricted capability request (10.6.3), explained below.

ConductorBird is a desktop app for choir conductors, built with Tauri 2 (Rust and the system WebView2).

How to test without an account: the library, the reader, playback, the note editor and the member register (Conductor > Member Register, Ctrl+Shift+M) all work without signing in. Folder choirs (Conductor > Manage Choirs > New choir through a shared folder) also need no account.

Sign-in: Settings > Account and plan > enter any email address you can read; a 6-digit code is emailed. A new account gets a 90-day trial of the conductor plan with no payment details.

Payments: the conductor plan (EUR 9.95 a month or EUR 95 a year, tax included) is a digital subscription sold through Stripe Checkout in the user's browser, as Store policies 10.8.1 and 10.8.6 allow for non-game apps. There are no Microsoft Store in-app purchases.

Restricted capabilities:
- runFullTrust: ConductorBird is a full-trust desktop (Win32) app packaged as MSIX.
- The earlier request for unvirtualizedResources is withdrawn (certification report of 2026-12-31, 10.6.3). This package does not declare it. File system and registry write virtualization are both left on, the Windows default: the manifest has no FileSystemWriteVirtualization or RegistryWriteVirtualization element.

Personal data: the member register (names and contact details of the conductor's choir members) is stored only on the conductor's own computer, inside the package's own data folder, and in a private folder they choose if they turn on folder sync. It is never sent to our server. Deleting: each person is deleted from the register in the app (Conductor > Member Register). Uninstalling the app removes the package's data folder, so the library and the register are removed with it; nothing is left behind. The privacy policy describes this: https://nikielhard.se/en/conductorbird/privacy
```

### English (en-us)

**Short description**

```
For choir conductors: send setlists, instructions and rehearsal notes straight to your singers' phones, and keep your choir's member register.
```

**Description**

```
ConductorBird is for the person who leads the choir. Prepare the music on your computer and send it to your singers, who get it on their own devices.

SEND TO THE CHOIR
• Put together the setlist for the next rehearsal or concert and send it to the choir in one go.
• Write instructions for each piece ("breathe before bar 3", "altos hold the note"), with bar references the singers can tap.
• Write rehearsal notes after each rehearsal. Each singer sees what is meant for their part.
• Scores go from your computer to the singers' devices. They are not stored on our server.

YOUR SINGERS JOIN IN SECONDS
• Invite by email with a code, or show the rehearsal code and QR code on the screen at rehearsal.
• Your singers use ChoirBird, our free companion app, available in the Microsoft Store.

THE MEMBER REGISTER
• Everyone in your choir with part (S1 to B2), phone, email, address, birthday and notes.
• Groups and roles besides the parts: board, committees, section leaders.
• Import from Excel and export again. Email a part, a group or everyone shown.
• The register stays on your own computers and in a private folder you choose. It is never sent to our server.

THE SCORE, YOUR WAY
• The original PDF with the bar being played marked, or the notes re-engraved from MusicXML.
• Only have a PDF? ConductorBird reads the notes on your computer, and a note editor lets you correct them.
• Annotations, setlists, forScore import and export, practice tracks for each part.

SEVERAL COMPUTERS, ONE ACCOUNT
• Sign in with your email on your laptop and your desktop. Settings and the library follow you through a folder you choose.

PRICE
ConductorBird is a free download. Folder choirs (through a shared Dropbox, OneDrive or Google Drive folder) and the member register work without a plan. Sending through our server needs the conductor plan: 90 days free, then EUR 9.95 a month or EUR 95 a year, tax included. The plan is sold by Nikiel Hård and paid through Stripe, not through the Microsoft Store. 30-day refund.

In English and Swedish. ConductorBird is free software under the GNU AGPL-3.0.
```

**Product features**

```
Send setlists, instructions and rehearsal notes to the choir's phones
Singers join with an email invitation or the rehearsal QR code
Member register with parts, groups and roles, kept on your own computers
Import the register from Excel and email a part or a group
Reads the notes from a PDF, with a note editor to correct them
Plays every voice with its own instrument, with the PDF as printed
Several computers with one account
Free download; the conductor plan is 90 days free, then EUR 9.95 a month
```

**Search terms**

```
choir
conductor
choir director
member register
rehearsal
sheet music
setlist
```

**What's new**

```
The first version of ConductorBird in the Microsoft Store.
```

### Swedish (sv-se)

**Short description**

```
För körledare: skicka repertoarlistor, instruktioner och repetitionsanteckningar direkt till sångarnas telefoner, och håll körens medlemsregister.
```

**Description**

```
ConductorBird är för den som leder kören. Förbered musiken på datorn och skicka den till sångarna, som får den på sina egna enheter.

SKICKA TILL KÖREN
• Sätt ihop repertoarlistan för nästa repetition eller konsert och skicka den till kören på en gång.
• Skriv instruktioner för varje stycke ("andas före takt 3", "altarna håller tonen"), med takthänvisningar som sångarna kan trycka på.
• Skriv repetitionsanteckningar efter varje repetition. Varje sångare ser det som gäller den egna stämman.
• Noterna går från din dator till sångarnas enheter. De lagras inte på vår server.

SÅNGARNA ÄR MED PÅ NÅGRA SEKUNDER
• Bjud in med e-post och en kod, eller visa repetitionskoden och QR-koden på skärmen på repetitionen.
• Sångarna använder ChoirBird, vår kostnadsfria app för körsångare, som finns i Microsoft Store.

MEDLEMSREGISTRET
• Alla i kören med stämma (S1 till B2), telefon, e-post, adress, födelsedag och anteckningar.
• Grupper och roller utöver stämmorna: styrelse, kommittéer, stämledare.
• Importera från Excel och exportera igen. Mejla en stämma, en grupp eller alla som visas.
• Registret stannar på dina egna datorer och i en privat mapp som du väljer. Det skickas aldrig till vår server.

NOTERNA SOM DU VILL
• Original-PDF:en med takten som spelas markerad, eller noterna omsatta från MusicXML.
• Har du bara en PDF? ConductorBird läser noterna på datorn, och med noteditorn rättar du dem.
• Anteckningar, repertoarlistor, import och export för forScore, övningsspår för varje stämma.

FLERA DATORER, ETT KONTO
• Logga in med din e-post på bärbara och stationära datorn. Inställningar och bibliotek följer med via en mapp som du väljer.

PRIS
ConductorBird är gratis att ladda ner. Mappkörer (via en delad mapp i Dropbox, OneDrive eller Google Drive) och medlemsregistret fungerar utan abonnemang. Att skicka via vår server kräver dirigentabonnemanget: 90 dagar gratis, sedan 9,95 euro i månaden eller 95 euro om året, moms ingår. Abonnemanget säljs av Nikiel Hård och betalas via Stripe, inte via Microsoft Store. 30 dagars ångerrätt med pengarna tillbaka.

På svenska och engelska. ConductorBird är fri programvara under GNU AGPL-3.0.
```

**Product features**

```
Skicka repertoarlistor, instruktioner och repetitionsanteckningar till körens telefoner
Sångarna går med via inbjudan med e-post eller repetitionens QR-kod
Medlemsregister med stämmor, grupper och roller, på dina egna datorer
Importera registret från Excel och mejla en stämma eller en grupp
Läser noterna ur en PDF, med noteditor för att rätta dem
Spelar varje stämma med eget instrument, med PDF:en som den är tryckt
Flera datorer med ett konto
Gratis att ladda ner; dirigentabonnemanget är gratis i 90 dagar, sedan 9,95 euro i månaden
```

**Search terms**

```
kör
körledare
dirigent
medlemsregister
repetition
noter
repertoarlista
```

**What's new**

```
Första versionen av ConductorBird i Microsoft Store.
```
