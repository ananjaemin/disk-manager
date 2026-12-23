import fs from 'node:fs'
import path from 'node:path'
import { STATE_DIR } from './config.ts'
import type { Plan } from './types.ts'
import { children, exists } from './util.ts'

const PLANS = path.join(STATE_DIR, 'plans')
const LOG = path.join(STATE_DIR, 'log.jsonl')
const SAMPLES = path.join(STATE_DIR, 'free.jsonl')
export const BACKUPS = path.join(STATE_DIR, 'backups')
const KEEP_PLANS = 30

function append(file: string, record: object): void {
  fs.mkdirSync(STATE_DIR, { recursive: true, mode: 0o700 })
  fs.appendFileSync(file, JSON.stringify(record) + '\n', { mode: 0o600 })
}

function lines<T>(file: string): T[] {
  if (!exists(file)) return []
  return fs.readFileSync(file, 'utf8').split('\n').filter(Boolean).flatMap((line) => {
    try {
      return [JSON.parse(line) as T]
    } catch {
      return [] // A crash can leave a half-written last line.
    }
  })
}

export function savePlan(plan: Plan): void {
  fs.mkdirSync(PLANS, { recursive: true, mode: 0o700 })
  fs.writeFileSync(path.join(PLANS, `${plan.id}.json`), JSON.stringify(plan, null, 1), { mode: 0o600 })
  for (const old of planFiles().slice(0, -KEEP_PLANS)) fs.rmSync(old)
}

function planFiles(): string[] {
  return children(PLANS).filter((f) => f.endsWith('.json')).sort()
}

/** `latest` or a plan id. */
export function loadPlan(id: string): Plan {
  const file = id === 'latest' ? planFiles().at(-1) : planFiles().find((f) => path.basename(f, '.json') === id)
  if (!file) throw new Error(id === 'latest' ? 'nothing scanned yet: run `disk-manager scan`' : `no plan ${id}`)
  return JSON.parse(fs.readFileSync(file, 'utf8')) as Plan
}

export interface LogEntry {
  at: string
  event: 'start' | 'deleted' | 'failed'
  plan: string
  item: Plan['items'][number]
  freed?: number
  backup?: string | null
  error?: string
}

export const log = (entry: LogEntry): void => append(LOG, entry)
export const readLog = (): LogEntry[] => lines<LogEntry>(LOG)

export interface Sample {
  at: string
  free: number
}

export const saveSample = (sample: Sample): void => append(SAMPLES, sample)
export const readSamples = (): Sample[] => lines<Sample>(SAMPLES)
