# ChoirBird on TestFlight

For the full App Store release (listing text, privacy answers, screenshots)
see `docs/store/app-store.md`.

Text to paste into App Store Connect › ChoirBird › TestFlight. Swedish
first (the choir is Swedish), English below. Limits: Beta App Description
4,000 characters, "What to Test" 4,000.

## Public link

**Public link:** _not created yet._ Create it in App Store Connect ›
TestFlight › External Testing › (group) › Public Link, then paste it here:

`https://testflight.apple.com/join/XXXXXXXX`

**Before turning on the public link** (it gives the app to people outside
the team):

1. **Source is public (AGPL section 6):** done. `hkhard/ChoirBird` is public and
   About › Source points at the tag of the build (build 1.0.0 →
   tag `v1.0.0`).
2. ***The Anchor Song* fixture:** removed from GitHub and its history
   (2026-11-25); only Lacrymosa is public.
3. **External testing needs Beta App Review** by Apple for the first build:
   allow about a day.
4. **On-device note recognition (homr):** builds since 0.3.1 contain it. Allowed
   because the source of the exact build is public (decision 2026-11-24, see
   `crates/homr/README.md` for the accepted residual risk). homr, its
   training data and ONNX Runtime are credited in About.

## Uploading a build

1. Build the archive (`HOMR=1 tools/ipad.sh release`, see
   `docs/DEVELOPING.md`), tag the commit `vX.Y.Z` and push the tag.
