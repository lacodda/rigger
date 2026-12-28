// Builds the command line and lays it where the bundler takes it from: the
// window's installer brings both (docs/adr/0015). `pnpm bundle` runs it, and a
// build of the window alone does not need it.
import { execFileSync } from 'node:child_process'
import { copyFileSync, mkdirSync } from 'node:fs'
import { join, resolve } from 'node:path'

const root = resolve(import.meta.dirname, '..', '..')
const host = /^host: (.+)$/m.exec(execFileSync('rustc', ['-vV'], { encoding: 'utf8' }))[1].trim()
const exe = process.platform === 'win32' ? '.exe' : ''

execFileSync('cargo', ['build', '--release', '--package', 'rigger'], {
  cwd: root,
  stdio: 'inherit',
})
const to = join(root, 'desktop', 'src-tauri', 'binaries')
mkdirSync(to, { recursive: true })
// The bundler looks for the name with the target in it, and takes that off.
copyFileSync(join(root, 'target', 'release', `rigger${exe}`), join(to, `rigger-${host}${exe}`))
console.log(`binaries/rigger-${host}${exe}`)
