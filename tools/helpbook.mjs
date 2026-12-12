// HELP-03: build the macOS Help Book of ConductorBird (or, DESK-01, of
// ChoirBird) from the same text as the in-app help
// (app/ui/src/lib/helpText.ts), in English and Swedish.
//
//   node tools/helpbook.mjs <dir> [conductor|choir]
//                                  writes <dir>/ConductorBird.help or ChoirBird.help
//
// The app's Info.plist then names it (CFBundleHelpBookFolder /
// CFBundleHelpBookName, set by tools/conductor.sh), so Help > ConductorBird
// Help opens it in the system's Help Viewer and the Help menu's search
// field finds its topics. The search index is made with Apple's hiutil.
import { mkdirSync, writeFileSync, rmSync, existsSync, copyFileSync } from 'node:fs'
import { join, dirname } from 'node:path'
import { execFileSync } from 'node:child_process'
import { fileURLToPath } from 'node:url'

const here = dirname(fileURLToPath(import.meta.url))
const { helpTopics } = await import(join(here, '../app/ui/src/lib/helpText.ts'))

const EDITIONS = {
  conductor: {
    app: 'ConductorBird',
    icon: 'icons-conductor/32x32.png',
    intro: {
      en: 'ConductorBird shows your sheet music, plays every part and sends setlists to your choir. Choose a topic.',
      sv: 'ConductorBird visar dina noter, spelar alla stämmor och skickar listor till din kör. Välj ett ämne.',
    },
  },
  choir: {
    app: 'ChoirBird',
    icon: 'icons/32x32.png',
    intro: {
      en: 'ChoirBird shows your sheet music and plays every part, so you can practise your own. Choose a topic.',
      sv: 'ChoirBird visar dina noter och spelar alla stämmor, så att du kan öva på din egen. Välj ett ämne.',
    },
  },
}
let E = EDITIONS.conductor
const TITLE = { get en() { return `${E.app} Help` }, get sv() { return `Hjälp för ${E.app}` } }
const TOPICS = { en: 'Topics', sv: 'Ämnen' }
const TIP = { en: 'Tip', sv: 'Tips' }
const HOME = { en: 'All topics', sv: 'Alla ämnen' }

const esc = (s) => String(s).replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;').replace(/"/g, '&quot;')

const CSS = `:root { color-scheme: light dark; --accent: #B83E26; }
@media (prefers-color-scheme: dark) { :root { --accent: #FF7A5C; } }
body { font: -apple-system-body; font-family: -apple-system, system-ui, sans-serif; line-height: 1.5; margin: 1.5rem 2rem 3rem; max-width: 46rem; }
h1 { font-size: 1.6rem; margin: 0 0 0.75rem; }
h2 { font-size: 1.1rem; margin: 1.25rem 0 0.25rem; }
ol { padding-left: 1.5rem; }
li { margin: 0.25rem 0; }
a { color: var(--accent); }
.tip { border-left: 0.2rem solid var(--accent); padding-left: 0.75rem; }
nav.home { margin-bottom: 1rem; font-size: 0.9rem; }
ul.topics { list-style: none; padding: 0; }
ul.topics li { margin: 0.4rem 0; font-size: 1.05rem; }
`

function page(lang, title, body, { home = false, keywords = '', description = '' } = {}) {
  return `<!DOCTYPE html>
<html lang="${lang}">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
${home ? `<meta name="AppleTitle" content="${esc(TITLE[lang])}">\n<meta name="AppleIcon" content="icon.png">\n` : ''}<meta name="robots" content="index, anchors">
${keywords ? `<meta name="keywords" content="${esc(keywords)}">\n` : ''}${description ? `<meta name="description" content="${esc(description)}">\n` : ''}<title>${esc(title)}</title>
<link rel="stylesheet" href="style.css">
</head>
<body>
${body}
</body>
</html>
`
}

