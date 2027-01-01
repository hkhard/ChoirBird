// HELP-01/02: the help text, in Swedish and English, in one place. The
// in-app Help (Help.svelte), the first-run introduction (Tour.svelte) and
// ConductorBird's macOS Help Book (tools/helpbook.mjs) all read it from
// here, so the three never disagree. It is part of the i18n system
// (i18n.svelte.ts re-exports it); it is a plain data module so a build
// script can import it without Svelte.
//
// Write what the app really does on each platform. Say where something is
// not possible yet (Android has no folder sync) rather than promise it.

export type Platform = 'ios' | 'android' | 'mac' | 'windows'
export type Lang = 'sv' | 'en'
export type Ctx = { platform: Platform; conductor: boolean }
/** One piece of a topic: a heading, a paragraph, numbered steps or a tip. */
export type Block = { h?: string; p?: string; steps?: string[]; tip?: string }
export type Topic = { id: string; title: string; keywords: string; blocks: Block[] }
/** One step of the first-run introduction: what it points at, and its words. */
export type TourStep = { target: string; title: string; body: string }

const APP = (c: Ctx) => (c.conductor ? 'ConductorBird' : 'ChoirBird')

/** All help topics for this platform and edition, in reading order. */
export function helpTopics(lang: Lang, c: Ctx): Topic[] {
  const all = lang === 'sv' ? sv(c) : en(c)
  return all.filter((t) => t.blocks.length > 0)
}

/** The five steps of the introduction. */
export function tourSteps(lang: Lang, c: Ctx): TourStep[] {
  return lang === 'sv' ? tourSv(c) : tourEn(c)
}

// ------------------------------------------------------------------ English

function en(c: Ctx): Topic[] {
  const app = APP(c)
  const touch = c.platform === 'ios' || c.platform === 'android'
  const tap = touch ? 'Tap' : 'Click'
  const device = c.platform === 'ios' ? 'iPad or iPhone' : c.platform === 'android' ? 'phone or tablet' : 'computer'
  const topics: Topic[] = [
    {
      id: 'start',
      title: 'Getting started',
      keywords: 'start intro introduction first welcome tour overview',
      blocks: [
        { p: `${app} shows your sheet music and plays every part, so you can practise your own voice with the others around you. Everything stays on your ${device}: no account is needed and nothing is sent anywhere unless you join a choir.` },
        { h: 'The main things, in five steps' },
        {
          steps: [
            'Add your music with Import: PDFs, MusicXML or a forScore library.',
            `${tap} a piece to open it, then press play. Choose your part in the Mixer.`,
            'Gather pieces for a concert in a setlist.',
            'Join your choir under Choir, if your conductor uses ConductorBird.',
            'Keep your library safe and the same on all your devices: see "Your library on all your devices" and "Backup".',
          ],
        },
        { tip: 'You can see the short introduction again at any time: Help, then "Show the introduction".' },
      ],
    },
    {
      id: 'import',
      title: 'Adding scores',
      keywords: 'import add pdf musicxml mxl scan camera share forscore 4sb 4ss files',
      blocks: [
        { steps: [
          `${tap} Import in the library, then From files.`,
          'Pick one or more PDFs, MusicXML files (.musicxml, .mxl) or forScore files (.4sb backups, .4ss setlists).',
          'The pieces appear in All scores. A forScore setlist also becomes a setlist here.',
        ] },
        c.platform === 'ios'
          ? { p: 'From another app (Mail, Safari, Files): use Share and choose Open in ChoirBird, or send a file with AirDrop. You can also put files in the Files app under On My iPad, ChoirBird. They are picked up when you come back to the app.' }
          : c.platform === 'android'
            ? { p: 'From another app (Gmail, Drive, Files): use Share, then ChoirBird.' }
            : { p: 'You can also drag files onto the window.' },
        touch ? { h: 'Scan paper music', p: `${tap} Import, then Scan with the camera. Photograph each page, name the piece, and it is saved as a PDF.` } : {},
        { h: 'Notes from a PDF', p: `A PDF can be played once its notes are known. If a MusicXML file of the same piece is in the library, ${app} offers to combine them, so the cursor follows the music in the PDF while it plays.` },
      ],
    },
    {
      id: 'play',
      title: 'Reading and playing',
      keywords: 'play read open mixer part voice instrument sound tempo loop count-in metronome transpose page turn pedal cursor zoom bigger smaller pinch magnify',
      blocks: [
        { steps: [
          `${tap} a piece in the library to open it.`,
          'Press play. A cursor shows where you are in the music.',
          `${tap} Mixer and ${tap.toLowerCase()} the name of your part. "My part" makes it stand out, "Without me" leaves it out so you sing it yourself, "Balanced" plays all parts alike.`,
          `To change what a part plays as, ${tap.toLowerCase()} the instrument under its name in the Mixer. The change is kept for this piece.`,
        ] },
        { h: 'Practise a hard passage', p: 'Under the play controls: Tempo slows the music down without changing the pitch, Loop repeats bars you choose (tap the first bar, then the last), Count-in gives you a bar of clicks before it starts.' },
        { h: 'Pages', p: `Under More you choose Single, Two pages, Half page or Scroll, and whether a ${tap.toLowerCase()} turns a page or moves one bar. Page-turn pedals (AirTurn, PageFlip) work too: More, Pedal.` },
        ...(touch ? [] : [{ h: 'Zoom', p: `Pinch on the trackpad, or hold ${c.platform === 'mac' ? '⌘' : 'Ctrl'} and scroll, to make the page bigger or smaller. ${c.platform === 'mac' ? '⌘' : 'Ctrl'} with + and − do the same, and with 0 the page fits the window again. The − 100% + buttons are at the bottom of the page. A zoomed original scrolls in all directions; hold Space and drag with the mouse to move it. The notation is laid out again with bigger notes.` }]),
        { h: 'One, two or three systems at a time', p: `${tap} the three dots in a piece and choose 1, 2 or 3 systems under "Show on this page". The page is enlarged so that this many systems fill the screen, and turning moves on to the next ones. Each page can have its own choice: it holds from that page on, until a later page has another. The app remembers it for the piece on this device. It works on the original page, in the Single page view.` },
        { h: 'Original or notation', p: 'Original shows the PDF as it is. Notation shows the notes newly drawn, with only the parts you choose and transposed if you like.' },
      ],
    },
    {
      id: 'mark',
      title: 'Markings in the music',
      keywords: 'annotate annotation pen highlighter marking write draw breath erase',
      blocks: [
        { steps: [
          `${tap} Annotate in a piece.`,
          'Choose Pen or Highlighter and a colour, and write on the page.',
          `${tap} Annotate again when you are done.`,
        ] },
        { p: 'Markings belong to the piece and are saved at once. They come with you to your other devices if you sync your library, and they stay when the conductor sends a corrected version.' },
      ],
    },
    {
      id: 'setlists',
      title: 'Setlists',
      keywords: 'setlist concert list order playlist add rename delete',
      blocks: [
        { steps: [
          `${tap} New setlist and give it a name.`,
          `${tap} Add scores, pick the pieces and ${tap.toLowerCase()} Add. Or drag pieces onto the list.`,
          'Drag the pieces into concert order. A note per piece ("start at bar 9") shows when you open it.',
          `${tap} Play setlist to go through the concert piece by piece.`,
        ] },
        { p: 'Deleting a setlist asks whether to delete the scores that are only in that list too. A setlist that came from your conductor is updated by the conductor.' },
      ],
    },
    {
      id: 'tracks',
      title: 'Practice tracks',
      keywords: 'practice track export audio m4a mp3 part listen car recording follow original bars',
      blocks: [
        { p: 'Make audio files to practise with away from the music, for example in the car: open a piece, then Practice track per part. You get one file per part, with that part in front, to save or share.' },
        { h: 'Play along with a real recording', p: 'Add a recording you have as a file (M4A, MP3, WAV) under the three dots in a piece, at Recording. It plays with the score and has its own volume in the mixer. First say where the music starts in it: choose "Set where the music starts". The recording plays alone, and you tap the big button just as the first note of the score sounds (for a file the app can also find the first sound itself). Then the parts and the recording play together from the start, and you move the parts a little earlier or later until they begin at the same time. If the recording keeps another tempo than the score, open "The recording keeps another tempo than the score" and choose "Follow the recording: mark bars". The recording plays from the start and you tap the big button each time the bar begins. For a recording in steady tempo the first and the last bar are enough: type the number of the last bar before you tap it. The parts, the cursor and the page turns then follow the recording, also when you slow it down. For a recording you have as a file the app can also listen: mark one bar, then choose "Find the rest of the bars automatically". It works best when the recording has a clear beat, and it says so when it hears none. Play and check the result; mark the bars again by tapping where it is wrong. If the parts only drift away slowly, the recording keeps a slightly different tempo: choose "Check later in the song", move the parts until they match there too, and the score follows the tempo of the recording all the way through. This is the way for a song from Apple Music, which the app cannot listen to. While you tap or compare, the buttons sit in a small panel over the score: drag it by its heading, or move it with the arrow keys, so that it does not cover what you read. When a conductor shares a set, the song from Apple Music comes along with its start and tempo. The singer is asked once, "Use the song" or "No thanks"; nothing plays before a yes, and a recording the singer has already chosen is left alone.' },
        { h: 'A song from Apple Music (iPhone, iPad and Mac)', p: 'With an Apple Music subscription you can use a song from Apple Music as the recording: under the three dots, at Recording, choose "Choose a song from Apple Music". On a Mac (macOS 14 or later) you search for the song in the app and pick it from the list. The system plays the song beside the parts, so its volume follows the volume buttons of the device and it is not in the mixer. Set where the music starts in the same way as for a file: the song plays alone, you tap when the first note sounds, and then you move the parts a little by ear. When you press Play the parts wait until the song really sounds, so they begin together. It needs a network, and only the name and the number of the song are saved with the score.' },
      ],
    },
    devicesEn(c),
    backupEn(c),
    {
      id: 'choir',
      title: 'Joining your choir',
      keywords: 'choir join invitation code password rehearsal qr conductor fetch member',
      blocks: [
        { p: 'If your conductor uses ConductorBird, the choir\'s setlists, instructions and rehearsal notes come straight to your device and update by themselves.' },
        { steps: [
          `${tap} Choir.`,
          'Type the invitation code from the conductor\'s email (or paste the link).',
          'Type the password, or the six-digit rehearsal code shown at rehearsal. You can also scan the QR code on the conductor\'s screen with the camera.',
          'Write your name and part, then Join.',
        ] },
        { p: 'New and changed setlists arrive when you open the app and with "Fetch new now". They come straight from the conductor\'s computer and from other singers\' devices, never from a server. If nobody who has a set is online, it arrives later by itself.' },
        { tip: 'Some choirs share through a Dropbox or Google Drive folder instead: Choir, Join through a shared folder. Compare the check code with the conductor\'s.' },
      ],
    },
    troubleEn(c),
  ]
  if (c.conductor) topics.splice(1, 0, ...conductorEn(c))
  return topics
}

