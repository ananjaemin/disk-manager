import { execFile } from 'node:child_process'
import { createHash } from 'node:crypto'
import fs from 'node:fs'
import os from 'node:os'
import path from 'node:path'

export const HOME = os.homedir()
export const DAY = 86_400_000

export interface RunResult {
  code: number | null
  stdout: string
  stderr: string
}

/** English messages, but UTF-8: under `C`, lsof and ps escape names like `새 폴더`. */
export function run(cmd: string, args: string[], opts: { cwd?: string; timeout?: number } = {}): Promise<RunResult> {
  return new Promise((resolve) => {
    execFile(
      cmd,
      args,
      { cwd: opts.cwd, timeout: opts.timeout ?? 60_000, maxBuffer: 256 * 1024 * 1024, env: { ...process.env, LC_ALL: 'en_US.UTF-8', GIT_OPTIONAL_LOCKS: '0' } },
      (error, stdout, stderr) => {
        const code = error ? (typeof error.code === 'number' ? error.code : null) : 0
        resolve({ code, stdout, stderr: stderr || (code === null ? String(error?.message) : '') })
      },
    )
  })
}

/** Like run, but a failure throws: use where a wrong answer could lead to a deletion. */
export async function must(cmd: string, args: string[], opts: { cwd?: string; timeout?: number } = {}): Promise<string> {
  const result = await run(cmd, args, opts)
  if (result.code !== 0) throw new Error(`${cmd} ${args[0] ?? ''} failed: ${result.stderr.trim().split('\n')[0] || `exit ${result.code}`}`)
  return result.stdout
}

export function expand(p: string): string {
  return p === '~' || p.startsWith('~/') ? path.join(HOME, p.slice(1)) : p
}

export function tilde(p: string): string {
  return p === HOME || p.startsWith(HOME + '/') ? '~' + p.slice(HOME.length) : p
}

export function isInside(child: string, parent: string): boolean {
  return child === parent || child.startsWith(parent.endsWith('/') ? parent : parent + '/')
}

/** One spelling for a path: tools disagree on how to store accented and Korean letters. */
export function same(p: string): string {
  return p.normalize('NFC')
}

export function hash(...parts: unknown[]): string {
  return createHash('sha256').update(JSON.stringify(parts)).digest('hex').slice(0, 12)
}

export function exists(p: string): boolean {
  return fs.lstatSync(p, { throwIfNoEntry: false }) !== undefined
}

export function children(dir: string): string[] {
  try {
    return fs.readdirSync(dir).map((name) => path.join(dir, name))
  } catch {
    return []
  }
}

export function isDir(p: string): boolean {
  return fs.lstatSync(p, { throwIfNoEntry: false })?.isDirectory() ?? false
}

export function iso(ms: number): string {
  return new Date(ms).toISOString()
}

export function idleDays(at: string | null | undefined, now = Date.now()): number | null {
  return at ? Math.max(0, Math.floor((now - Date.parse(at)) / DAY)) : null
}

export function gib(bytes: number): string {
  const g = bytes / 2 ** 30
  return g >= 10 ? `${g.toFixed(0)}G` : g >= 0.95 ? `${g.toFixed(1)}G` : `${Math.round(bytes / 2 ** 20)}M`
}

export function diskSpace(at = HOME): { free: number; total: number } {
  const s = fs.statfsSync(at)
  return { free: s.bavail * s.bsize, total: s.blocks * s.bsize }
}
