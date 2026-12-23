import fs from 'node:fs'
import path from 'node:path'
import type { Item } from '../types.ts'
import { isProtected } from '../config.ts'
import { measure } from '../measure.ts'
import { children, exists, hash, idleDays, isDir, iso, must, run, tilde } from '../util.ts'
import { type Context, itemId, Judge, wanted } from './context.ts'

/** Folders that a build or install brings back when the whole folder is ignored. */
const REBUILDABLE_DIR =
  /(^|\/)(node_modules|dist|build|out|target|coverage|Pods|DerivedData|generated|__generated__|__pycache__|venv|\.husky\/_|\.(next|nuxt|turbo|expo|cache|parcel-cache|venv|gradle|cxx|kotlin|svelte-kit|pytest_cache|mypy_cache|ruff_cache))$/
const REBUILDABLE_FILE = /(^|\/)(\.eslintcache|[^/]*\.tsbuildinfo|[^/]*\.log|[^/]*\.example|expo-env\.d\.ts|next-env\.d\.ts)$/

/**
 * Ignored files that nothing would bring back. Git lists a folder with a trailing slash only when all
 * of it is ignored, so a signing key ignored inside a tracked `build` folder is still reported.
 */
export function keepsakes(listed: string[], noise: RegExp[]): string[] {
  return listed.filter((file) => {
    if (noise.some((n) => n.test(path.basename(file)))) return false
    return file.endsWith('/') ? !REBUILDABLE_DIR.test(file.slice(0, -1)) : !REBUILDABLE_FILE.test(file)
  })
}

export function findRepos(roots: string[], depth = 3): string[] {
  const found: string[] = []
  const visit = (dir: string, left: number): void => {
    if (exists(path.join(dir, '.git'))) return void found.push(dir)
    if (left === 0) return
    for (const child of children(dir)) {
      if (path.basename(child) !== 'node_modules' && isDir(child)) visit(child, left - 1)
    }
  }
  for (const root of roots) visit(root, depth)
  return found
}

export interface Listed {
  path: string
  branch: string | null
  locked: boolean
}

export function parseWorktreeList(output: string): Listed[] {
  return output.split('\n\n').flatMap((block, index) => {
    const lines = block.split('\n')
    const folder = lines.find((l) => l.startsWith('worktree '))?.slice(9)
    // The first entry is the main checkout, which is never offered.
    if (!folder || index === 0 || lines.some((l) => l.startsWith('prunable'))) return []
    return [{
      path: folder,
      branch: lines.find((l) => l.startsWith('branch '))?.slice('branch refs/heads/'.length) ?? null,
      locked: lines.some((l) => l.startsWith('locked')),
    }]
  })
}

/** Splits `git status -z` into files somebody made and leftovers from tools. */
export function splitChanges(status: string, noise: string[]): { changes: string[]; noise: string[] } {
  const patterns = noise.map((n) => new RegExp(n))
  const result = { changes: [] as string[], noise: [] as string[] }
  const entries = status.split('\0').filter(Boolean)
  for (let i = 0; i < entries.length; i++) {
    const entry = entries[i]!
    const file = entry.slice(3)
    // A rename or copy is followed by its old name.
    if (/^[RC]|^.[RC]/.test(entry)) i++
    const leftover = entry.startsWith('??') && patterns.some((p) => p.test(path.basename(file)))
    ;(leftover ? result.noise : result.changes).push(leftover ? file : `${entry.slice(0, 2).trim()} ${file}`)
  }
  return result
}

/** The file name in an entry of `changes`. */
export function changedFile(change: string): string {
  return change.slice(change.indexOf(' ') + 1)
}

/** Size and time of each file, so an edit after the scan is noticed even when the list is the same. */
async function stamps(cwd: string, files: string[]): Promise<unknown[]> {
  const found: unknown[] = []
  for (const file of files) {
    const stat = fs.lstatSync(path.join(cwd, file), { throwIfNoEntry: false })
    const inside = stat?.isDirectory() ? await measure(path.join(cwd, file)) : null
    found.push([file, stat?.size, stat?.mtimeMs, inside?.max, inside?.newest])
  }
  return found
}