function devicesEn(c: Ctx): Topic {
  const keywords = 'sync devices icloud google drive dropbox onedrive folder ipad iphone mac android computer same library move'
  const title = 'Your library on all your devices'
  const what = { p: 'Sync keeps your scores, PDFs, markings, setlists and mixes the same on every device that uses the same folder. Each device writes only its own changes, so cloud services never make "conflicted copies". When two devices change the same thing, the latest change wins. Markings from both are kept.' }
  const rules = { h: 'Good to know', steps: [
    `Use the folder only for your own library. Never use a choir's shared folder (${APP(c)} refuses it), or everybody in the choir would get your whole library.`,
    'Sync runs when you open the app, when you come back to it, and with "Sync now".',
    'The first sync on a new device can take a while: the cloud service downloads the files in the background. Open the app again later and press "Sync now".',
    'Sync is not a backup: a piece deleted on one device is deleted on the others. Make a backup now and then as well.',
  ] }
  if (c.platform === 'android') {
    return { id: 'devices', title, keywords, blocks: [
      { p: 'On Android, ChoirBird cannot yet sync with a folder in Google Drive or Dropbox. Your library lives only inside the app on this device, and it is deleted if the app is uninstalled.' },
      { h: 'Move or copy your library to another device', steps: [
        'Here: About, then Back up now. Choose Google Drive (or Dropbox, or Downloads) and save the file.',
        'On the other device: install ChoirBird and open the backup file from Google Drive (or Dropbox) with ChoirBird. Or: About, then Restore from file, and pick it.',
        'Restore replaces the library on that device. The library that was there is kept aside, not deleted.',
      ] },
      { p: 'This works between Android, iPad, iPhone and computers. Do it again whenever you want the other device to catch up: a backup is a snapshot, not a live sync.' },
      { tip: 'Folder sync on Android is planned. Until then, back up regularly so a lost or reset phone does not take your markings with it.' },
    ] }
  }
  if (c.platform === 'ios') {
    return { id: 'devices', title, keywords, blocks: [
      what,
      { h: 'Set it up with iCloud Drive (recommended)', steps: [
        'Open ChoirBird, tap About, and under "Sync between devices" tap Choose folder.',
        'In the Files window, open iCloud Drive and create a folder, for example ChoirBird. Open it and tap Open.',
        'ChoirBird syncs at once. Do the same on your other iPad or iPhone and choose the same folder.',
        'On a Mac: open ChoirBird, About, Choose folder, and pick the same folder under iCloud Drive in the Finder window.',
      ] },
      { h: 'Dropbox or Google Drive', p: 'They work only if their app is installed and switched on in Files (Files, Browse, the three dots, Edit). Dropbox: tap the folder in the Dropbox app and choose "Make available offline", so the files are really on the iPad. Google Drive only fetches files when they are opened, and syncing through it has not been reliable. Use iCloud Drive or Dropbox for sync, and Google Drive for backups.' },
      { h: 'With an Android device', p: 'Android cannot use a sync folder yet. Move the library with a backup file instead (see Backup).' },
      rules,
    ] }
  }
  const finder = c.platform === 'mac' ? 'Finder' : 'File Explorer'
  return { id: 'devices', title, keywords, blocks: [
    what,
    c.conductor ? { p: 'In ConductorBird this is in Settings, Library on your computers. It is only for you: the members never see this folder.' } : {},
    { h: 'Set it up', steps: [
      c.conductor ? 'Open Settings, then Library on your computers, then Choose folder.' : 'Open About, then under "Sync between devices" choose Choose folder.',
      `Pick or create a folder in iCloud Drive, Dropbox, OneDrive or Google Drive for desktop (it shows in ${finder}).`,
      'Do the same on your other computers, iPad or iPhone and choose the same folder.',
    ] },
    { p: 'An iPad or iPhone reaches the folder through the Files app: iCloud Drive works best there, Dropbox if the folder is kept offline. Android cannot use a sync folder yet. Move the library there with a backup file.' },
    rules,
  ] }
}

