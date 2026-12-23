import assert from 'node:assert/strict'
import { execFileSync } from 'node:child_process'
import fs from 'node:fs'
import os from 'node:os'
import path from 'node:path'
import { after, test } from 'node:test'
import { assertRemovable, changed, refuse } from '../src/clean.ts'
import { DEFAULTS, isProtected, loadConfig } from '../src/config.ts'
import { keepsakes, parseWorktreeList, splitChanges } from '../src/collect/worktrees.ts'
import { claudeSessions, t3Threads } from '../src/history.ts'
import { measure } from '../src/measure.ts'
import { sizeText } from '../src/render.ts'
import type { Item, Plan } from '../src/types.ts'
import { mentions, readUsage } from '../src/usage.ts'

const root = fs.realpathSync(fs.mkdtempSync(path.join(os.tmpdir(), 'disk-manager-')))
after(() => fs.rmSync(root, { recursive: true, force: true }))

const item = (over: Partial<Item> = {}): Item => ({
  id: 'cache-1', kind: 'cache', name: 'n', path: root, size: { min: 1, max: 1 }, what: '', lastActivity: null,
  verdict: 'ready', reasons: [], recovery: '', loses: [], history: [], facts: {}, fingerprint: 'f',
  action: { type: 'remove-path', path: root, root: path.dirname(root) }, ...over,
})
const plan = (createdAt = new Date().toISOString()): Plan => ({ id: 'p', host: 'h', machine: 'm', createdAt, free: 0, total: 0, items: [], warnings: [] })

test('only a real folder inside its known parent can be removed', () => {
  const folder = path.join(root, 'cache/one')
  fs.mkdirSync(folder, { recursive: true })
  fs.symlinkSync(folder, path.join(root, 'cache/link'))
  fs.writeFileSync(path.join(root, 'cache/file'), '')
  assert.doesNotThrow(() => assertRemovable(folder, path.join(root, 'cache')))
  for (const [target, parent] of [
    [path.join(root, 'cache'), path.join(root, 'cache')],
    [root, path.join(root, 'cache')],
    [path.join(root, 'cache/link'), path.join(root, 'cache')],
    [path.join(root, 'cache/file'), path.join(root, 'cache')],
    [`${root}/cache/one/../..`, root],
    ['relative', root],
    [os.homedir(), path.dirname(os.homedir())],
    [path.join(os.homedir(), 'Library'), os.homedir()],
    ['/usr/local', '/usr'],
  ] as const) {
    assert.throws(() => assertRemovable(target, parent), Error, target)
  }
})

test('a plan refuses blocked items, old scans and unsaved work', () => {
  assert.equal(refuse(plan(), item(), false), null)
  assert.match(refuse(plan('2020-01-01T00:00:00Z'), item(), false)!, /more than a day old/)
  assert.match(refuse(plan(), item({ verdict: 'blocked' }), true)!, /blocked/)
  const dirty = item({ kind: 'worktree', verdict: 'check', loses: ['M a'] })
  assert.match(refuse(plan(), dirty, false)!, /--discard/)
  assert.equal(refuse(plan(), dirty, true), null)
})

test('the second look refuses anything that is not what was confirmed', () => {
  assert.equal(changed(item(), item()), null)
  assert.ok(changed(item(), null))
  assert.ok(changed(item(), item({ verdict: 'blocked' })))
  assert.ok(changed(item(), item({ fingerprint: 'other' })))
  const seen = item({ verdict: 'check', reasons: ['last used 9 day(s) ago'] })
  assert.equal(changed(seen, item({ verdict: 'check', reasons: ['last used 10 day(s) ago'] })), null)
  assert.match(changed(seen, item({ verdict: 'check', reasons: ['named in ~/bot.json'] }))!, /new since the scan/)
})

test('tool leftovers are told apart from work, and renames count once', () => {
  const status = ['?? .watchman-cookie-9', '?? src/.DS_Store', '?? notes.md', 'R  new.ts', 'old.ts', ' M a.ts', ''].join('\0')
  assert.deepEqual(splitChanges(status, DEFAULTS.noise), {
    changes: ['?? notes.md', 'R new.ts', 'M a.ts'],
    noise: ['.watchman-cookie-9', 'src/.DS_Store'],
  })
})

test('the main checkout and missing worktrees are never listed', () => {
  const listing = ['worktree /r\nHEAD 1\nbranch refs/heads/main', 'worktree /w\nHEAD 2\nbranch refs/heads/feat/x\nlocked', 'worktree /gone\nHEAD 3\ndetached\nprunable x', ''].join('\n\n')
  assert.deepEqual(parseWorktreeList(listing), [{ path: '/w', branch: 'feat/x', locked: true }])
})

test('a path matches itself but not a longer sibling', () => {
  assert.ok(mentions('run --dir=/w/app --x', '/w/app'))
  assert.ok(mentions('/w/app/node_modules/.bin/vite', '/w/app'))
  assert.equal(mentions('/w/app-two/x', '/w/app'), false)
})

