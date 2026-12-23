import os from 'node:os'
import type { Config } from './config.ts'
import { readHistory } from './history.ts'
import { measure } from './measure.ts'
import type { Item, Kind, Plan } from './types.ts'
import { readUsage } from './usage.ts'
import { diskSpace, hash, iso, must } from './util.ts'
import { caches } from './collect/caches.ts'
import type { Collector, Context } from './collect/context.ts'
import { emulators, runtimes, simulators } from './collect/devices.ts'
import { worktrees } from './collect/worktrees.ts'

const COLLECTORS: { name: string; kinds: Kind[]; collect: Collector }[] = [
  { name: 'caches', kinds: ['cache', 'model'], collect: caches },
  { name: 'simulators', kinds: ['simulator'], collect: simulators },
  { name: 'simulator runtimes', kinds: ['runtime'], collect: runtimes },
  { name: 'emulators', kinds: ['emulator'], collect: emulators },
  { name: 'worktrees', kinds: ['worktree'], collect: worktrees },
]
export const KINDS = COLLECTORS.flatMap((c) => c.kinds)

export async function machine(): Promise<string> {
  const id = /"IOPlatformUUID" = "([^"]+)"/.exec(await must('ioreg', ['-rd1', '-c', 'IOPlatformExpertDevice']))?.[1]
  if (!id) throw new Error('cannot identify this Mac')
  return hash(id)
}

const SKIP_SIZE = async () => ({ min: null, max: 0, newest: null, unreadable: 0 })

async function context(config: Config, warn: Context['warn'], only: Item | null): Promise<Context> {
  // A cache shows it is in use by its newest file, so it is measured again. Other kinds have better signs.
  const sized = !only || only.kind === 'cache' || only.kind === 'model'
  return {
    config, usage: await readUsage(config), history: readHistory(warn), now: Date.now(), warn,
    only: only && new Set([only.id]), measure: sized ? measure : SKIP_SIZE,
  }
}

export async function scan(config: Config, kinds: Kind[], progress: (message: string) => void): Promise<Plan> {
  const warnings: string[] = []
  const ctx = await context(config, (m) => warnings.push(m), null)
  const items: Item[] = []
  for (const { name, kinds: own, collect } of COLLECTORS) {
    if (!own.some((k) => kinds.includes(k))) continue
    progress(name)
    try {
      items.push(...(await collect(ctx)).filter((i) => kinds.includes(i.kind)))
    } catch (error) {
      warnings.push(`${name} could not be checked: ${(error as Error).message}`)
    }
  }
  const now = new Date()
  return {
    id: now.toISOString().slice(0, 19).replace(/[-:]/g, '').replace('T', '-'),
    host: os.hostname().replace(/\.local$/, ''),
    machine: await machine(),
    createdAt: iso(now.getTime()),
    ...diskSpace(),
    items: items.sort((a, b) => (b.size.min ?? b.size.max) - (a.size.min ?? a.size.max)),
    warnings,
  }
}

/** Looks at one item again with fresh process and file information. */
export async function recheck(config: Config, item: Item): Promise<{ item: Item | null; warnings: string[] }> {
  const warnings: string[] = []
  const ctx = await context(config, (m) => warnings.push(m), item)
  const collector = COLLECTORS.find((c) => c.kinds.includes(item.kind))!
  return { item: (await collector.collect(ctx)).find((i) => i.id === item.id) ?? null, warnings }
}