function backupEn(c: Ctx): Topic {
  const where = c.platform === 'android' ? 'Google Drive, Dropbox or a computer' : c.platform === 'ios' ? 'iCloud Drive, Dropbox, Google Drive or a computer' : 'a cloud folder or a USB stick'
  return {
    id: 'backup',
    title: 'Backup and a new device',
    keywords: 'backup restore new device move copy file cantorbackup lost reset',
    blocks: [
      { p: `A backup is your whole library in one file: scores, PDFs, markings, setlists and mixes. Save it to ${where}, not only on this device.` },
      { h: 'Make a backup', steps: [
        c.conductor ? 'About ConductorBird (in the app menu), or About in the library, then Back up now.' : 'About, then Back up now.',
        `Choose where to save the file (${where}).`,
      ] },
      { h: 'Restore, or move to a new device', steps: [
        'Install the app on the new device.',
        'Open the backup file with the app (from Files, Drive, Dropbox or Mail), or use About, then Restore from file.',
        'Restoring replaces the library. What was there before is kept aside, not deleted.',
      ] },
      c.platform === 'android' ? { tip: 'On Android your library is deleted with the app. The app reminds you to back up when you have scores of your own and no recent backup.' } : {},
      c.platform === 'windows' && c.conductor ? { tip: 'Installed from the Microsoft Store: uninstalling the app also removes the library and the member register from this computer. Make a backup first if you want to keep them.' } : {},
    ],
  }
}

function troubleEn(c: Ctx): Topic {
  return {
    id: 'trouble',
    title: 'When something does not work',
    keywords: 'problem trouble error not working sync missing space full folder refused waiting help',
    blocks: [
      { h: 'A change from another device has not arrived', steps: [
        'Make sure both devices are online and have opened the app since the change.',
        'Press "Sync now". If it says that files are still on their way, the cloud service has not downloaded them yet: wait a little and try again.',
        c.platform === 'ios' ? 'With Dropbox or Google Drive on an iPad: make the folder available offline, or switch to iCloud Drive.' : 'Check that the cloud app on the computer is running and has finished syncing.',
      ] },
      { h: '"This folder is your library folder" or "the shared folder of a choir"', p: 'Your own library folder and a choir\'s shared folder must be different folders, and one may not be inside the other. Choose or create a separate folder.' },
      { h: '"There is not enough space on this device"', p: 'A set or file was not fetched because it would fill the device. The message says how much is needed and how much is free. Free some space. The next sync tries again by itself.' },
      { h: 'A choir set says "waiting for a device that has it"', p: 'Sets come from the conductor\'s computer and other singers\' devices. If none of them is online right now, the set arrives later by itself.' },
    ],
  }
}

function conductorEn(c: Ctx): Topic[] {
  const mod = c.platform === 'mac' ? 'Cmd' : 'Ctrl'
  return [
    {
      id: 'c-choirs',
      title: 'Choirs and members',
      keywords: 'conductor choir create member invite invitation code password rehearsal qr remove settings',
      blocks: [
        { steps: [
          'Sign in under Settings, Account and plan (the first time you get a free trial).',
          'Settings, Choirs: type the choir\'s name and choose New choir.',
          'Conductor menu, Choir and Members: invite members. The email carries an invitation code and the app link. The password or the rehearsal code lets them in.',
          'At rehearsal, show the rehearsal code or its QR code: singers scan it and are in. You see who joined and can remove anyone.',
        ] },
        { p: 'Members get everything you send straight from your computers and from each other, peer to peer. No score is ever stored on a server, so there is no folder to set up for these choirs.' },
      ],
    },
    {
      id: 'c-register',
      title: 'Member register',
      keywords: 'register roster members list address phone email part voice s1 a2 t1 b2 excel csv import export gdpr board committee group role chairman secretary treasurer',
      blocks: [
        { p: 'The member register keeps everyone in your choirs: name, part (S1, A2, T1, B2 ...), phone, email, address, birthday, member since, status and notes. Open it with Conductor menu, Member Register (' + mod + '+Shift+M).' },
        { steps: [
          'Add person, or Import from Excel: choose your Excel workbook (.xlsx) or a CSV. Swedish or English column names work (Namn, Stämma, Telefon, E-post, Adress ...). People already in the register are left out.',
          'Excel template: saves a workbook with the right columns, an example row and a sheet that explains each column. Fill it in, save, and import it.',
          'Add the ones who have the app: everyone who joined the choir in ChoirBird goes into the register with their name and part, once. Fill in the rest when you like.',
          'The parts are counted at the top. Choose a part to see only those singers, or search for a name, a phone number or a city.',
          'Email those shown opens your mail program with them in Bcc. Export saves the register as a CSV for Excel.',
          'A tick in the App column means the person has joined the choir in ChoirBird.',
        ] },
        { p: 'Besides the voice parts you can have groups such as the board, the party committee or section leaders, each with its own roles (Chairman, Secretary, Treasurer ...).' },
        { steps: [
          'Switch to Groups at the top of the register (or Conductor menu, Groups and Roles). Add the usual groups (later: Conductor Settings, Choirs, Create the usual groups), or your own, and write each group\'s roles, one per line, in the order you want them shown.',
          'Each group shows its roles with who holds them, or Vacant. Choose Vacant, then a person, and Add. Change a role with the menu beside the name, or take someone out with ×.',
          'You can also open a person and choose their role in each group, or Member, or Not in it. Each row in Members has Edit and Delete.',
          'A person opens in a window of their own, free of the main window: open several and put them side by side, or on another screen. Save or Cancel closes the window, and the register shows the change at once.',
          'Choose a group at the top to see its people by role, and email just them. In Excel, a column "Groups and roles" such as "Board (Chairman), Party committee" is read and written too.',
        ] },
        { p: 'The register is only on your computers and in your private library folder, so it follows you to your other computers and into your backups. It is never sent to our server or to the members. You are responsible for it: delete people who ask, and export their data if they ask for it.' },
      ],
    },
    {
      id: 'c-send',
      title: 'Sending setlists to the choir',
      keywords: 'send publish setlist choir version rename delete instructions rehearsal note members',
      blocks: [
        { steps: [
          'Open the setlist in the library.',
          `Conductor menu, Send to the Choir (${mod}+Shift+S), and choose the choir.`,
          'Send again after a change: members get the new version and keep their own markings.',
        ] },
        { p: 'Instructions (per setlist and per piece) and rehearsal notes travel with the set. Renaming a sent setlist renames it for the members. Deleting it asks whether to remove it from their devices too (their scores stay).' },
        { tip: 'Members fetch a set from any device that has it. Right after sending, keep this computer on and the app open for a while, so the first members can get it.' },
      ],
    },
    {
      id: 'c-edit',
      title: 'Correcting notes',
      keywords: 'edit notes correct pitch note value rest tie lyrics time signature keymap musescore sibelius dorico finale undo',
      blocks: [
        { steps: [
          `Open a piece, then Conductor menu, Edit Notes (${mod}+E). The scan stays on the left, the notes on the right.`,
          'Click a note or use the arrow keys. Change pitch with the letters A to G, the note value with the number keys, and sharps and flats with the palette.',
          'Add notes, add a third to a chord, remove notes, type lyrics note by note or change the time signature from the palette.',
          'Bars the app was unsure of when it read the notes have dashed coral staff lines. "Bars to check" goes to the next one, and the scan shows the same bar. Correct it if needed, then press "Checked". Many of these bars are right, and a wrong bar can be missed.',
          'Undo and redo as usual. "As it was" goes back to the notes before the first correction.',
        ] },
        { p: `Choose the keys of the program you know (MuseScore, Sibelius, Dorico or Finale) in Settings, General. "Keys" in the editor lists them. Drag the divider between the scan and the notes to give either more room.` },
        { p: 'Send the setlist again to give the members the corrected notes.' },
      ],
    },
    {
      id: 'c-folder',
      title: 'Folder choirs (without an account)',
      keywords: 'folder choir dropbox google drive shared without account no server transfer code',
      blocks: [
        { p: 'A choir can also live in a shared Dropbox or Google Drive folder, without an account. Everyone who has the folder can read what you send, and there are no invitations, rehearsal codes or member list.' },
        { steps: [
          'Settings, Choirs, Folder choirs: type a name, choose a folder and Create the choir.',
          'Share that folder with the choir in Dropbox or Google Drive.',
          'Members choose Choir, Join through a shared folder, and pick it. Ask them to compare the check code with yours.',
        ] },
        { tip: 'Never use your own library folder for a choir. ConductorBird refuses it.' },
      ],
    },
    {
      id: 'c-computers',
      title: 'Several computers',
      keywords: 'second computer mac windows sign in seats library folder transfer code',
      blocks: [
        { steps: [
          'Sign in with the same email on each computer (Settings, Account and plan). Your choirs, members and sent sets are there at once.',
          'Settings, Library on your computers: choose the same folder on each computer, so scores, setlists, notes and instructions are the same everywhere.',
          'Folder choirs only: on the old computer, Settings, Choirs, Copy transfer code. On the new one, Paste transfer code. Move the code yourself (it is secret), not by email.',
        ] },
        { p: 'A set sent from any of your computers reaches the members as the newest version.' },
      ],
    },
    {
      id: 'c-account',
      title: 'Account and plan',
      keywords: 'account plan trial subscription buy renew cancel admin score manager seats sign out',
      blocks: [
        { p: 'Settings, Account and plan shows who is signed in, your plan and when it renews or ends. Subscribe monthly or yearly there, manage or cancel the subscription, and add score managers (admins) who may send sets for your choirs.' },
        { p: 'Your scores and markings are never on our server. The account holds only the choir, its members and which sets exist.' },
      ],
    },
  ]
}

