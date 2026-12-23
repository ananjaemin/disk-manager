import assert from 'node:assert/strict'
import { execFileSync } from 'node:child_process'
import fs from 'node:fs'
import os from 'node:os'
import path from 'node:path'
import { after, before, test } from 'node:test'
import type { Item } from '../src/types.ts'

// Set before the modules load, so nothing here touches the real state folder.
const root = fs.realpathSync(fs.mkdtempSync(path.join(os.tmpdir(), 'disk-manager-')))
process.env.DISK_MANAGER_STATE = path.join(root, 'state')
const { worktrees } = await import('../src/collect/worktrees.ts')
const { DEFAULTS } = await import('../src/config.ts')
const { clean } = await import('../src/clean.ts')
const { readLog } = await import('../src/store.ts')
const { machine } = await import('../src/scan.ts')
const here = await machine()

const repos = path.join(root, 'repos')
const main = path.join(repos, 'app')
const config = { ...DEFAULTS, repoRoots: [repos], idleDays: { ...DEFAULTS.idleDays, worktree: 0 } }
const git = (cwd: string, ...args: string[]) =>
  execFileSync('git', ['-c', 'user.name=t', '-c', 'user.email=t@example.com', '-c', 'commit.gpgsign=false', ...args], { cwd, encoding: 'utf8' }).trim()

type Context = Parameters<typeof worktrees>[0]
const context = (over: Partial<Context> = {}): Context => ({
  config, now: Date.now(), only: null, warn: () => {},
  usage: { of: () => ({ active: [], passive: [] }), busy: [], references: async () => ({ files: [], complete: true }) },
  history: { of: () => [], failed: [] },
  measure: async () => ({ min: 1, max: 2, newest: null, unreadable: 0 }),
  ...over,
})
const add = (name: string, ...args: string[]) => {
  const folder = path.join(root, 'trees', name)
  git(main, 'worktree', 'add', '-q', ...(args.length ? args : ['-b', name]), folder)
  return folder
}
const find = async (folder: string, over?: Partial<Context>): Promise<Item> => {
  const item = (await worktrees(context(over))).find((i) => i.path === folder)
  assert.ok(item, `${folder} was not found`)
  return item
}
const plan = (item: Item) => ({ id: 'p', host: 'h', machine: here, createdAt: new Date().toISOString(), free: 0, total: 0, items: [item], warnings: [] })
const remove = async (item: Item, discard = false) => (await clean(config, plan(item), [item.id], discard, () => {})).outcomes[0]!

before(() => {
  const origin = path.join(root, 'origin.git')
  fs.mkdirSync(main, { recursive: true })
  git(root, 'init', '-q', '--bare', '-b', 'main', origin)
  git(main, 'init', '-q', '-b', 'main')
  fs.writeFileSync(path.join(main, '.gitignore'), 'node_modules\n.env.local\nevidence\n*.secret\n')
  fs.writeFileSync(path.join(main, 'a.txt'), 'a\n')
  git(main, 'add', '.')
  git(main, 'commit', '-qm', 'first')
  git(main, 'remote', 'add', 'origin', origin)
  git(main, 'push', '-q', '-u', 'origin', 'main')
  git(main, 'remote', 'set-head', 'origin', 'main')
})
after(() => fs.rmSync(root, { recursive: true, force: true }))

test('a merged, clean worktree is ready, and deleting it keeps the branch', async () => {
  const folder = add('done')
  fs.mkdirSync(path.join(folder, 'node_modules'))
  fs.writeFileSync(path.join(folder, 'node_modules/x'), '')
  fs.writeFileSync(path.join(folder, '.watchman-cookie-1'), '')
  const item = await find(folder)
  assert.deepEqual([item.verdict, item.reasons, item.facts.toolLeftovers], ['ready', [], 1])

  assert.equal((await remove(item)).status, 'deleted')
  assert.equal(fs.existsSync(folder), false)
  assert.match(git(main, 'branch', '--list', 'done'), /done/)
  assert.deepEqual(readLog().map((e) => e.event), ['start', 'deleted'])
})

test('unsaved work is refused, then backed up and deleted with --discard', async () => {
  const folder = add('dirty')
  fs.writeFileSync(path.join(folder, 'a.txt'), 'changed\n')
  fs.writeFileSync(path.join(folder, '새 파일.txt'), 'new\n')
  fs.writeFileSync(path.join(folder, '.env.local'), 'x=1\n')
  const item = await find(folder)
  assert.equal(item.verdict, 'check')
  assert.deepEqual(item.loses, ['M a.txt', '?? 새 파일.txt', 'ignored: .env.local'])

  assert.match((await remove(item)).detail, /saved nowhere else/)
  assert.ok(fs.existsSync(folder))

  const done = await remove(item, true)
  assert.equal(done.status, 'deleted', done.detail)
  const restored = path.join(root, 'restored')
  git(main, 'worktree', 'add', '-q', restored, 'dirty')
  git(restored, 'apply', path.join(done.backup!, 'changes.patch'))
  execFileSync('tar', ['-xzf', path.join(done.backup!, 'files.tar.gz'), '-C', restored])
  assert.equal(fs.readFileSync(path.join(restored, 'a.txt'), 'utf8'), 'changed\n')
  assert.equal(fs.readFileSync(path.join(restored, '새 파일.txt'), 'utf8'), 'new\n')
  assert.equal(fs.readFileSync(path.join(restored, '.env.local'), 'utf8'), 'x=1\n')
})

test('work that appears after the scan stops the delete', async () => {
  const folder = add('late')
  const item = await find(folder)
  fs.writeFileSync(path.join(folder, 'late.txt'), '')
  const outcome = await remove(item)
  assert.equal(outcome.status, 'skipped')
  assert.ok(fs.existsSync(path.join(folder, 'late.txt')))
})

