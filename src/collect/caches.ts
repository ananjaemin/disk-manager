import fs from 'node:fs'
import path from 'node:path'
import type { Item, Kind } from '../types.ts'
import { isProtected } from '../config.ts'
import { children, DAY, exists, hash, HOME, idleDays, isDir, must, run, tilde } from '../util.ts'
import { type Context, itemId, Judge, wanted } from './context.ts'

interface Source {
  root: string
  /** Offer each child on its own instead of the whole folder. */
  each?: boolean
  match?: RegExp
  what: string
  recovery: string
  kind?: Kind
}

const DOWNLOAD = 'Downloaded again when a tool needs it.'

function sources(userTemp: string): Source[] {
  const caches = path.join(HOME, 'Library/Caches')
  return [
    { root: path.join(HOME, '.gradle/caches'), what: 'Gradle dependency and build cache', recovery: 'Downloaded and rebuilt. The next Android build is slow once.' },
    { root: path.join(HOME, 'Library/Developer/Xcode/DerivedData'), each: true, what: 'Xcode build output', recovery: 'Rebuilt. The next Xcode build is slow once.' },
    { root: path.join(HOME, 'Library/Developer/Xcode/iOS DeviceSupport'), each: true, what: 'Debug symbols from a connected iPhone', recovery: 'Copied again when that iPhone is connected.' },
    { root: path.join(caches, 'CocoaPods'), what: 'CocoaPods downloads', recovery: DOWNLOAD },
    { root: path.join(caches, 'org.swift.swiftpm'), what: 'Swift package downloads', recovery: DOWNLOAD },
    { root: path.join(caches, 'Homebrew'), what: 'Homebrew downloads', recovery: DOWNLOAD },
    { root: path.join(HOME, '.npm/_cacache'), what: 'npm downloads', recovery: DOWNLOAD },
    { root: path.join(HOME, 'Library/pnpm/store'), what: 'pnpm package store', recovery: 'Downloaded again. Installed projects keep working.' },
    { root: path.join(caches, 'Yarn'), what: 'Yarn downloads', recovery: DOWNLOAD },
    { root: path.join(HOME, '.bun/install/cache'), what: 'Bun downloads', recovery: DOWNLOAD },
    { root: path.join(HOME, '.cache/uv'), what: 'uv package downloads', recovery: DOWNLOAD },
    { root: path.join(caches, 'pip'), what: 'pip downloads', recovery: DOWNLOAD },
    { root: path.join(caches, 'go-build'), what: 'Go build cache', recovery: 'Rebuilt by the next Go build.' },
    { root: path.join(HOME, '.cargo/registry'), what: 'Cargo downloads', recovery: DOWNLOAD },
    { root: path.join(caches, 'ms-playwright'), each: true, what: 'Playwright browser', recovery: 'Run `playwright install` again.' },
    { root: path.join(caches, 'Cypress'), what: 'Cypress browsers', recovery: 'Run `cypress install` again.' },
    { root: path.join(HOME, '.cache/huggingface/hub'), each: true, match: /^(models|datasets)--/, kind: 'model', what: 'Hugging Face model or dataset', recovery: 'Downloaded again, if it is still published and you have access.' },
    ...children(path.join(path.dirname(userTemp), 'X')).filter((f) => f.endsWith('.code_sign_clone')).map((root) => ({
      root, each: true, what: 'Leftover copy of an app that updated itself', recovery: 'Not needed. The app makes a new one.',
    })),
  ]
}

async function detail(source: Source, target: string): Promise<string> {
  if (!source.root.endsWith('DerivedData')) return source.each ? `${source.what}: ${path.basename(target)}` : source.what
  const info = path.join(target, 'info.plist')
  if (!exists(info)) return `${source.what}: ${path.basename(target)}`
  const workspace = await run('plutil', ['-extract', 'WorkspacePath', 'raw', info])
  if (workspace.code !== 0) return `${source.what}: ${path.basename(target)}`
  const project = workspace.stdout.trim()
  return `${source.what} for ${tilde(project)}${exists(project) ? '' : ' (that project is gone)'}`
}

export async function caches(ctx: Context): Promise<Item[]> {
  const userTemp = fs.realpathSync((await must('getconf', ['DARWIN_USER_TEMP_DIR'])).trim())
  const items: Item[] = []
  for (const source of sources(userTemp)) {
    const targets = (source.each ? children(source.root) : [source.root])
      .filter((t) => isDir(t) && (!source.match || source.match.test(path.basename(t))))
    for (const target of targets) {
      const kind = source.kind ?? 'cache'
      const id = itemId(kind, target)
      if (!wanted(ctx, id) || isProtected(ctx.config, target)) continue
      const size = await ctx.measure(target)
      if (size.max < 200 * 2 ** 20 && !ctx.only) continue
      const use = ctx.usage.of(target)
      const judge = new Judge()
      judge.block(use.active.length, `in use by ${use.active.slice(0, 3).join(', ')}`)
      judge.doubt(size.newest && ctx.now - Date.parse(size.newest) < DAY, 'used in the last 24 hours')
      judge.doubt(!size.newest, 'could not tell when it was last used')
      judge.doubt(kind === 'model', 'large download that may be hard to get again')
      judge.doubt(size.unreadable, `${size.unreadable} entries could not be read`)
      if (kind === 'model') judge.references(await ctx.usage.references(path.basename(target).replace(/^(models|datasets)--/, '').replace('--', '/')))
      items.push({
        id, kind,
        name: path.basename(target),
        path: target,
        size: { min: size.min, max: size.max },
        what: await detail(source, target),
        lastActivity: size.newest ? { at: size.newest, source: 'newest file' } : null,
        verdict: judge.verdict,
        reasons: judge.reasons,
        recovery: source.recovery,
        loses: [],
        history: [],
        facts: { idleDays: idleDays(size.newest, ctx.now), watchedBy: use.passive.join(', ') || null },
        // Caches change all the time and nothing in them is lost, so the path is enough.
        fingerprint: hash(target),
        action: { type: 'remove-path', path: target, root: source.each ? source.root : path.dirname(source.root) },
      })
    }
  }
  return items
}