function tourEn(c: Ctx): TourStep[] {
  const touch = c.platform === 'ios' || c.platform === 'android'
  const tap = touch ? 'Tap' : 'Click'
  const where = c.conductor
    ? 'Help explains everything step by step, also in the Help menu.'
    : `Sync and Backup are under About. Help explains everything step by step.`
  return [
    { target: 'import', title: '1. Add your music', body: `${tap} Import to add PDFs, MusicXML or a forScore library${touch ? ', or scan paper music with the camera' : ''}.` },
    { target: 'scores', title: '2. Open and play', body: `${tap} a piece to open it and press play. In the Mixer you choose your part and hear it in front, or leave it out and sing it yourself.` },
    { target: 'setlists', title: '3. Setlists', body: 'Gather the pieces of a concert in a setlist and put them in order.' },
    c.conductor
      ? { target: 'choir', title: '4. Your choirs', body: 'Everything about your choirs is in the Conductor menu at the top: members, the member register, sending setlists and the rehearsal code. Members get the setlists straight from your computer.' }
      : { target: 'choir', title: '4. Your choir', body: 'Join your choir with the conductor\'s invitation code. Setlists and rehearsal notes then come by themselves.' },
    { target: 'help', title: '5. All your devices, and help', body: `Keep your library the same on all your devices, and safe. ${where}` },
  ]
}

// ------------------------------------------------------------------ Swedish

