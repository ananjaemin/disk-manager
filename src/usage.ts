import fs from 'node:fs'
import path from 'node:path'
import type { Config } from './config.ts'
import { children, exists, HOME, isInside, run, same } from './util.ts'

/** Programs that keep folders open just to watch or index them. */
const PASSIVE = /^(watchman|fseventsd|mds|mds_stores|mdworker|mdworker_shared|Finder|QuickLookUIService)$/

/** Shells only carry another program's name in their arguments. */
const SHELL = /^-?(sh|bash|zsh|fish|ssh|grep|pgrep)$/

export interface Use {
  /** Programs working in the folder. Any of these blocks a delete. */
  active: string[]
  /** Watchers and indexers, which do not. */
  passive: string[]
}

export interface Usage {
  of(target: string): Use
  /** Automated tests running now, by command. */
  busy: string[]
  /** Files that name one of `tokens`, such as launch agents and bot settings. */
  references(...tokens: string[]): Promise<References>
}

export interface References {
  files: string[]
  /** False when some folder could not be searched. */
  complete: boolean
}

interface Process {
  pid: number
  ppid: number
  command: string
}

export function parseLsof(output: string): Map<number, { name: string; files: Set<string> }> {
  const found = new Map<number, { name: string; files: Set<string> }>()
  let current: { name: string; files: Set<string> } | undefined
  for (const line of output.split('\n')) {
    const value = line.slice(1)
    if (line[0] === 'p') found.set(Number(value), (current = { name: '', files: new Set() }))
    else if (line[0] === 'c' && current) current.name = value
    else if (line[0] === 'n' && value.startsWith('/')) current?.files.add(value)
  }
  return found
}

/** This process and everything above it: the shell or agent that asked must not count as a user. */
function ownFamily(processes: Process[]): Set<number> {
  const parents = new Map(processes.map((p) => [p.pid, p.ppid]))
  const own = new Set<number>()
  for (let pid: number | undefined = process.pid; pid && pid > 1 && !own.has(pid); pid = parents.get(pid)) own.add(pid)
  return own
}

export async function readUsage(config: Config): Promise<Usage> {
  const [ps, lsof] = await Promise.all([
    run('ps', ['-axww', '-o', 'pid=,ppid=,command=']),
    run('lsof', ['-nP', '-w', '-Fpcn'], { timeout: 180_000 }),
  ])
  // Partial output from a killed command would hide users of a file.
  if (ps.code !== 0 || lsof.code === null) throw new Error(`cannot tell which files are in use (lsof exit ${lsof.code}, ps exit ${ps.code})`)
  const processes: Process[] = same(ps.stdout).split('\n').flatMap((line) => {
    const m = /^\s*(\d+)\s+(\d+)\s+(.*)$/.exec(line)
    return m ? [{ pid: Number(m[1]), ppid: Number(m[2]), command: m[3]! }] : []
  })
  const open = parseLsof(same(lsof.stdout))
  // lsof exits 1 for harmless warnings, so prove it worked by finding ourselves in its output.
  if (!open.has(process.pid) || !processes.some((p) => p.pid === process.pid)) {
    throw new Error(`cannot tell which files are in use (lsof exit ${lsof.code}, ps exit ${ps.code})`)
  }
  const own = ownFamily(processes)

  return {
    of(folder) {
      // lsof reports real paths, so a symlinked parent would hide every user.
      const target = same(fs.realpathSync.native(folder))
      const active = new Set<string>()
      const passive = new Set<string>()
      for (const [pid, { name, files }] of open) {
        if (pid === process.pid) continue
        for (const file of files) {
          if (!isInside(file, target)) continue
          ;(PASSIVE.test(name) ? passive : active).add(`${name} (${pid})`)
          break
        }
      }
      for (const { pid, command } of processes) {
        if (own.has(pid) || !(mentions(command, target) || mentions(command, same(folder)))) continue
        const name = path.basename(command.split(' ')[0]!)
        ;(PASSIVE.test(name) ? passive : active).add(`${name} (${pid})`)
      }
      return { active: [...active], passive: [...passive] }
    },
    busy: processes
      .filter((p) => !own.has(p.pid) && !SHELL.test(path.basename(p.command.split(' ')[0]!)) && config.busyCommands.some((needle) => p.command.includes(needle)))
      .map((p) => `${path.basename(p.command.split(' ')[0]!)} (${p.pid})`),
    async references(...tokens) {
      const own = path.join(HOME, 'Library/LaunchAgents')
      let complete = true
      const files = [own, '/Library/LaunchAgents', '/Library/LaunchDaemons'].flatMap(children).filter((file) => {
        try {
          const text = fs.readFileSync(file, 'utf8')
          return tokens.some((token) => mentions(text, token))
        } catch {
          // Some system-wide files are readable only by root.
          if (isInside(file, own)) complete = false
          return false
        }
      })
      if (config.referenceRoots.length) {
        const types = ['json', 'yml', 'yaml', 'toml', 'plist', 'sh', 'py', 'js', 'mjs', 'ts'].map((ext) => `--include=*.${ext}`)
        const skip = ['node_modules', 'site-packages', '.venv', '.git', 'runs', 'sessions'].map((dir) => `--exclude-dir=${dir}`)
        const grep = await run('/usr/bin/grep', ['-rIlF', ...types, ...skip, ...tokens.flatMap((t) => ['-e', t]), ...config.referenceRoots], { timeout: 120_000 })
        // 0 is a match and 1 is none. With --include, macOS grep also says 1 for a folder that is missing.
        if ((grep.code !== 0 && grep.code !== 1) || !config.referenceRoots.every(exists)) complete = false
        files.push(...grep.stdout.split('\n').filter(Boolean))
      }
      return { files, complete }
    },
  }
}

/** True when `text` names `token` itself, not a longer name that starts the same way. */
export function mentions(text: string, token: string): boolean {
  for (let at = text.indexOf(token); at !== -1; at = text.indexOf(token, at + 1)) {
    const next = text[at + token.length]
    if (next === undefined || !/[\w.-]/.test(next)) return true
  }
  return false
}
