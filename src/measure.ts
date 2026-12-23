import fs from 'node:fs'
import path from 'node:path'
import type { Size } from './types.ts'
import { exists, hash, HOME, iso, run } from './util.ts'

const SOURCE = path.join(import.meta.dirname, '../native/measure.c')
const CACHE = path.join(HOME, 'Library/Caches/disk-manager')

export interface Measurement extends Size {
  newest: string | null
  unreadable: number
}

let helper: Promise<string | null> | undefined

async function build(): Promise<string | null> {
  const binary = path.join(CACHE, `measure-${hash(fs.readFileSync(SOURCE, 'utf8'))}`)
  if (exists(binary)) return binary
  fs.mkdirSync(CACHE, { recursive: true })
  const temporary = `${binary}.${process.pid}`
  for (const [cmd, ...args] of [['xcrun', '--sdk', 'macosx', 'clang'], ['cc']] as [string, ...string[]][]) {
    const result = await run(cmd, [...args, '-O2', '-o', temporary, SOURCE])
    if (result.code === 0) {
      fs.renameSync(temporary, binary)
      return binary
    }
  }
  return null
}

/** Without a C compiler this falls back to `du`, which cannot tell shared blocks apart. */
export async function measure(target: string): Promise<Measurement> {
  const tool = await (helper ??= build())
  if (tool) {
    const { code, stdout } = await run('nice', ['-n', '10', tool, target], { timeout: 20 * 60_000 })
    const [min, max, newest, unreadable] = stdout.split('\t').map(Number)
    if (code === 0 && min !== undefined && max !== undefined) {
      return { min, max, newest: newest ? iso(newest * 1000) : null, unreadable: unreadable ?? 0 }
    }
  }
  const { stdout } = await run('nice', ['-n', '10', 'du', '-skx', target], { timeout: 20 * 60_000 })
  return { min: null, max: (Number.parseInt(stdout, 10) || 0) * 1024, newest: null, unreadable: 0 }
}