function sv(c: Ctx): Topic[] {
  const app = APP(c)
  const touch = c.platform === 'ios' || c.platform === 'android'
  const tap = touch ? 'Tryck på' : 'Klicka på'
  const tapLow = touch ? 'tryck på' : 'klicka på'
  const device = c.platform === 'ios' ? 'iPad eller iPhone' : c.platform === 'android' ? 'telefon eller surfplatta' : 'dator'
  const topics: Topic[] = [
    {
      id: 'start',
      title: 'Kom igång',
      keywords: 'start introduktion första välkommen guide översikt',
      blocks: [
        { p: `${app} visar dina noter och spelar alla stämmor, så att du kan öva din egen stämma med de andra runt omkring dig. Allt stannar på din ${device}: du behöver inget konto och inget skickas någonstans om du inte går med i en kör.` },
        { h: 'Det viktigaste, i fem steg' },
        {
          steps: [
            'Lägg till dina noter med Importera: PDF, MusicXML eller ett forScore-bibliotek.',
            `${tap} ett stycke för att öppna det och starta uppspelningen. Välj din stämma i Mixern.`,
            'Samla styckena till en konsert i en lista.',
            'Gå med i din kör under Kör, om dirigenten använder ConductorBird.',
            'Håll biblioteket säkert och lika på alla dina enheter: se "Ditt bibliotek på alla dina enheter" och "Säkerhetskopia".',
          ],
        },
        { tip: 'Du kan se den korta introduktionen igen när du vill: Hjälp, sedan "Visa introduktionen".' },
      ],
    },
    {
      id: 'import',
      title: 'Lägga till noter',
      keywords: 'importera lägg till pdf musicxml mxl skanna kamera dela forscore 4sb 4ss filer',
      blocks: [
        { steps: [
          `${tap} Importera i biblioteket och sedan Från filer.`,
          'Välj en eller flera PDF:er, MusicXML-filer (.musicxml, .mxl) eller forScore-filer (.4sb-säkerhetskopior, .4ss-listor).',
          'Styckena hamnar under Alla noter. En forScore-lista blir också en lista här.',
        ] },
        c.platform === 'ios'
          ? { p: 'Från en annan app (Mail, Safari, Filer): använd Dela och välj Öppna i ChoirBird, eller skicka en fil med AirDrop. Du kan också lägga filer i appen Filer under På min iPad, ChoirBird. De tas in när du kommer tillbaka till appen.' }
          : c.platform === 'android'
            ? { p: 'Från en annan app (Gmail, Drive, Filer): använd Dela och välj ChoirBird.' }
            : { p: 'Du kan också dra filer till fönstret.' },
        touch ? { h: 'Skanna noter på papper', p: `${tap} Importera och sedan Skanna med kameran. Fotografera varje sida, namnge stycket, så sparas det som en PDF.` } : {},
        { h: 'Noter ur en PDF', p: `En PDF kan spelas när dess noter är kända. Om en MusicXML-fil av samma stycke finns i biblioteket föreslår ${app} att slå ihop dem, så att markören följer noterna i PDF:en under uppspelningen.` },
      ],
    },
    {
      id: 'play',
      title: 'Läsa och spela',
      keywords: 'spela läs öppna mixer stämma instrument ljud tempo slinga loop inräkning metronom transponera bläddra pedal markör zoom zooma större mindre nyp förstora',
      blocks: [
        { steps: [
          `${tap} ett stycke i biblioteket för att öppna det.`,
          'Starta uppspelningen. En markör visar var du är i noterna.',
          `${tap} Mixer och ${tapLow} namnet på din stämma. "Min stämma" lyfter fram den, "Utan mig" tar bort den så att du sjunger den själv, "Balans" spelar alla stämmor lika.`,
          `Byt ljud på en stämma: ${tapLow} instrumentet under namnet i Mixern. Bytet sparas för stycket.`,
        ] },
        { h: 'Öva ett svårt ställe', p: 'Vid uppspelningsknapparna: Tempo saktar ner utan att tonhöjden ändras, Slinga upprepar takter du väljer (tryck på första takten och sedan på sista), Inräkning ger en takt klick innan det börjar.' },
        { h: 'Sidor', p: 'Under Mer väljer du En sida, Två sidor, Halvsida eller Rulla, och om en tryckning bläddrar en sida eller flyttar en takt. Bläddringspedaler (AirTurn, PageFlip) fungerar också: Mer, Pedal.' },
        ...(touch ? [] : [{ h: 'Zooma', p: `Nyp på styrplattan, eller håll ner ${c.platform === 'mac' ? '⌘' : 'Ctrl'} och rulla, för att göra sidan större eller mindre. ${c.platform === 'mac' ? '⌘' : 'Ctrl'} med + och − gör samma sak, och med 0 passar sidan fönstret igen. Knapparna − 100% + finns längst ner på sidan. Ett zoomat original rullar åt alla håll; håll ner mellanslag och dra med musen för att flytta det. Notbilden ritas om med större noter.` }]),
        { h: 'Ett, två eller tre system åt gången', p: `${tap} de tre punkterna i ett stycke och välj 1, 2 eller 3 system under "Visa på den här sidan". Sidan förstoras så att så många system fyller skärmen, och när du bläddrar kommer nästa. Varje sida kan ha sitt eget val: det gäller från den sidan och framåt, tills en senare sida får ett annat. Appen minns det för stycket på den här enheten. Det fungerar på originalsidan, i sidvisningen En sida.` },
        { h: 'Original eller notbild', p: 'Original visar PDF:en som den är. Notbild visar noterna nyritade, med bara de stämmor du väljer och transponerade om du vill.' },
      ],
    },
    {
      id: 'mark',
      title: 'Anteckningar i noterna',
      keywords: 'anteckna anteckning penna överstrykning markering skriv rita andning sudda',
      blocks: [
        { steps: [
          `${tap} Anteckna i ett stycke.`,
          'Välj Penna eller Överstrykning och en färg, och skriv på sidan.',
          `${tap} Anteckna igen när du är klar.`,
        ] },
        { p: 'Anteckningarna hör till stycket och sparas direkt. De följer med till dina andra enheter om du synkar biblioteket, och de finns kvar när dirigenten skickar en rättad version.' },
      ],
    },
    {
      id: 'setlists',
      title: 'Listor',
      keywords: 'lista konsert ordning spellista lägg till byt namn radera',
      blocks: [
        { steps: [
          `${tap} Ny lista och ge den ett namn.`,
          `${tap} Lägg till noter, välj styckena och ${tapLow} Lägg till. Eller dra styckena till listan.`,
          'Dra styckena i konsertordning. En anteckning per stycke ("börja i takt 9") visas när du öppnar det.',
          `${tap} Spela listan för att gå igenom konserten stycke för stycke.`,
        ] },
        { p: 'När du raderar en lista får du frågan om noterna som bara finns i den listan ska raderas också. En lista från din dirigent uppdateras av dirigenten.' },
      ],
    },
    {
      id: 'tracks',
      title: 'Övningsfiler',
      keywords: 'övningsfil övningsspår exportera ljud m4a mp3 stämma lyssna bil inspelning följ original takter',
      blocks: [
        { p: 'Gör ljudfiler att öva med utan noter, till exempel i bilen: öppna ett stycke och välj Övningsfil per stämma. Du får en fil per stämma, med den stämman framlyft, att spara eller dela.' },
        { h: 'Spela med en riktig inspelning', p: 'Lägg till en inspelning som du har som fil (M4A, MP3, WAV) under de tre punkterna i ett stycke, vid Inspelning. Den spelas med noterna och har sin egen volym i mixern. Ange först var musiken börjar i den: välj "Ange var musiken börjar". Inspelningen spelas ensam, och du trycker på den stora knappen precis när den första noten i noterna hörs (för en fil kan appen också hitta det första ljudet själv). Sedan spelas stämmorna och inspelningen tillsammans från början, och du flyttar stämmorna lite tidigare eller senare tills de börjar samtidigt. Om inspelningen håller ett annat tempo än noterna öppnar du "Inspelningen håller ett annat tempo än noterna" och väljer "Följ inspelningen: markera takter". Inspelningen spelas från början och du trycker på den stora knappen varje gång takten börjar. För en inspelning i jämnt tempo räcker första och sista takten: skriv numret på sista takten innan du trycker. Stämmorna, markören och sidvändningarna följer sedan inspelningen, även när du sänker tempot. För en inspelning som du har som fil kan appen också lyssna: markera en takt och välj sedan "Hitta resten av takterna automatiskt". Det fungerar bäst när inspelningen har en tydlig puls, och appen säger till när den inte hör någon. Spela och kontrollera resultatet; markera takterna på nytt genom att trycka där det blev fel. Om stämmorna bara glider ifrån långsamt håller inspelningen ett lite annat tempo: välj ”Kontrollera längre fram i låten”, flytta stämmorna tills de går ihop där också, så följer noterna inspelningens tempo genom hela låten. Så gör du med en låt från Apple Music, som appen inte kan lyssna på. Medan du trycker eller jämför ligger knapparna i en liten ruta över noterna: dra den i rubriken, eller flytta den med piltangenterna, så att den inte täcker det du läser. När en dirigent delar ett set följer låten från Apple Music med, med sin start och sitt tempo. Sångaren får frågan en gång, ”Använd låten” eller ”Nej tack”; ingenting spelas före ett ja, och en inspelning som sångaren redan har valt lämnas orörd.' },
        { h: 'En låt från Apple Music (iPhone, iPad och Mac)', p: 'Med ett Apple Music-abonnemang kan du använda en låt från Apple Music som inspelning: under de tre punkterna, vid Inspelning, väljer du "Välj en låt från Apple Music". På en Mac (macOS 14 eller senare) söker du efter låten i appen och väljer den i listan. Systemet spelar låten bredvid stämmorna, så dess volym följer enhetens volymknappar och den finns inte i mixern. Ange var musiken börjar på samma sätt som för en fil: låten spelas ensam, du trycker när den första noten hörs, och sedan flyttar du stämmorna lite efter gehör. När du trycker på Spela väntar stämmorna tills låten verkligen hörs, så att de börjar tillsammans. Det kräver nätverk, och bara låtens namn och nummer sparas med noterna.' },
      ],
    },
    devicesSv(c),
    backupSv(c),
    {
      id: 'choir',
      title: 'Gå med i din kör',
      keywords: 'kör gå med inbjudan kod lösenord övningskod qr dirigent hämta medlem',
      blocks: [
        { p: 'Om din dirigent använder ConductorBird kommer körens listor, instruktioner och repetitionsanteckningar direkt till din enhet och uppdateras av sig själva.' },
        { steps: [
          `${tap} Kör.`,
          'Skriv inbjudningskoden från dirigentens e-post (eller klistra in länken).',
          'Skriv lösenordet, eller den sexsiffriga övningskoden som visas på repetitionen. Du kan också skanna QR-koden på dirigentens skärm med kameran.',
          'Skriv ditt namn och din stämma och välj Gå med.',
        ] },
        { p: 'Nya och ändrade listor kommer när du öppnar appen och med "Hämta nytt nu". De kommer direkt från dirigentens dator och från andra sångares enheter, aldrig från en server. Om ingen som har listan är uppkopplad just nu kommer den senare av sig själv.' },
        { tip: 'Vissa körer delar genom en mapp i Dropbox eller Google Drive i stället: Kör, Gå med genom en delad mapp. Jämför kontrollkoden med dirigentens.' },
      ],
    },
    troubleSv(c),
  ]
  if (c.conductor) topics.splice(1, 0, ...conductorSv(c))
  return topics
}

