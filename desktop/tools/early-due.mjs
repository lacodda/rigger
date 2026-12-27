// Says whether the commit CI is on is an early build of the window to put out.
//
//   node desktop/tools/early-due.mjs
//
// One is due when the workspace carries a number like `2.0.0-alpha.3` that no
// tag on origin has, a release commit says it - `chore(release):
// v2.0.0-alpha.3` - and no feature was committed since. So a fix pushed over a
// red release commit goes out under the same number, and work on what comes
// next never does. It goes out from `next` alone: `main` is the stable line,
// whose releases are tagged at a desk.
//
// In CI the answer goes to the job's outputs too: `due` and `version`.
import { execFileSync } from 'node:child_process'
import { appendFileSync, readFileSync } from 'node:fs'

const git = (...args) => execFileSync('git', args, { encoding: 'utf8' }).trim()

const manifest = readFileSync('Cargo.toml', 'utf8')
const version = /\[workspace\.package\]\s+version = "([^"]+)"/.exec(manifest)?.[1]
if (version === undefined) throw new Error('Cargo.toml names no version of the workspace')
const tag = `v${version}`

/** The branch CI is on; none at a desk, where nothing is put out. */
const branch = process.env.GITHUB_REF_NAME

/** Why there is nothing to put out; none when there is. */
function held() {
  if (!/-alpha\.\d+$/.test(version)) return `${tag} is no early build`
  if (branch && branch !== 'next') return `${tag} goes out from next, not from ${branch}`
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
if (why === undefined) {
  // A window that knows no key takes no update, and every copy of it would have
  // to be replaced by hand.
  const config = JSON.parse(readFileSync('desktop/src-tauri/tauri.conf.json', 'utf8'))
  if (!config.plugins.updater.pubkey) {
    console.error('desktop/src-tauri/tauri.conf.json names no key updates are signed with')
    process.exit(1)
  }
}
console.log(why === undefined ? `${tag} goes out from this commit` : `nothing to put out: ${why}`)
if (process.env.GITHUB_OUTPUT)
  appendFileSync(process.env.GITHUB_OUTPUT, `due=${why === undefined}\nversion=${version}\n`)
