import fs from 'node:fs'
import path from 'node:path'
import { changedFile, splitChanges } from './collect/worktrees.ts'
import type { Config } from './config.ts'
import { machine, recheck } from './scan.ts'
import { BACKUPS, log } from './store.ts'
import type { Action, Item, Plan } from './types.ts'
import { DAY, diskSpace, exists, HOME, isInside, iso, must, run } from './util.ts'

export interface Outcome {
  id: string
  name: string
  status: 'deleted' | 'skipped' | 'failed'
  detail: string
  backup: string | null
}

export function needsDiscard(item: Item): boolean {
  return item.kind === 'worktree' && item.loses.length > 0
}

/** Reasons to refuse a confirmed item, from the plan alone. */
export function refuse(plan: Plan, item: Item, discard: boolean, now = Date.now()): string | null {
  if (now - Date.parse(plan.createdAt) > DAY) return 'the scan is more than a day old: scan again'
  if (item.verdict === 'blocked') return `blocked: ${item.reasons.join('; ')}`
  if (needsDiscard(item) && !discard) return `it holds work that is saved nowhere else (${item.loses.length} file(s)): confirm it alone with --discard`
  return null
}

const withoutNumbers = (reason: string) => reason.replace(/\d+/g, '#')

/** Reasons to refuse after the second look. */
export function changed(before: Item, after: Item | null): string | null {
  if (!after) return 'it could not be checked again, or it is already gone'
  if (after.verdict === 'blocked') return `blocked: ${after.reasons.join('; ')}`
  if (after.fingerprint !== before.fingerprint) return 'it changed after you saw it: scan again'
  // Counts and days move on their own; the fingerprint covers what they count.
  const known = new Set(before.reasons.map(withoutNumbers))
  const fresh = after.reasons.filter((r) => !known.has(withoutNumbers(r)))
  if (fresh.length) return `new since the scan: ${fresh.join('; ')}`
  return null
}

/** The last guard before `rm`: a real folder, strictly inside its known parent, inside the home or temp folder. */
export function assertRemovable(target: string, root: string): void {
  if (!path.isAbsolute(target) || path.normalize(target) !== target) throw new Error(`not a plain absolute path: ${target}`)
  if (!fs.lstatSync(target).isDirectory()) throw new Error(`not a folder: ${target}`)
  if (fs.realpathSync(target) !== target) throw new Error(`reached through a symlink: ${target}`)
  if (target === root || !isInside(target, root)) throw new Error(`outside ${root}: ${target}`)
  const home = fs.realpathSync(HOME)
  const inHome = isInside(target, home) && path.relative(home, target).split('/').length >= 2
  if (!inHome && !target.startsWith('/private/var/folders/')) throw new Error(`not in the home or temp folder: ${target}`)
}

async function removeFolder(target: string, root: string): Promise<void> {
  assertRemovable(target, root)
  const result = await run('/bin/rm', ['-rf', '--', target], { timeout: 30 * 60_000 })
  if (exists(target)) throw new Error(`part of it is left: ${result.stderr.trim().split('\n')[0]}`)
}

/** Saves everything git could not bring back, and proves the copy is readable. */
export async function backUp(item: Item, cwd: string, folder: string): Promise<void> {
  fs.mkdirSync(folder, { recursive: true, mode: 0o700 })
  fs.writeFileSync(path.join(folder, 'item.json'), JSON.stringify(item, null, 1), { mode: 0o600 })
  // The user's diff settings can print something that is not a patch.
  const diff = ['diff', '--binary', '--no-ext-diff', '--no-textconv', '--no-color']
  await must('git', [...diff, `--output=${path.join(folder, 'changes.patch')}`, 'HEAD'], { cwd })
  await must('git', [...diff, '--cached', `--output=${path.join(folder, 'staged.patch')}`, 'HEAD'], { cwd })
  // Whole files too: a patch passes through git filters, which can drop lines.
  const files = item.loses
    .map((l) => (l.startsWith('ignored: ') ? l.slice('ignored: '.length) : changedFile(l)))
    .filter((file) => exists(path.join(cwd, file)))
  if (!files.length) return
  const list = path.join(folder, 'files.txt')
  const archive = path.join(folder, 'files.tar.gz')
  fs.writeFileSync(list, files.map((f) => `./${f}`).join('\0') + '\0', { mode: 0o600 })
  await must('tar', ['-czf', archive, '-C', cwd, '--null', '-T', list], { timeout: 30 * 60_000 })
  await must('tar', ['-tzf', archive], { timeout: 30 * 60_000 })
}