function devicesSv(c: Ctx): Topic {
  const keywords = 'synka synkronisera enheter icloud google drive dropbox onedrive mapp ipad iphone mac android dator samma bibliotek flytta'
  const title = 'Ditt bibliotek på alla dina enheter'
  const what = { p: 'Synkningen håller dina noter, PDF:er, anteckningar, listor och mixar lika på varje enhet som använder samma mapp. Varje enhet skriver bara sina egna ändringar, så molntjänsterna gör aldrig "konfliktkopior". Ändrar två enheter samma sak vinner den senaste ändringen. Anteckningar från båda finns kvar.' }
  const rules = { h: 'Bra att veta', steps: [
    `Använd mappen bara för ditt eget bibliotek. Använd aldrig en körs delade mapp (${APP(c)} vägrar), annars skulle alla i kören få hela ditt bibliotek.`,
    'Synkningen sker när du öppnar appen, när du kommer tillbaka till den och med "Synka nu".',
    'Första synkningen på en ny enhet kan ta en stund: molntjänsten laddar ner filerna i bakgrunden. Öppna appen igen lite senare och tryck på "Synka nu".',
    'Synkning är ingen säkerhetskopia: ett stycke som raderas på en enhet raderas på de andra. Gör en säkerhetskopia då och då också.',
  ] }
  if (c.platform === 'android') {
    return { id: 'devices', title, keywords, blocks: [
      { p: 'På Android kan ChoirBird ännu inte synka med en mapp i Google Drive eller Dropbox. Ditt bibliotek finns bara i appen på den här enheten, och det raderas om appen avinstalleras.' },
      { h: 'Flytta eller kopiera biblioteket till en annan enhet', steps: [
        'Här: Om, sedan Säkerhetskopiera nu. Välj Google Drive (eller Dropbox eller Nedladdningar) och spara filen.',
        'På den andra enheten: installera ChoirBird och öppna säkerhetskopian från Google Drive (eller Dropbox) med ChoirBird. Eller: Om, sedan Återställ från fil, och välj den.',
        'Återställningen ersätter biblioteket på den enheten. Biblioteket som fanns där sparas undan, det raderas inte.',
      ] },
      { p: 'Det fungerar mellan Android, iPad, iPhone och datorer. Gör om det när du vill att den andra enheten ska komma ikapp: en säkerhetskopia är en ögonblicksbild, inte en löpande synkning.' },
      { tip: 'Synkning med mapp på Android är planerad. Till dess: säkerhetskopiera ofta, så att en borttappad eller återställd telefon inte tar dina anteckningar med sig.' },
    ] }
  }
  if (c.platform === 'ios') {
    return { id: 'devices', title, keywords, blocks: [
      what,
      { h: 'Ställ in med iCloud Drive (rekommenderas)', steps: [
        'Öppna ChoirBird, tryck på Om och under "Synka mellan enheter" på Välj mapp.',
        'I fönstret Filer: öppna iCloud Drive och skapa en mapp, till exempel ChoirBird. Öppna den och tryck på Öppna.',
        'ChoirBird synkar direkt. Gör likadant på din andra iPad eller iPhone och välj samma mapp.',
        'På en Mac: öppna ChoirBird, Om, Välj mapp, och välj samma mapp under iCloud Drive i Finder-fönstret.',
      ] },
      { h: 'Dropbox eller Google Drive', p: 'De fungerar bara om deras app är installerad och påslagen i Filer (Filer, Bläddra, de tre prickarna, Redigera). Dropbox: tryck på mappen i Dropbox-appen och välj "Gör tillgänglig offline", så att filerna verkligen finns på iPaden. Google Drive hämtar bara filer när de öppnas, och synkning genom den har inte varit pålitlig. Använd iCloud Drive eller Dropbox för synkning och Google Drive för säkerhetskopior.' },
      { h: 'Med en Android-enhet', p: 'Android kan ännu inte använda en synkmapp. Flytta biblioteket med en säkerhetskopia i stället (se Säkerhetskopia).' },
      rules,
    ] }
  }
  const finder = c.platform === 'mac' ? 'Finder' : 'Utforskaren'
  return { id: 'devices', title, keywords, blocks: [
    what,
    c.conductor ? { p: 'I ConductorBird finns det under Inställningar, Bibliotek på dina datorer. Det är bara för dig: medlemmarna ser aldrig den här mappen.' } : {},
    { h: 'Ställ in', steps: [
      c.conductor ? 'Öppna Inställningar, sedan Bibliotek på dina datorer, sedan Välj mapp.' : 'Öppna Om och välj Välj mapp under "Synka mellan enheter".',
      `Välj eller skapa en mapp i iCloud Drive, Dropbox, OneDrive eller Google Drive för datorn (den syns i ${finder}).`,
      'Gör likadant på dina andra datorer, din iPad eller iPhone och välj samma mapp.',
    ] },
    { p: 'En iPad eller iPhone når mappen genom appen Filer: där fungerar iCloud Drive bäst, Dropbox om mappen är tillgänglig offline. Android kan ännu inte använda en synkmapp, flytta biblioteket dit med en säkerhetskopia.' },
    rules,
  ] }
}

