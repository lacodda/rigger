// Says whether the commit CI is on is a release to put out, and which systems
// it is checked on.
//
//   node tools/release-due.mjs
//
// A release is due when Cargo.toml carries a number no tag on origin has, a
// release commit says it - `chore(release): v1.4.0` - and nothing of the next
// version was committed since. So a fix pushed over a red release commit goes
// out under the same number, and work on what comes next never does.
//
// Each line has its branch: an early build of the next major, `2.0.0-alpha.3`,
// goes out from `next` alone, a stable version from `main`.
//
// In CI the answer goes to the job's outputs too: `due`, `version`, `early` and
// `os`.
import { execFileSync } from 'node:child_process'
import { appendFileSync, existsSync, readFileSync } from 'node:fs'

// The machines with macOS are few, and a push waited an hour for one: they take
// a release, the daily run and whoever asks. An early build is not made for them.
const EVERY_PUSH = ['ubuntu-latest', 'windows-latest']
const EVERYWHERE = [...EVERY_PUSH, 'macos-latest']

const git = (...args) => execFileSync('git', args, { encoding: 'utf8' }).trim()

const manifest = readFileSync('Cargo.toml', 'utf8')
const version = /\[workspace\.package\]\s+version = "([^"]+)"/.exec(manifest)?.[1]
if (version === undefined) throw new Error('Cargo.toml names no version of the workspace')
const tag = `v${version}`
const early = version.includes('-')
const home = early ? 'next' : 'main'

// None of the three at a desk, where nothing is put out and only asked.
const { GITHUB_REF_NAME: branch, GITHUB_EVENT_NAME: event, GITHUB_OUTPUT: outputs } = process.env

/** Why there is nothing to put out; none when there is. */
function held() {
  if (event && event !== 'push') return `a ${event} puts nothing out`
  if (branch && branch !== home) return `${tag} goes out from ${home}, not from ${branch}`
  if (git('ls-remote', '--tags', 'origin', `refs/tags/${tag}`) !== '') return `${tag} is out`
  const said = `--grep=^chore(release): ${tag.replaceAll('.', '\\.')}$`
  const release = git('log', '-1', '--format=%H', said)
  if (release === '') return `no release commit says ${tag}`
  const next = git('log', '--format=%s', `${release}..HEAD`)
    .split('\n')
    .find((subject) => /^feat\b/.test(subject) || /^\w+(\([^)]*\))?!:/.test(subject))
  return next === undefined ? undefined : `what comes next has begun: ${next}`
}

const why = held()
const due = why === undefined
const WINDOW = 'desktop/src-tauri/tauri.conf.json'
if (due && !early && existsSync(WINDOW)) {
  // A window that knows no key takes no update, and every copy of it has to be
  // replaced by hand. That can be asked of whoever tries an early build, and of
  // nobody else.
  if (!JSON.parse(readFileSync(WINDOW, 'utf8')).plugins.updater.pubkey) {
    console.error(`${WINDOW} names no key updates are signed with`)
    process.exit(1)
  }
}
console.log(due ? `${tag} goes out from this commit` : `nothing to put out: ${why}`)
if (outputs) {
  const asked = event === 'schedule' || event === 'workflow_dispatch'
  const os = JSON.stringify(!early && (due || asked) ? EVERYWHERE : EVERY_PUSH)
  appendFileSync(outputs, `due=${due}\nversion=${version}\nearly=${early}\nos=${os}\n`)
}
