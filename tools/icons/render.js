// Render an SVG icon to a 1024 px PNG with the UI harness's WebKit
// (no SVG tool is installed here). PW = a folder with node_modules/playwright,
// for example the harness's $OUT after tools/ui_harness/run.sh:
//   PW=$OUT node tools/icons/render.js tools/icons/conductorbird.svg out.png
const path = require('path')
const { webkit } = require(path.join(process.env.PW || '.', 'node_modules/playwright'))
;(async () => {
  const [src, out] = process.argv.slice(2)
  const svg = require('fs').readFileSync(src, 'utf8')
  const b = await webkit.launch()
  const p = await b.newPage({ viewport: { width: 1024, height: 1024 }, deviceScaleFactor: 1 })
  await p.setContent(`<html><body style="margin:0">${svg}</body></html>`)
  await p.locator('svg').screenshot({ path: out, omitBackground: true })
  await b.close()
})()