function backupSv(c: Ctx): Topic {
  const where = c.platform === 'android' ? 'Google Drive, Dropbox eller en dator' : c.platform === 'ios' ? 'iCloud Drive, Dropbox, Google Drive eller en dator' : 'en molnmapp eller ett USB-minne'
  return {
    id: 'backup',
    title: 'Säkerhetskopia och ny enhet',
    keywords: 'säkerhetskopia backup återställ ny enhet flytta kopiera fil cantorbackup borttappad',
    blocks: [
      { p: `En säkerhetskopia är hela ditt bibliotek i en fil: noter, PDF:er, anteckningar, listor och mixar. Spara den i ${where}, inte bara på den här enheten.` },
      { h: 'Gör en säkerhetskopia', steps: [
        c.conductor ? 'Om ConductorBird (i appmenyn), eller Om i biblioteket, sedan Säkerhetskopiera nu.' : 'Om, sedan Säkerhetskopiera nu.',
        `Välj var filen ska sparas (${where}).`,
      ] },
      { h: 'Återställ, eller flytta till en ny enhet', steps: [
        'Installera appen på den nya enheten.',
        'Öppna säkerhetskopian med appen (från Filer, Drive, Dropbox eller e-post), eller välj Om och sedan Återställ från fil.',
        'Återställningen ersätter biblioteket. Det som fanns innan sparas undan, det raderas inte.',
      ] },
      c.platform === 'android' ? { tip: 'På Android raderas biblioteket med appen. Appen påminner dig om att säkerhetskopiera när du har egna noter och ingen ny säkerhetskopia.' } : {},
      c.platform === 'windows' && c.conductor ? { tip: 'Installerad från Microsoft Store: när du avinstallerar appen tas också biblioteket och medlemsregistret bort från den här datorn. Säkerhetskopiera först om du vill ha dem kvar.' } : {},
    ],
  }
}

function troubleSv(c: Ctx): Topic {
  return {
    id: 'trouble',
    title: 'När något inte fungerar',
    keywords: 'problem fel fungerar inte synk saknas utrymme full mapp vägras väntar hjälp',
    blocks: [
      { h: 'En ändring från en annan enhet har inte kommit', steps: [
        'Se till att båda enheterna är uppkopplade och har öppnat appen sedan ändringen.',
        'Tryck på "Synka nu". Om det står att filer fortfarande är på väg har molntjänsten inte laddat ner dem än: vänta en stund och försök igen.',
        c.platform === 'ios' ? 'Med Dropbox eller Google Drive på en iPad: gör mappen tillgänglig offline, eller byt till iCloud Drive.' : 'Kontrollera att molnappen på datorn är igång och har synkat klart.',
      ] },
      { h: '"Den här mappen är din biblioteksmapp" eller "den delade mappen för" en kör', p: 'Din egen biblioteksmapp och en körs delade mapp måste vara olika mappar, och den ena får inte ligga i den andra. Välj eller skapa en egen mapp.' },
      { h: '"Det får inte plats på enheten"', p: 'En lista eller fil hämtades inte eftersom enheten skulle bli full. Meddelandet säger hur mycket som behövs och hur mycket som är ledigt. Frigör utrymme, nästa synkning försöker igen av sig själv.' },
      { h: 'En körlista "väntar på en enhet som har den"', p: 'Listor kommer från dirigentens dator och andra sångares enheter. Om ingen av dem är uppkopplad just nu kommer listan senare av sig själv.' },
    ],
  }
}