2. Upload: Xcode › Window › Organizer › Archives › the build ›
   Distribute App › App Store Connect › Upload. (Needs an Apple ID with
   access to team 33ZQ6Q226L under Xcode › Settings › Accounts. Without it
   `xcodebuild -exportArchive` fails with "App Store Connect access for
   33ZQ6Q226L is required".)
3. Export compliance is answered by the build itself
   (`ITSAppUsesNonExemptEncryption` = NO in `Info.plist`), so the build is
   ready for testing once App Store Connect has processed it.
4. Set "What to Test" (both languages, from the section in this file named
   after the version): `tools/store/testflight_notes.rb X.Y.Z` waits for
   processing, sets both texts, reads them back and lists the beta groups
   (the internal group gets every build). Then add the build to the
   external group `ChoirBird_Testers` and submit it for Beta App Review (in
   App Store Connect, or with the API as done for 0.3.3).

## Beta App Description (svenska)

ChoirBird är en övningsapp för körsångare. Den visar dina noter som original-PDF och spelar varje stämma med ett eget instrument, så att du kan öva din stämma, hemma eller på väg till repetitionen.

Det här kan du göra:
• Läsa noter: originalet (PDF) eller omsatta noter från MusicXML. Sidvändning med tryck, svep (som i en bok) eller pedal. Läget "Tryck flyttar en takt" låter dig gå takt för takt.
• Öva: spela alla stämmor eller bara din egen, gör din stämma starkare eller tysta den ("Utan mig"). Tempo, slinga mellan två takter, klick, inräkning och stämton. Markören följer musiken i PDF:en.
• Framföra: läget Framför visar bara noterna och en liten list för sidor och stycken i en repertoarlista.
• Bibliotek: importera MusicXML, PDF och forScore-filer (.4sc och .4ss) via Filer, AirDrop eller "Öppna i ChoirBird". Repertoarlistor, sökning, taggar, betyg. Synk via en mapp i iCloud Drive eller annan molnmapp, och säkerhetskopior.
• Anteckningar: penna, överstrykning och stämplar direkt på noterna.
• iPad och iPhone, ljust, mörkt och sepia, svenska och engelska.

Mozarts Lacrymosa finns med så att du kan prova direkt.

ChoirBird är fri programvara (GNU AGPL-3.0). Källkoden finns under Om ChoirBird › Licens.

## Beta App Description (English)

ChoirBird is a practice app for choir singers. It shows your scores as the original PDF and plays every part with its own instrument, so you can rehearse your own line at home or on the way to rehearsal.

What you can do:
• Read: the original PDF or re-engraved notation from MusicXML. Turn pages by tapping, swiping (like a book) or with a pedal. "Tap moves one bar" lets you step bar by bar.
• Practise: play every part or only yours, make yours louder or mute it ("Without me"). Tempo, loop between two bars, click, count-in and pitch pipe. The cursor follows the music on the PDF.
• Perform: Performance mode shows only the music and a small bar for pages and the pieces in a setlist.
• Library: import MusicXML, PDF and forScore files (.4sc and .4ss) through Files, AirDrop or "Open in ChoirBird". Setlists, search, tags, ratings. Sync through a folder in iCloud Drive or another cloud folder, and backups.
• Annotate: pen, highlighter and stamps on the music.
• iPad and iPhone, light, dark and sepia, Swedish and English.

Mozart's Lacrymosa is included so you can try it straight away.

ChoirBird is free software (GNU AGPL-3.0). The source is linked in About ChoirBird › Licence.

## What to Test (build 1.2.14)

Svenska:
• Nytt: en inspelning ställs in med ett tryck. Välj "Ange var musiken börjar", tryck när första noten hörs, och flytta sedan stämmorna lite tidigare eller senare tills de börjar samtidigt.
• Nytt: om stämmorna glider ifrån långsamt väljer du "Kontrollera längre fram i låten", eller skriver inspelningens tempo i slag per minut. Följer noterna sedan hela vägen?
• Nytt: knapparna som används medan musiken spelas ligger i en liten ruta över noterna. Dra den i rubriken om den är i vägen. Går den lätt att flytta med fingret?
• Nytt, och inte provat mellan riktiga enheter: när dirigenten delar ett set följer låten från Apple Music med, med start och tempo. Du får frågan "Använd låten" under de tre punkterna, vid Inspelning. Stämmer starten och tempot hos dig?
• Berätta vad som var svårt, gick fel eller saknas (skärmbild i TestFlight).

English:
• New: a recording is set up with one tap. Choose "Set where the music starts", tap when the first note sounds, then move the parts a little earlier or later until they begin together.
• New: if the parts slowly drift away, choose "Check later in the song", or type the tempo of the recording in beats a minute. Does the score then follow all the way?
• New: the buttons used while the music plays sit in a small panel over the score. Drag it by its heading if it is in the way. Is it easy to move with a finger?
• New, and not yet tried between real devices: when the conductor shares a set, the song from Apple Music comes along with its start and tempo. You are asked "Use the song" under the three dots, at Recording. Are the start and the tempo right for you?
• Tell us what was hard, went wrong or is missing (screenshot in TestFlight).

## What to Test (build 1.2.13)

Svenska:
• Nytt: noterna kan följa en riktig inspelning. Lägg till en inspelning som fil under de tre punkterna, vid Inspelning, och välj "Följ inspelningen: markera takter". Tryck på knappen när takten börjar.
• Nytt: efter att du markerat en takt kan du välja "Hitta resten av takterna automatiskt". Appen lyssnar då själv. Hamnar markören rätt när du spelar? Säg gärna vilken musik det var.
• Nytt, och inte provat på en riktig enhet: "Välj en låt från Apple Music" (kräver abonnemang). Hörs låten tillsammans med stämmorna? Börjar och stannar den med Spela-knappen? Följer den tempot?
• Nytt: "Visa på den här sidan": 1, 2 eller 3 system åt gången, och valet sparas per sida.
• Berätta vad som var svårt, gick fel eller saknas (skärmbild i TestFlight).

English:
• New: the score can follow a real recording. Add a recording as a file under the three dots, at Recording, and choose "Follow the recording: mark bars". Tap the button when the bar begins.
• New: after marking one bar you can choose "Find the rest of the bars automatically". The app then listens by itself. Does the cursor land right when you play? Please say what music it was.
• New, and not yet tried on a real device: "Choose a song from Apple Music" (needs a subscription). Do you hear the song together with the parts? Does it start and stop with the Play button? Does it follow the tempo?
• New: "Show on this page": 1, 2 or 3 systems at a time, and the choice is kept per page.
• Tell us what was hard, went wrong or is missing (screenshot in TestFlight).

## What to Test (build 1.2.12)

Svenska:
• Den här versionen är kandidaten för App Store. På iPhone och iPad fungerar den som 1.2.11.
• Allt från 1.2.11 finns med: byt instrument på en stämma i Mixern, och "Läs in noterna" klarar långa skanningar.
• Prova det du brukar göra före en repetition: öppna en setlist från kören, spela din stämma, bläddra, anteckna. Fungerar något sämre än förut?
• Berätta vad som var svårt, gick fel eller saknas (skärmbild i TestFlight).

English:
• This build is the candidate for the App Store. On iPhone and iPad it works like 1.2.11.
• Everything from 1.2.11 is included: change a part's instrument in the Mixer, and "Read the notes" handles long scans.
• Try what you usually do before a rehearsal: open a setlist from the choir, play your part, turn pages, annotate. Does anything work worse than before?
• Tell us what was hard, went wrong or is missing (screenshot in TestFlight).

## What to Test (build 1.2.11)

Svenska:
• Nytt: byt instrument på en stämma. Öppna Mixern och tryck på instrumentet under stämmans namn. Välj bland ljud som är bra att öva med, eller bland alla instrument. Bytet sparas för stycket.
• Rättat: exporterade övningsspår använder instrumentet du valt.
• Rättat i 1.2.10: ChoirBird stängs inte längre mitt i "Läs in noterna" på långa skanningar.
• Prova: byt instrument på din stämma medan musiken spelar. Hörs bytet direkt? Är knappen lätt att träffa på telefonen?
• Berätta vad som var svårt, gick fel eller saknas (skärmbild i TestFlight).

English:
• New: change what a part plays as. Open the Mixer and tap the instrument under the part's name. Choose from sounds that are good to practise with, or from all instruments. The change is kept for the piece.
• Fixed: exported practice tracks use the instrument you chose.
• Fixed in 1.2.10: ChoirBird no longer closes in the middle of "Read the notes" on long scans.
• Try: change the instrument of your part while the music plays. Do you hear the change at once? Is the button easy to hit on a phone?
• Tell us what was hard, went wrong or is missing (screenshot in TestFlight).

## What to Test (build 1.2.10)

Svenska:
• Rättat: ChoirBird kunde stängas av telefonen mitt i "Läs in noterna", särskilt med långa skanningar. Inläsningen använder nu ungefär hälften så mycket minne.
• Prova: läs in noterna i en lång skanning, gärna en som kraschade i 1.2.9. Blir den klar? Ungefär hur lång tid tog det per sida?
• Allt från 1.2.9 finns med: säkrare notläsning, och en bild av en uppslagen bok läses som två sidor.
• Berätta vilket stycke och vilken sida som gick fel (skärmbild i TestFlight).

English:
• Fixed: the phone could close ChoirBird in the middle of "Read the notes", mostly with long scans. Reading now uses about half as much memory.
• Try: read the notes in a long scan, ideally one that crashed in 1.2.9. Does it finish? Roughly how long did it take per page?
• Everything from 1.2.9 is included: more accurate note reading, and a picture of an open book is read as two pages.
• Tell us which piece and which page went wrong (screenshot in TestFlight).

## What to Test (build 1.2.9)

Svenska:
• Bättre: "Läs in noterna" läser PDF:er och skanningar säkrare. Takter där rytmen inte går ihop läses en gång till, och notsystem som hör ihop hålls ihop.
• Nytt: en bild av en uppslagen bok läses som två sidor.
• Rättat: "Öppna i ChoirBird" på sidan i inbjudningsmejlet ska öppna appen igen. Det saknades i 1.2.7.
• Prova: läs in noterna i en PDF du känner väl och lyssna. Stämmer takterna och stämmorna med pappret? Ungefär hur lång tid tog det per sida?
• Har du redan läst in ett stycke behåller det sin gamla läsning. Importera PDF:en igen för att prova den nya.
• Foton är svårare än skanningar och rena PDF:er. Räkna med fler fel där.
• Berätta vilket stycke och vilken takt som blev fel (skärmbild i TestFlight).

English:
• Better: "Read the notes" reads PDFs and scans more accurately. Bars where the rhythm does not add up are read once more, and staves that belong together stay together.
• New: a picture of an open book is read as two pages.
• Fixed: "Open in ChoirBird" on the page from the invitation email should open the app again. It was missing in 1.2.7.
• Try: read the notes in a PDF you know well and listen. Do the bars and parts match the paper? Roughly how long did it take per page?
• A piece you have already read keeps its old reading. Import the PDF again to try the new one.
• Photos are harder than scans and clean PDFs. Expect more mistakes there.
• Tell us which piece and which bar went wrong (screenshot in TestFlight).

## What to Test (build 1.2.7)

Svenska:
• Rättat: introduktionens andra steg på en iPhone med många noter. Det lyste upp hela listan och rutan med text gick inte att läsa. Nu pekar det på den första noten och rutan är tydlig.
• Allt från 1.2.6 finns med: Hjälp i appen, introduktionen, besked när en lista från kören inte får plats.
• Prova: Hjälp, "Visa introduktionen". Går alla fem steg att läsa på din telefon?
• Berätta vad som var svårt, gick fel eller saknas (skärmbild i TestFlight).

English:
• Fixed: the second step of the introduction on an iPhone with many scores. It lit up the whole list and its text box could not be read. Now it points at the first score and the box is clear.
• Everything from 1.2.6 is included: Help in the app, the introduction, a message when a setlist from the choir does not fit.
• Try: Help, "Show the introduction". Can you read all five steps on your phone?
• Tell us what was hard, went wrong or is missing (screenshot in TestFlight).

## What to Test (build 1.2.6)

Svenska:
• Nytt: Hjälp i appen. Tryck "Hjälp" i biblioteket: ämnen att söka i, bland annat hur du har ditt bibliotek på alla dina enheter (iCloud Drive, Dropbox, Google Drive).
• Nytt: en kort introduktion i fem steg första gången du öppnar appen. Starta den igen från Hjälp, "Visa introduktionen".
• Nytt: en lista från kören som inte får plats på enheten laddas inte ner till hälften. ChoirBird säger hur mycket plats som behövs.
• Noter som dirigenten rättar ersätter din kopia, och borttagna körlistor tar inte längre plats.
• Prova: öppna Hjälp och läs "Ditt bibliotek på alla dina enheter". Stämmer det, och går det att följa?
• Berätta vad som var svårt, gick fel eller saknas (skärmbild i TestFlight).

English:
• New: Help in the app. Tap "Help" in the library: searchable topics, including how to keep your library on all your devices (iCloud Drive, Dropbox, Google Drive).
• New: a short five-step introduction the first time you open the app. Start it again from Help, "Show the introduction".
• New: a setlist from your choir that does not fit on the device is not half-downloaded. ChoirBird says how much space it needs.
• Scores the conductor corrects replace your copy in place, and removed choir setlists no longer take up space.
• Try: open Help and read "Your library on all your devices". Is it right, and can you follow it?
• Tell us what was hard, went wrong or is missing (screenshot in TestFlight).

## What to Test (build 1.2.5)

Svenska:
• Nytt: lägg till noter inifrån en lista. Öppna listan och tryck "＋ Lägg till noter". Sök, bocka för flera (de läggs till i den ordning du bockar) eller importera nya filer direkt därifrån.
• Rättat: tryck längst upp på skärmen (statusraden) för att rulla listan till början. Fungerade inte i 1.2.4.
• Prova: gör en ny lista och fyll den med "＋ Lägg till noter". Rullar listan upp när du trycker på klockan överst?
• Berätta vad som var svårt, gick fel eller saknas (skärmbild i TestFlight).

English:
• New: add scores from inside a setlist. Open the setlist and tap "＋ Add scores". Search, tick several (they are added in the order you tick them) or import new files right there.
• Fixed: tap the top of the screen (the status bar) to scroll the list back to the start. It did not work in 1.2.4.
• Try: make a new setlist and fill it with "＋ Add scores". Does the list scroll up when you tap the clock at the top?
• Tell us what was hard, went wrong or is missing (screenshot in TestFlight).

## What to Test (build 1.2.4)

Svenska:
• Nytt: när dirigenten byter namn på eller tar bort en skickad lista händer samma sak hos sångarna vid nästa hämtning. Noterna och dina anteckningar finns kvar. Har du själv gett listan ett eget namn behålls det tills dirigenten byter namn.
• Nytt: tryck längst upp på skärmen för att rulla listan till början.
• Prova: tryck "Hämta nytt nu" efter att dirigenten bytt namn på eller tagit bort en lista. Står det "Nytt namn" eller "Dirigenten tog bort"?
• Berätta vad som var svårt, gick fel eller saknas (skärmbild i TestFlight).

English:
• New: when the conductor renames or deletes a setlist they sent, the same happens on the singers' devices at the next fetch. The scores and your annotations stay. A name you gave the setlist yourself stays until the conductor renames it.
• New: tap the top of the screen to scroll the list back to the start.
• Try: tap "Fetch new now" after the conductor renamed or deleted a setlist. Does it say "Renamed" or "Removed by the conductor"?
• Tell us what was hard, went wrong or is missing (screenshot in TestFlight).

## What to Test (build 1.2.3)

Svenska:
• Nytt: listor delas nu bara mellan körens egna enheter. En okänd enhet får inget, och reläservern släpper bara in registrerade ChoirBird-enheter.
• Prova: tryck "Hämta nytt nu" på en telefon i kören. Kommer nya listor fram som förut, även på mobildata?
• Berätta vad som var svårt, gick fel eller saknas (skärmbild i TestFlight).

English:
• New: setlists are now shared only between the choir's own devices. An unknown device gets nothing, and the relay server lets in only registered ChoirBird devices.
• Try: tap "Fetch new now" on a phone in the choir. Do new setlists arrive as before, also on mobile data?
• Tell us what was hard, went wrong or is missing (screenshot in TestFlight).

## What to Test (build 1.2.2)

Svenska:
• Nytt: om ingen som har listan är uppkopplad väcker appen telefonerna som har den. De skickar listan även om ChoirBird ligger i bakgrunden.
• Prova: lägg ChoirBird i bakgrunden på en telefon som har listan (stäng den inte helt). Tryck "Hämta nytt nu" på en annan. Står det "väcker telefoner" och kommer listan fram?
• En app som är helt stängd (bortsvept) kan inte väckas på iPhone.
• Berätta vad som var svårt, gick fel eller saknas (skärmbild i TestFlight).

English:
• New: if nobody who has the setlist is online, the app wakes the phones that have it. They send it even with ChoirBird in the background.
• Try: put ChoirBird in the background on a phone that has the setlist (do not close it fully). Tap "Fetch new now" on another. Does it say "waking phones", and does the setlist arrive?
• An app that is fully closed (swiped away) cannot be woken on iPhone.
• Tell us what was hard, went wrong or is missing (screenshot in TestFlight).

## What to Test (build 1.2.1)

Svenska:
• Nytt: dirigentens listor kommer nu direkt från dirigentens dator eller från andra i kören (peer-to-peer), inte från en server. Under hämtningen visas hur långt den har kommit.
• Fungerar "Hämta nytt nu" i Min kör? Visas förloppet, och kommer listan fram?
• Om ingen som har listan är uppkopplad står det att appen väntar. Försök igen när dirigentens dator är på.
• Berätta vad som var svårt, gick fel eller saknas (skärmbild i TestFlight).

English:
• New: the conductor's setlists now come straight from the conductor's computer or from others in the choir (peer to peer), not from a server. While fetching, the app shows how far it has come.
• Does "Fetch new now" in My choir work? Is the progress shown, and does the setlist arrive?
• If nobody who has the setlist is online, the app says it is waiting. Try again when the conductor's computer is on.
• Tell us what was hard, went wrong or is missing (screenshot in TestFlight).

## What to Test (build 1.1.3)

Svenska:
• Nytt: gå med i en kör genom att skanna kördirigentens QR-kod.
• Repetitionskoden byts nu med jämna mellanrum. Om en kör tas bort får du ett tydligt meddelande.
• Anteckningar för varje setlista och för varje stycke.
• Visar stycket rätt arrangemang per notsystem? Ser crescendo och diminuendo (gafflar) rätt ut?
• Berätta vad som var svårt, gick fel eller saknas (skärmbild i TestFlight).

English:
• New: join a choir by scanning the conductor's QR code.
• The rehearsal code now changes at regular intervals. If a choir is deleted, you get a clear message.
• Notes for each setlist and for each piece.
• Does the piece show the right arrangement per staff system? Do crescendo and diminuendo hairpins look right?
• Tell us what was hard, went wrong or is missing (screenshot in TestFlight).

## What to Test (build 1.1.2)

Svenska:
• Nytt: öppna inbjudan direkt. Tryck "Öppna i ChoirBird" på sidan i mejlet; appen öppnas med inbjudan ifylld och du skriver bara lösenordet.
• Notläsning ur PDF och skanningar är säkrare, och takterna får rätt längd. Efter inläsningen kan du ange vad varje notsystem är (stämma, piano, gitarr …) under ••• › Stämmor.
• Spelar stycket rätt efter "Läs in noterna"? Stämmer takterna med pappret?
• Berätta vad som var svårt, gick fel eller saknas (skärmbild i TestFlight).

English:
• New: open the invitation directly. Tap "Open in ChoirBird" on the page from the email; the app opens with the invitation filled in and you only type the password.
• Reading notes from PDFs and scans is more accurate, and bars come out the right length. After reading, tell ChoirBird what each staff is (voice, piano, guitar …) under ••• › Staves.
• Does the piece play right after "Read the notes"? Do the bars match the paper?
• Tell us what was hard, went wrong or is missing (screenshot in TestFlight).

## What to Test (build 1.1.1)

Svenska:
• Nytt: gå med i din kör med en inbjudningskod. Dirigenten skickar ett mejl med en kod (till exempel KQ7M-2XPA). Tryck "Kör" överst, skriv koden och lösenordet eller repetitionskoden, och tryck "Gå med".
• Har du inte ChoirBird när du öppnar länken i mejlet visar sidan var du hämtar appen.
• Listor från dirigenten kommer med instruktioner och repetitionsanteckningar. Kommer nya versioner när du trycker "Hämta nytt nu"?
• Berätta vad som var svårt, gick fel eller saknas (skärmbild i TestFlight).

English:
• New: join your choir with an invitation code. The conductor sends an email with a code (like KQ7M-2XPA). Tap "Choir" at the top, type the code and the password or rehearsal code, and tap "Join".
• If you do not have ChoirBird when you open the link in the email, the page shows where to get the app.
• Setlists from the conductor come with instructions and rehearsal notes. Do new versions arrive when you tap "Fetch new now"?
• Tell us what was hard, went wrong or is missing (screenshot in TestFlight).

## What to Test (build 1.1.0)

Svenska:
• Nytt: gå med i din kör. Tryck "Kör" överst. Har dirigenten skickat en inbjudan: klistra in länken och skriv lösenordet eller repetitionskoden. Delar dirigenten listorna i Dropbox eller Google Drive: välj "Gå med genom en delad mapp", tryck "Välj mapp …" och välj körens mapp. Jämför kontrollkoden med dirigentens.
• Listor från dirigenten kommer med instruktioner och repetitionsanteckningar (nyast först). Kommer nya versioner när du trycker "Hämta nytt nu"?
• Instruktioner visas nu bara i listor som dirigenten skickat. Saknas något du såg förut?
• Berätta vad som var svårt, gick fel eller saknas (skärmbild i TestFlight).

English:
• New: join your choir. Tap "Choir" at the top. If the conductor sent an invitation: paste the link and type the password or rehearsal code. If the conductor shares setlists in Dropbox or Google Drive: choose "Join through a shared folder", tap "Choose folder …" and pick the choir's folder. Compare the check code with the conductor's.
• Setlists from the conductor come with instructions and rehearsal notes (newest first). Do new versions arrive when you tap "Fetch new now"?
• Instructions now show only in setlists the conductor sent. Is anything missing that you saw before?
• Tell us what was hard, went wrong or is missing (screenshot in TestFlight).

## What to Test (build 1.0.1)

Svenska:
• Nytt: byt namn på en repertoarlista. Öppna listan och tryck "Byt namn".
• Nytt: när du tar bort en lista frågar ChoirBird om noterna som inte finns i någon annan lista ska tas bort också. Du ser vilka det gäller och väljer "Bara listan" eller "Listan och noterna". Noter som finns i en annan lista tas aldrig bort. Stämmer listan över noter?
• Berätta vad som var svårt, gick fel eller saknas (skärmbild i TestFlight).

English:
• New: rename a setlist. Open the list and tap "Rename".
• New: when you delete a setlist, ChoirBird asks whether to also delete the scores that are in no other setlist. You see which ones and choose "Only the setlist" or "Setlist and scores". Scores that are in another setlist are never deleted. Is the list of scores right?
• Tell us what was hard, went wrong or is missing (screenshot in TestFlight).

## What to Test (build 1.0.0)

Svenska:
• Nytt: ChoirBird kan läsa noterna ur en PDF, direkt på enheten. Öppna en PDF som saknar MusicXML och tryck "Läs in noterna" längst ner. Det tar ungefär en minut per sida (första gången längre) och fortsätter medan du gör annat. Spelar stämmorna rätt efteråt? Blev det rätt antal stämmor?
• Nytt: forScore-filer (.4sc) med bara PDF kan läsas in på samma sätt. Behåller stycket sitt namn?
• Repriser, volta (1. och 2. gång), D.S. al Coda och Coda spelas nu som i MuseScore. Lyssna på ett stycke med många repriser: hoppar uppspelningen rätt?
• Nytt i 0.3.2: en båge mellan två noter på samma ton spelas som en enda utdragen ton, både bindebåge och legatobåge (till exempel "da-ah" i slutet av Only You). Bundna noter hålls ut även när två stämmor håller samma ton. Låter det som du sjunger det?
• Nytt i 1.0: startsidans val är nu tre knappar överst: layout (Standard, Listor, Kolumner), färger och Om. På iPhone ligger de på två rader. I Kolumner har noterna en ⋯ i hörnet (lägg till i lista, Info, ta bort) och hela titlarna syns.
• Nytt i 0.9: tre sätt att visa startsidan, välj längst upp: Standard (som förut), Listor (repertoarlistorna som rader, tryck på en för att öppna) och Kolumner (noterna bredvid listorna). I Kolumner: håll in en not och dra den till en lista. Håll den kvar över listan så öppnas den, och du kan släppa noten där den ska ligga. Svep åt höger för att gå tillbaka. Fungerar det med fingret, och syns hela titlarna?
• Nytt i 0.9: när du går tillbaka från ett stycke hamnar du där du var i biblioteket, inte högst upp.
• Sidvändningen är jämnare. När du sveper syns nästa sida under bladet som vänds, i stället för en tom sida.
• Fortsätt gärna testa som förut: din stämma, Utan mig, tempo, slinga, bladvändning och läget Framför.
• Berätta vad som var svårt, gick fel eller saknas (skärmbild i TestFlight). Skriv gärna vilket stycke och vilken takt.

English:
• New: ChoirBird can read the notes from a PDF, on the device. Open a PDF that has no MusicXML and tap "Read the notes" at the bottom. It takes about a minute per page (longer the first time) and carries on while you do other things. Do the parts play correctly afterwards? Did you get the right number of parts?
• New: forScore files (.4sc) with only a PDF can be read the same way. Does the piece keep its name?
• Repeats, first and second endings, D.S. al Coda and Coda now play as in MuseScore. Listen to a piece with many repeats: does playback jump to the right places?
• New in 0.3.2: an arc between two notes of the same pitch plays as one held note, whether it is a tie or a slur (for example "da-ah" at the end of Only You). Tied notes are held also when two parts hold the same note. Does it sound the way you sing it?
• New in 1.0: the home screen choices are now three pills at the top: layout (Standard, Lists, Columns), colours and About. On iPhone they sit on two rows. In Columns each score has a ⋯ in its corner (add to list, Info, delete) and the whole titles show.
• New in 0.9: three ways to show the home screen, pick at the top: Standard (as before), Lists (setlists as rows, tap one to open it) and Columns (scores beside the setlists). In Columns: press and hold a score and drag it to a list. Hold it over the list and the list opens, so you can drop the score where it belongs. Swipe right to go back. Does it work with your finger, and do you see the whole titles?
• New in 0.9: coming back from a piece puts you where you were in the library, not at the top.
• Smoother page turns. When you swipe, the next page shows under the sheet being turned instead of a blank page.
• Please keep testing as before: your part, Without me, tempo, loop, page turns and Performance mode.
• Tell us what was hard, broken or missing (screenshot feedback in TestFlight). Mention the piece and the bar if you can.

## Feedback email and other fields

- **Feedback email:** choirbird-support@nikielhard.se
- **Marketing URL:** https://nikielhard.se/en/choirbird (Swedish: https://nikielhard.se/se/choirbird)
- **Privacy Policy URL:** https://nikielhard.se/en/choirbird/privacy. ChoirBird collects no data, has no tracking and makes no network calls; scores stay on the device or in a folder you choose (see `app/src-tauri/gen/apple/PrivacyInfo.xcprivacy`). Note recognition also runs on the device.
- **Sign-in required:** no.
- **Beta App Review notes:** ChoirBird needs no account. To try it, open the included Lacrymosa and press Play. To try note recognition, open any PDF score without MusicXML and tap "Read the notes"; it runs on the device and takes about a minute per page.
- **Licence agreement:** the GNU AGPL-3.0 with the app store permission (`LICENSE`, `LICENSE-EXCEPTIONS.md`).
