// Writes latest.json: what an installed window reads to learn that a newer one
// is out, where to take it and how it is signed.
//
//   node desktop/tools/latest-json.mjs <version> <folder with the .sig files>
//
// Every file an update can come as has to be there with its signature: a
// system left out would never hear of an update. An early build is made for
// Windows and Linux alone.
import { existsSync, readFileSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'

/** How many versions back the notes reach: a window shows the ones it missed. */
const VERSIONS = 30

const [version, folder] = process.argv.slice(2)
if (!/^\d+\.\d+\.\d+(-alpha\.\d+)?$/.test(version ?? '') || folder === undefined) {
  console.error('usage: node desktop/tools/latest-json.mjs <version> <folder with the .sig files>')
  process.exit(2)
}

const BUNDLES = {
  'windows-x86_64': `rigger_${version}_x64-setup.exe`,
  'linux-x86_64': `rigger_${version}_amd64.AppImage`,
  'linux-x86_64-deb': `rigger_${version}_amd64.deb`,
  'linux-x86_64-rpm': `rigger-${version}-1.x86_64.rpm`,
  ...(!version.includes('-') && { 'darwin-aarch64': `rigger_${version}_aarch64.app.tar.gz` }),
}

const missing = Object.values(BUNDLES).filter((file) => !existsSync(join(folder, `${file}.sig`)))
if (missing.length > 0) {
  console.error(`no signature for ${missing.join(', ')}`)
  process.exit(1)
}

const sections = readFileSync('CHANGELOG.md', 'utf8')
  .replaceAll('\r\n', '\n')
  .split(/^(?=## \[)/m)
  .slice(1, VERSIONS + 1)
if (!sections[0]?.startsWith(`## [${version}]`)) {
  console.error(`CHANGELOG.md does not begin with ${version}`)
  process.exit(1)
}

const latest = {
  version,
  notes: sections.join('').trim(),
  pub_date: new Date().toISOString(),
  platforms: Object.fromEntries(
    Object.entries(BUNDLES).map(([platform, file]) => [
      platform,
      {
        signature: readFileSync(join(folder, `${file}.sig`), 'utf8').trim(),
        url: `https://github.com/lacodda/rigger/releases/download/v${version}/${file}`,
      },
    ]),
  ),
}
writeFileSync(join(folder, 'latest.json'), `${JSON.stringify(latest, null, 2)}\n`)
console.log(`latest.json: ${version}, ${Object.keys(BUNDLES).length} files to update from`)