interface PullRequest {
  number: number
  state: string
  url: string
  title: string
  headRefOid: string
  mergedAt: string | null
}

async function pullRequest(ctx: Context, cwd: string, branch: string): Promise<PullRequest | null> {
  const origin = await run('git', ['remote', 'get-url', 'origin'], { cwd })
  if (!origin.stdout.includes('github.com')) return null
  const fields = 'number,state,url,title,headRefOid,mergedAt'
  const result = await run('gh', ['pr', 'list', '--state', 'all', '--head', branch, '--limit', '5', '--json', fields], { cwd, timeout: 20_000 })
  if (result.code !== 0) {
    ctx.warn(`pull requests could not be checked for ${tilde(cwd)}`)
    return null
  }
  const found = JSON.parse(result.stdout) as PullRequest[]
  return found.find((pr) => pr.state === 'OPEN') ?? found[0] ?? null
}

async function describe(ctx: Context, repo: string, listed: Listed): Promise<Item> {
  const cwd = listed.path
  const git = (...args: string[]) => must('git', args, { cwd }).then((s) => s.trim())
  const head = await git('rev-parse', 'HEAD')
  const status = splitChanges(await must('git', ['status', '--porcelain=v1', '-z', '--untracked-files=all'], { cwd }), ctx.config.noise)
  const gitDir = path.resolve(cwd, await git('rev-parse', '--git-dir'))
  const unpushed = Number(await git('rev-list', '--count', 'HEAD', '--not', '--remotes'))
  const savedBy = await git('for-each-ref', '--count=1', '--contains', head, '--format=%(refname)')
  const noise = ctx.config.noise.map((n) => new RegExp(n))
  const ignored = keepsakes(
    (await must('git', ['ls-files', '-z', '--others', '--ignored', '--exclude-standard', '--directory'], { cwd })).split('\0').filter(Boolean),
    noise,
  )
  // Git hides edits to files flagged skip-worktree (S) or assume-unchanged (lowercase).
  const hidden = (await must('git', ['ls-files', '-v', '-z'], { cwd })).split('\0')
    .filter((line) => /^[Sa-z] /.test(line) && exists(path.join(cwd, line.slice(2))))
  const submodules = (await must('git', ['submodule', 'status'], { cwd })).split('\n').filter((line) => line && !line.startsWith('-'))
  const inProgress = ['MERGE_HEAD', 'CHERRY_PICK_HEAD', 'REVERT_HEAD', 'rebase-merge', 'rebase-apply', 'BISECT_LOG']
    .filter((name) => exists(path.join(gitDir, name)))
  const main = await run('git', ['rev-parse', '--verify', '--quiet', 'refs/remotes/origin/HEAD'], { cwd })
  const inMain = main.code === 0 && (await run('git', ['merge-base', '--is-ancestor', head, main.stdout.trim()], { cwd })).code === 0
  const pr = listed.branch ? await pullRequest(ctx, cwd, listed.branch) : null
  const merged = inMain || (pr?.state === 'MERGED' && pr.headRefOid === head)

  const history = ctx.history.of(cwd)
  const commitAt = iso(Number(await git('log', '-1', '--format=%ct')) * 1000)
  const reflog = exists(path.join(gitDir, 'logs/HEAD')) ? iso(fs.statSync(path.join(gitDir, 'logs/HEAD')).mtimeMs) : null
  const lastActivity = [
    { at: commitAt, source: 'commit' },
    ...(reflog ? [{ at: reflog, source: 'git' }] : []),
    ...history.flatMap((h) => (h.at ? [{ at: h.at, source: h.source }] : [])),
  ].reduce((a, b) => (Date.parse(b.at) > Date.parse(a.at) ? b : a))
  const idle = idleDays(lastActivity.at, ctx.now)!

  const use = ctx.usage.of(cwd)
  const judge = new Judge()
  judge.block(use.active.length, `in use by ${use.active.slice(0, 3).join(', ')}`)
  judge.block(history.some((h) => h.live), 'an agent is running in it now')
  judge.block(ctx.history.failed.length, `could not read ${ctx.history.failed.join(', ')} history, so an agent may be running in it`)
  judge.block(submodules.length, 'it has submodules, which can hold their own unsaved work')
  judge.block(hidden.length, `git is told to ignore edits to ${hidden.length} file(s): see \`git ls-files -v\``)
  judge.block(listed.locked, 'locked with `git worktree lock`')
  judge.block(inProgress.length, `unfinished git operation: ${inProgress.join(', ')}`)
  judge.block(!savedBy, 'its commits are on no branch or tag')
  judge.doubt(status.changes.length, `${status.changes.length} uncommitted file(s)`)
  judge.doubt(ignored.length, `ignored files git cannot restore: ${ignored.slice(0, 4).join(', ')}${ignored.length > 4 ? ` and ${ignored.length - 4} more` : ''}`)
  // GitHub keeps the commits of a merged pull request even after its branch is deleted.
  judge.doubt(unpushed && !merged, `${unpushed} commit(s) exist only on this Mac (the branch stays)`)
  judge.doubt(!merged, pr ? `pull request #${pr.number} is ${pr.state.toLowerCase()}${pr.state === 'MERGED' ? ', with newer commits here' : ''}` : 'no merged pull request found')
  judge.doubt(idle < ctx.config.idleDays.worktree, `last activity ${idle === 0 ? 'today' : `${idle} day(s) ago`} (${lastActivity.source})`)

  const size = await ctx.measure(cwd)
  return {
    id: itemId('worktree', cwd),
    kind: 'worktree',
    name: `${path.basename(repo)}/${listed.branch ?? path.basename(cwd)}`,
    path: cwd,
    size: { min: size.min, max: size.max },
    what: `Git worktree of ${path.basename(repo)}${pr ? `: ${pr.title}` : ''}`,
    lastActivity,
    verdict: judge.verdict,
    reasons: judge.reasons,
    recovery: listed.branch ? `The branch stays. Run \`git worktree add\` and install dependencies again.` : `Check out commit ${head.slice(0, 10)} again and install dependencies.`,
    loses: [...status.changes, ...ignored.map((f) => `ignored: ${f}`)],
    history: [...(pr ? [{ source: 'GitHub', title: `#${pr.number} ${pr.state}: ${pr.title}`, at: pr.mergedAt, ref: pr.url }] : []), ...history],
    facts: { head, branch: listed.branch, uncommitted: status.changes.length, toolLeftovers: status.noise.length, unpushed, merged, watchedBy: use.passive.join(', ') || null },
    fingerprint: hash(head, listed.branch, unpushed, await stamps(cwd, [...status.changes.map(changedFile), ...ignored]), status.changes),
    action: { type: 'worktree', path: cwd, repo },
  }
}

export async function worktrees(ctx: Context): Promise<Item[]> {
  const mains = new Set<string>()
  for (const found of findRepos(ctx.config.repoRoots)) {
    const common = await run('git', ['rev-parse', '--path-format=absolute', '--git-common-dir'], { cwd: found })
    if (common.code === 0) mains.add(common.stdout.trim())
  }
  const items: Item[] = []
  for (const common of mains) {
    const repo = path.basename(common) === '.git' ? path.dirname(common) : common
    const list = await run('git', ['worktree', 'list', '--porcelain'], { cwd: repo })
    if (list.code !== 0) {
      ctx.warn(`worktrees could not be listed for ${tilde(repo)}`)
      continue
    }
    for (const listed of parseWorktreeList(list.stdout)) {
      if (!isDir(listed.path) || !wanted(ctx, itemId('worktree', listed.path))) continue
      if (isProtected(ctx.config, listed.path)) continue
      try {
        items.push(await describe(ctx, repo, listed))
      } catch (error) {
        ctx.warn(`${tilde(listed.path)} was skipped: ${(error as Error).message}`)
      }
    }
  }
  return items
}