function conductorSv(c: Ctx): Topic[] {
  const mod = c.platform === 'mac' ? 'Cmd' : 'Ctrl'
  return [
    {
      id: 'c-choirs',
      title: 'Körer och medlemmar',
      keywords: 'dirigent kör skapa medlem bjud in inbjudan kod lösenord övningskod qr ta bort inställningar',
      blocks: [
        { steps: [
          'Logga in under Inställningar, Konto och plan (första gången får du en gratis provperiod).',
          'Inställningar, Körer: skriv körens namn och välj Ny kör.',
          'Menyn Dirigent, Kör och medlemmar: bjud in medlemmar. E-posten innehåller en inbjudningskod och länken till appen, lösenordet eller övningskoden släpper in dem.',
          'På repetitionen: visa övningskoden eller dess QR-kod, sångarna skannar den och är med. Du ser vilka som gått med och kan ta bort vem som helst.',
        ] },
        { p: 'Medlemmarna får allt du skickar direkt från dina datorer och från varandra. Inga noter lagras någonsin på en server, så det finns ingen mapp att ställa in för de här körerna.' },
      ],
    },
    {
      id: 'c-register',
      title: 'Medlemsregister',
      keywords: 'register medlemmar lista adress telefon e-post stämma s1 a2 t1 b2 excel csv importera exportera gdpr styrelse kommitté grupp roll ordförande sekreterare kassör',
      blocks: [
        { p: 'Medlemsregistret håller alla i dina körer: namn, stämma (S1, A2, T1, B2 …), telefon, e-post, adress, födelsedag, medlem sedan, status och anteckningar. Öppna det med menyn Dirigent, Medlemsregister (' + mod + '+Skift+M).' },
        { steps: [
          'Lägg till person, eller Importera från Excel: välj din Excel-arbetsbok (.xlsx) eller en CSV. Svenska eller engelska kolumnnamn fungerar (Namn, Stämma, Telefon, E-post, Adress …). Den som redan finns i registret läggs inte till igen.',
          'Mall för Excel: sparar en arbetsbok med rätt kolumner, en exempelrad och ett blad som förklarar varje kolumn. Fyll i, spara och importera.',
          'Lägg till de som har appen: alla som gått med i kören i ChoirBird hamnar i registret med namn och stämma, en gång. Fyll i resten när du vill.',
          'Stämmorna räknas överst. Välj en stämma för att bara se de sångarna, eller sök på namn, telefonnummer eller ort.',
          'Mejla de visade öppnar ditt e-postprogram med dem som hemlig kopia. Exportera sparar registret som CSV för Excel.',
          'En bock i kolumnen Appen betyder att personen gått med i kören i ChoirBird.',
        ] },
        { p: 'Förutom stämmorna kan du ha grupper som styrelse, festkommitté eller stämledare, var och en med egna roller (Ordförande, Sekreterare, Kassör …).' },
        { steps: [
          'Välj Grupper överst i registret (eller menyn Dirigent, Grupper och roller). Lägg till de vanliga grupperna (senare: Inställningar, Körer, Skapa de vanliga grupperna) eller egna, och skriv varje grupps roller, en per rad, i den ordning de ska visas.',
          'Varje grupp visar sina roller och vem som har dem, eller Vakant. Välj Vakant, sedan en person, och Lägg till. Byt roll i menyn bredvid namnet, eller ta bort någon ur gruppen med ×.',
          'Du kan också öppna en person och välja rollen i varje grupp, eller Medlem, eller Inte med. Varje rad i Medlemmar har Ändra och Ta bort.',
          'En person öppnas i ett eget fönster, fritt från huvudfönstret: öppna flera och lägg dem bredvid varandra, eller på en annan skärm. Spara eller Avbryt stänger fönstret, och registret visar ändringen direkt.',
          'Välj en grupp överst för att se dess personer efter roll och mejla bara dem. I Excel läses och skrivs kolumnen "Grupper och roller", till exempel "Styrelse (Ordförande), Festkommitté".',
        ] },
        { p: 'Registret finns bara på dina datorer och i din privata biblioteksmapp, så det följer med till dina andra datorer och i dina säkerhetskopior. Det skickas aldrig till vår server eller till medlemmarna. Du ansvarar för det: ta bort den som ber om det och exportera deras uppgifter om de vill ha dem.' },
      ],
    },
    {
      id: 'c-send',
      title: 'Skicka listor till kören',
      keywords: 'skicka publicera lista kör version byt namn radera instruktioner repetitionsanteckning medlemmar',
      blocks: [
        { steps: [
          'Öppna listan i biblioteket.',
          `Menyn Dirigent, Skicka till kören (${mod}+Skift+S), och välj kören.`,
          'Skicka igen efter en ändring: medlemmarna får den nya versionen och behåller sina egna anteckningar.',
        ] },
        { p: 'Instruktioner (per lista och per stycke) och repetitionsanteckningar följer med. Byter du namn på en skickad lista byter den namn hos medlemmarna. Raderar du den får du frågan om den ska tas bort från deras enheter också (deras noter finns kvar).' },
        { tip: 'Medlemmarna hämtar en lista från vilken enhet som helst som har den. Låt datorn vara på och appen öppen en stund direkt efter att du skickat, så att de första medlemmarna hinner få den.' },
      ],
    },
    {
      id: 'c-edit',
      title: 'Rätta noter',
      keywords: 'redigera noter rätta tonhöjd notvärde paus bindebåge sångtext taktart tangenter musescore sibelius dorico finale ångra',
      blocks: [
        { steps: [
          `Öppna ett stycke och välj menyn Dirigent, Redigera noter (${mod}+E). Skanningen finns till vänster och noterna till höger.`,
          'Klicka på en not eller använd piltangenterna. Byt tonhöjd med bokstäverna A till G, notvärde med siffertangenterna och förtecken i paletten.',
          'Lägg till noter, lägg en ters till ett ackord, ta bort noter, skriv sångtext not för not eller byt taktart i paletten.',
          'Takter som appen var osäker på när den läste noterna har streckade notlinjer i korall. "Takter att kontrollera" går till nästa, och skanningen visar samma takt. Rätta den om det behövs och tryck sedan på "Kontrollerad". Många av takterna är rätt, och en felaktig takt kan missas.',
          'Ångra och gör om som vanligt. "Som från början" går tillbaka till noterna före den första rättningen.',
        ] },
        { p: 'Välj tangenterna från programmet du kan (MuseScore, Sibelius, Dorico eller Finale) under Inställningar, Allmänt. "Tangenter" i redigeraren visar dem. Dra i avdelaren mellan skanningen och noterna för att ge den ena mer plats.' },
        { p: 'Skicka listan igen för att ge medlemmarna de rättade noterna.' },
      ],
    },
    {
      id: 'c-folder',
      title: 'Mappkörer (utan konto)',
      keywords: 'mappkör dropbox google drive delad utan konto ingen server flyttkod',
      blocks: [
        { p: 'En kör kan också finnas i en delad mapp i Dropbox eller Google Drive, utan konto. Alla som har mappen kan läsa det du skickar, och det finns inga inbjudningar, övningskoder eller medlemslista.' },
        { steps: [
          'Inställningar, Körer, Mappkörer: skriv ett namn, välj en mapp och Skapa kören.',
          'Dela mappen med kören i Dropbox eller Google Drive.',
          'Medlemmarna väljer Kör, Gå med genom en delad mapp, och väljer den. Be dem jämföra kontrollkoden med din.',
        ] },
        { tip: 'Använd aldrig din egen biblioteksmapp för en kör. ConductorBird vägrar.' },
      ],
    },
    {
      id: 'c-computers',
      title: 'Flera datorer',
      keywords: 'andra datorn mac windows logga in platser biblioteksmapp flyttkod',
      blocks: [
        { steps: [
          'Logga in med samma e-post på varje dator (Inställningar, Konto och plan). Dina körer, medlemmar och skickade listor finns där direkt.',
          'Inställningar, Bibliotek på dina datorer: välj samma mapp på varje dator, så blir noter, listor, anteckningar och instruktioner lika överallt.',
          'Bara mappkörer: på den gamla datorn Inställningar, Körer, Kopiera flyttkod. På den nya Klistra in flyttkod. Flytta koden själv (den är hemlig), inte med e-post.',
        ] },
        { p: 'En lista som skickas från någon av dina datorer når medlemmarna som den nyaste versionen.' },
      ],
    },
    {
      id: 'c-account',
      title: 'Konto och plan',
      keywords: 'konto plan provperiod prenumeration köp förnya avsluta admin notansvarig platser logga ut',
      blocks: [
        { p: 'Inställningar, Konto och plan visar vem som är inloggad, din plan och när den förnyas eller tar slut. Där prenumererar du per månad eller år, hanterar eller avslutar prenumerationen och lägger till notansvariga (administratörer) som får skicka listor till dina körer.' },
        { p: 'Dina noter och anteckningar finns aldrig på vår server. Kontot innehåller bara kören, dess medlemmar och vilka listor som finns.' },
      ],
    },
  ]
}

function tourSv(c: Ctx): TourStep[] {
  const touch = c.platform === 'ios' || c.platform === 'android'
  const tap = touch ? 'Tryck på' : 'Klicka på'
  const where = c.conductor
    ? 'Hjälp förklarar allt steg för steg, också i menyn Hjälp.'
    : 'Synkning och säkerhetskopia finns under Om. Hjälp förklarar allt steg för steg.'
  return [
    { target: 'import', title: '1. Lägg till dina noter', body: `${tap} Importera för att lägga till PDF, MusicXML eller ett forScore-bibliotek${touch ? ', eller skanna noter på papper med kameran' : ''}.` },
    { target: 'scores', title: '2. Öppna och spela', body: `${tap} ett stycke för att öppna det och starta uppspelningen. I Mixern väljer du din stämma och hör den framlyft, eller tar bort den och sjunger den själv.` },
    { target: 'setlists', title: '3. Listor', body: 'Samla styckena till en konsert i en lista och lägg dem i ordning.' },
    c.conductor
      ? { target: 'choir', title: '4. Dina körer', body: 'Allt om dina körer finns i menyn Dirigent högst upp: medlemmar, medlemsregistret, att skicka listor och repetitionskoden. Medlemmarna får listorna direkt från din dator.' }
      : { target: 'choir', title: '4. Din kör', body: 'Gå med i din kör med dirigentens inbjudningskod. Listor och repetitionsanteckningar kommer sedan av sig själva.' },
    { target: 'help', title: '5. Alla dina enheter, och hjälp', body: `Håll biblioteket lika på alla dina enheter, och säkert. ${where}` },
  ]
}