function topicHtml(lang, tp) {
  const parts = [`<nav class="home"><a href="index.html">${esc(HOME[lang])}</a></nav>`, `<a name="${esc(tp.id)}"></a>`, `<h1>${esc(tp.title)}</h1>`]
  for (const b of tp.blocks) {
    if (b.h) parts.push(`<h2>${esc(b.h)}</h2>`)
    if (b.p) parts.push(`<p>${esc(b.p)}</p>`)
    if (b.steps) parts.push(`<ol>${b.steps.map((s) => `<li>${esc(s)}</li>`).join('')}</ol>`)
    if (b.tip) parts.push(`<p class="tip"><b>${esc(TIP[lang])}:</b> ${esc(b.tip)}</p>`)
  }
  const first = tp.blocks.find((b) => b.p)?.p ?? tp.blocks.find((b) => b.steps)?.steps?.[0] ?? ''
  return page(lang, tp.title, parts.join('\n'), { keywords: tp.keywords, description: first.slice(0, 160) })
}

/** The book's id, also CFBundleHelpBookName in the app's Info.plist. */
export const bookId = (edition = 'conductor') => `se.nikielhard.${EDITIONS[edition].app.toLowerCase()}.help`

export function build(outDir, edition = 'conductor') {
  if (!EDITIONS[edition]) throw new Error(`unknown edition ${edition}`)
  E = EDITIONS[edition]
  const conductor = edition === 'conductor'
  const book = join(outDir, `${E.app}.help`)
  if (existsSync(book)) rmSync(book, { recursive: true })
  const res = join(book, 'Contents', 'Resources')
  for (const lang of ['en', 'sv']) {
    const dir = join(res, `${lang}.lproj`)
    mkdirSync(dir, { recursive: true })
    const topics = helpTopics(lang, { platform: 'mac', conductor })
    writeFileSync(join(dir, 'style.css'), CSS)
    copyFileSync(join(here, '../app/src-tauri', E.icon), join(dir, 'icon.png'))
    const list = topics.map((tp) => `<li><a href="${tp.id}.html">${esc(tp.title)}</a></li>`).join('\n')
    writeFileSync(
      join(dir, 'index.html'),
      page(lang, TITLE[lang], `<h1>${esc(TITLE[lang])}</h1>\n<p>${esc(E.intro[lang])}</p>\n<h2>${esc(TOPICS[lang])}</h2>\n<ul class="topics">\n${list}\n</ul>`, { home: true }),
    )
    for (const tp of topics) writeFileSync(join(dir, `${tp.id}.html`), topicHtml(lang, tp))
    // The search index Help Viewer and the Help menu search use.
    try {
      execFileSync('/usr/bin/hiutil', ['-I', 'corespotlight', '-Caf', join(dir, `${E.app}.cshelpindex`), dir], { stdio: 'pipe' })
      execFileSync('/usr/bin/hiutil', ['-I', 'lsm', '-Caf', join(dir, `${E.app}.helpindex`), dir], { stdio: 'pipe' })
    } catch (e) {
      throw new Error(`hiutil failed for ${lang}: ${e.stderr?.toString() ?? e}`)
    }
  }
  writeFileSync(
    join(book, 'Contents', 'Info.plist'),
    `<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleDevelopmentRegion</key><string>en</string>
  <key>CFBundleIdentifier</key><string>${bookId(edition)}</string>
  <key>CFBundleInfoDictionaryVersion</key><string>6.0</string>
  <key>CFBundleName</key><string>${E.app}</string>
  <key>CFBundlePackageType</key><string>BNDL</string>
  <key>CFBundleShortVersionString</key><string>1</string>
  <key>CFBundleSignature</key><string>hbwr</string>
  <key>CFBundleVersion</key><string>1</string>
  <key>HPDBookAccessPath</key><string>index.html</string>
  <key>HPDBookIndexPath</key><string>${E.app}.cshelpindex</string>
  <key>HPDBookTitle</key><string>${E.app} Help</string>
  <key>HPDBookType</key><string>3</string>
</dict>
</plist>
`,
  )
  return book
}

if (process.argv[1] && fileURLToPath(import.meta.url) === process.argv[1]) {
  const out = process.argv[2]
  if (!out) {
    console.error('usage: node tools/helpbook.mjs <dir> [conductor|choir]')
    process.exit(2)
  }
  console.log('help book: ' + build(out, process.argv[3] ?? 'conductor'))
}