test('size separates blocks shared with a clone', async () => {
  const folder = path.join(root, 'size')
  fs.mkdirSync(folder)
  execFileSync('dd', ['if=/dev/urandom', `of=${root}/big`, 'bs=1m', 'count=8'], { stdio: 'ignore' })
  execFileSync('cp', ['-c', `${root}/big`, `${folder}/clone`])
  execFileSync('dd', ['if=/dev/urandom', `of=${folder}/own`, 'bs=1m', 'count=2'], { stdio: 'ignore' })
  execFileSync('sync')
  const size = await measure(folder)
  assert.equal(size.max, 10 * 2 ** 20)
  assert.equal(size.min, 2 * 2 ** 20)
  assert.equal(sizeText(size), '2M to 10M')
})

test('open files are found through a symlinked parent', async () => {
  const folder = path.join(root, '새 폴더')
  fs.mkdirSync(folder)
  fs.symlinkSync(root, path.join(root, 'alias'))
  const { spawn } = await import('node:child_process')
  const child = spawn('sleep', ['30'], { cwd: folder })
  try {
    const usage = await readUsage(DEFAULTS)
    assert.match(usage.of(path.join(root, 'alias/새 폴더')).active.join(), /sleep/)
    assert.deepEqual(usage.of(path.join(root, 'size')).active, [])
  } finally {
    child.kill()
  }
})

test('Claude Code sessions are matched to the exact folder', () => {
  const projects = path.join(root, 'projects')
  fs.mkdirSync(path.join(projects, '-w-my-app'), { recursive: true })
  fs.writeFileSync(path.join(projects, '-w-my-app/1.jsonl'), '')
  assert.equal(claudeSessions('/w/my.app', projects)[0]?.title, '1 session')
  assert.deepEqual(claudeSessions('/w/my', projects), [])
})

test('a misspelled setting is an error', () => {
  const file = path.join(root, 'config.json')
  fs.writeFileSync(file, '{"protects": []}')
  assert.throws(() => loadConfig(file), /unknown setting protects/)
})

test('protection covers the folder, what is inside it, and what contains it', () => {
  const kept = path.join(root, 'kept/work')
  fs.mkdirSync(kept, { recursive: true })
  fs.symlinkSync(kept, path.join(root, 'shortcut'))
  const file = path.join(root, 'protect.json')
  for (const written of [`${kept}/`, path.join(root, 'shortcut')]) {
    fs.writeFileSync(file, JSON.stringify({ protect: [written] }))
    const config = loadConfig(file)
    assert.ok(isProtected(config, kept), written)
    assert.ok(isProtected(config, path.join(kept, 'deep')), written)
    assert.ok(isProtected(config, path.dirname(kept)), written)
    assert.equal(isProtected(config, `${kept}-other`), false)
  }
})

test('a reference search that misses a folder says so', async () => {
  const scripts = path.join(root, 'scripts')
  fs.mkdirSync(scripts)
  fs.writeFileSync(path.join(scripts, 'run.sh'), 'emulator -avd test-phone\n')
  const file = path.join(root, 'references.json')
  const search = async (roots: string[], name: string) => {
    fs.writeFileSync(file, JSON.stringify({ referenceRoots: roots }))
    return (await readUsage(loadConfig(file))).references(name)
  }
  assert.deepEqual(await search([scripts], 'test-phone'), { files: [path.join(scripts, 'run.sh')], complete: true })
  assert.deepEqual(await search([scripts], 'no-such-phone'), { files: [], complete: true })
  assert.equal((await search([scripts, path.join(root, 'missing')], 'no-such-phone')).complete, false)
})

test('only whole build folders count as rebuildable', () => {
  const noise = DEFAULTS.noise.map((n) => new RegExp(n))
  const listed = ['node_modules/', 'app/dist/', '.husky/_/', 'x.tsbuildinfo', '.watchman-cookie-1', 'android/app/upload.keystore', 'build/signing.p12', 'evidence/', '.env']
  assert.deepEqual(keepsakes(listed, noise), ['android/app/upload.keystore', 'build/signing.p12', 'evidence/', '.env'])
})

test('a damaged T3 Code database is an error, not an empty history', () => {
  const file = path.join(root, 'broken.sqlite')
  fs.writeFileSync(file, 'not a database, but long enough to be read as one'.repeat(40))
  assert.throws(() => t3Threads(file))
  assert.deepEqual(t3Threads(path.join(root, 'absent.sqlite')), [])
})

test('an empty host name never falls back to this Mac, and clean needs a named plan', () => {
  const cli = (...args: string[]) => {
    const env = { ...process.env, DISK_MANAGER_STATE: path.join(root, 'state') }
    try {
      execFileSync(process.execPath, [path.join(import.meta.dirname, '../src/cli.ts'), ...args], { env, stdio: 'pipe' })
      return ''
    } catch (error) {
      return String((error as { stderr: Buffer }).stderr)
    }
  }
  assert.match(cli('status', '--host', ''), /no host/)
  assert.match(cli('clean', 'latest', 'cache-1', '--confirmed'), /name the plan/)
})