test('a folder in use, or with a running agent, is blocked', async () => {
  const folder = add('busy')
  const used = await find(folder, { usage: { of: () => ({ active: ['node (1)'], passive: [] }), busy: [], references: async () => ({ files: [], complete: true }) } })
  assert.equal(used.verdict, 'blocked')
  const running = await find(folder, { history: { of: () => [{ source: 'T3 Code', title: 't', at: null, ref: 'r', live: true }], failed: [] } })
  assert.equal(running.verdict, 'blocked')
})

test('a real process working in the folder is noticed by the second look', async () => {
  const folder = add('open')
  const item = await find(folder)
  const { spawn } = await import('node:child_process')
  const child = spawn('sleep', ['60'], { cwd: folder })
  try {
    const outcome = await remove(item)
    assert.equal(outcome.status, 'skipped')
    assert.match(outcome.detail, /in use by sleep/)
  } finally {
    child.kill()
  }
})

test('commits on no branch are blocked; unpushed commits on a branch need a look', async () => {
  const loose = add('loose', '--detach')
  git(loose, 'commit', '-q', '--allow-empty', '-m', 'only here')
  assert.equal((await find(loose)).verdict, 'blocked')

  const local = add('local')
  git(local, 'commit', '-q', '--allow-empty', '-m', 'not pushed')
  const item = await find(local)
  assert.equal(item.verdict, 'check')
  assert.equal(item.facts.unpushed, 1)
})

test('recent work and protected folders', async () => {
  const folder = add('recent')
  const recent = await find(folder, { config: { ...config, idleDays: { ...config.idleDays, worktree: 3 } } })
  assert.match(recent.reasons.join(), /last activity today/)
  const kept = await worktrees(context({ config: { ...config, protect: [path.dirname(folder)] } }))
  assert.equal(kept.some((i) => i.path === folder), false)
})

test('every ignored file is backed up, however many there are', async () => {
  const folder = add('many')
  for (let i = 0; i < 30; i++) fs.writeFileSync(path.join(folder, `${i}.secret`), `${i}`)
  const done = await remove(await find(folder), true)
  assert.equal(done.status, 'deleted', done.detail)
  const names = execFileSync('tar', ['-tzf', path.join(done.backup!, 'files.tar.gz')], { encoding: 'utf8' })
  assert.equal(names.split('\n').filter((n) => n.endsWith('.secret')).length, 30)
})

test('the backup keeps staged and working versions, whatever the diff settings', async () => {
  const folder = add('staged')
  git(main, 'config', 'diff.external', '/usr/bin/true')
  try {
    fs.writeFileSync(path.join(folder, 'a.txt'), 'staged\n')
    git(folder, 'add', 'a.txt')
    fs.writeFileSync(path.join(folder, 'a.txt'), 'working\n')
    const done = await remove(await find(folder), true)
    assert.equal(done.status, 'deleted', done.detail)
    const saved = (name: string) => fs.readFileSync(path.join(done.backup!, name), 'utf8')
    assert.match(saved('staged.patch'), /\+staged/)
    assert.match(saved('changes.patch'), /\+working/)
    assert.equal(execFileSync('tar', ['-xzOf', path.join(done.backup!, 'files.tar.gz'), './a.txt'], { encoding: 'utf8' }), 'working\n')
  } finally {
    git(main, 'config', '--unset', 'diff.external')
  }
})

test('an edit to a file that was already changed stops the delete', async () => {
  const folder = add('again')
  fs.writeFileSync(path.join(folder, 'a.txt'), 'one\n')
  const item = await find(folder)
  fs.writeFileSync(path.join(folder, 'a.txt'), 'one and more\n')
  const outcome = await remove(item, true)
  assert.equal(outcome.status, 'skipped')
  assert.match(outcome.detail, /changed after you saw it/)
})

test('edits hidden from git status are blocked', async () => {
  for (const flag of ['--skip-worktree', '--assume-unchanged']) {
    const folder = add(`hidden${flag}`)
    git(folder, 'update-index', flag, 'a.txt')
    fs.writeFileSync(path.join(folder, 'a.txt'), 'hidden edit\n')
    assert.equal((await find(folder)).verdict, 'blocked', flag)
  }
})

test('worktrees with submodules are blocked', async () => {
  const folder = add('parent')
  git(folder, '-c', 'protocol.file.allow=always', 'submodule', 'add', '-q', path.join(root, 'origin.git'), 'sub')
  git(folder, 'commit', '-qm', 'add submodule')
  assert.match((await find(folder)).reasons.join(), /submodules/)
})

test('commits left behind by an amend survive', async () => {
  const folder = add('amended')
  git(folder, 'commit', '-q', '--allow-empty', '-m', 'first version')
  const old = git(folder, 'rev-parse', 'HEAD')
  git(folder, 'reset', '-q', '--hard', 'HEAD~1')
  const done = await remove(await find(folder))
  assert.equal(done.status, 'deleted', done.detail)
  assert.match(git(main, 'for-each-ref', '--contains', old), /refs\/disk-manager\//)
})

test('unreadable agent history blocks, because an agent may be running', async () => {
  const folder = add('unknown')
  assert.equal((await find(folder, { history: { of: () => [], failed: ['T3 Code'] } })).verdict, 'blocked')
})

test('a plan from another Mac is refused', async () => {
  const item = await find(add('elsewhere'))
  await assert.rejects(clean(config, { ...plan(item), machine: 'other' }, [item.id], false, () => {}), /another Mac/)
})