/** Amended, rebased or detached commits live only in the worktree's own log. Refs keep them after it is gone. */
export async function keepLooseCommits(cwd: string): Promise<string[]> {
  const lines = async (...args: string[]) => (await must('git', args, { cwd })).split('\n').filter(Boolean)
  const seen = [...new Set(await lines('log', '--walk-reflogs', '--format=%H', 'HEAD'))]
  if (!seen.length) return []
  const loose = new Set(await lines('rev-list', '--ignore-missing', ...seen, '--not', '--glob=*'))
  const own = seen.filter((commit) => loose.has(commit))
  if (!own.length) return []
  const tips = own.length === 1 ? own : await lines('merge-base', '--independent', ...own)
  for (const tip of tips) await must('git', ['update-ref', `refs/disk-manager/${tip.slice(0, 12)}`, tip], { cwd })
  return tips
}

async function removeWorktree(item: Item, action: Extract<Action, { type: 'worktree' }>, config: Config, backup: string | null): Promise<void> {
  if (backup) {
    await backUp(item, action.path, backup)
    const late = changed(item, (await recheck(config, item)).item)
    if (late) throw new Error(`not deleted, it changed during the backup: ${late}`)
  } else {
    const status = splitChanges(await must('git', ['status', '--porcelain=v1', '-z', '--untracked-files=all'], { cwd: action.path }), config.noise)
    for (const file of status.noise) fs.rmSync(path.join(action.path, file))
  }
  await keepLooseCommits(action.path)
  // Without --force git itself refuses when anything uncommitted is left.
  await must('git', ['worktree', 'remove', ...(backup ? ['--force'] : []), action.path], { cwd: action.repo, timeout: 30 * 60_000 })
}

async function perform(item: Item, config: Config, backup: string | null): Promise<void> {
  const { action } = item
  switch (action.type) {
    case 'remove-path':
      return removeFolder(action.path, action.root)
    case 'worktree':
      return removeWorktree(item, action, config, backup)
    case 'simulator':
      await must('xcrun', ['simctl', 'delete', action.udid], { timeout: 10 * 60_000 })
      return
    case 'runtime':
      await must('xcrun', ['simctl', 'runtime', 'delete', action.id], { timeout: 10 * 60_000 })
      return
    case 'emulator':
      await removeFolder(action.path, path.dirname(action.path))
      fs.rmSync(action.ini, { force: true })
  }
}

export async function clean(config: Config, plan: Plan, ids: string[], discard: boolean, progress: (message: string) => void): Promise<{ outcomes: Outcome[]; before: number; after: number }> {
  const items = ids.map((id) => {
    const item = plan.items.find((i) => i.id === id)
    if (!item) throw new Error(`${id} is not in plan ${plan.id}`)
    return item
  })
  if (plan.machine !== (await machine())) throw new Error(`plan ${plan.id} was made on another Mac (${plan.host})`)
  if (discard && items.length !== 1) throw new Error('--discard takes one item at a time')
  const before = diskSpace().free
  const outcomes: Outcome[] = []
  for (const item of items) {
    const result = (status: Outcome['status'], detail: string, backup: string | null = null) =>
      outcomes.push({ id: item.id, name: item.name, status, detail, backup })
    const early = refuse(plan, item, discard)
    if (early) {
      result('skipped', early)
      continue
    }
    progress(item.name)
    let backup: string | null = null
    try {
      const again = await recheck(config, item)
      const late = changed(item, again.item)
      if (late) {
        result('skipped', [late, ...again.warnings].join('; '))
        continue
      }
      backup = needsDiscard(again.item!) ? path.join(BACKUPS, `${plan.id}-${item.id}`) : null
      const free = diskSpace().free
      log({ at: iso(Date.now()), event: 'start', plan: plan.id, item })
      await perform(again.item!, config, backup)
      log({ at: iso(Date.now()), event: 'deleted', plan: plan.id, item, freed: diskSpace().free - free, backup })
      result('deleted', item.recovery, backup)
    } catch (error) {
      const message = (error as Error).message
      log({ at: iso(Date.now()), event: 'failed', plan: plan.id, item, error: message, backup })
      result('failed', message, backup)
    }
  }
  return { outcomes, before, after: diskSpace().free }
}
