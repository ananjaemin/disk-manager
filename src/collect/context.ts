import type { Config } from '../config.ts'
import type { History } from '../history.ts'
import type { Measurement } from '../measure.ts'
import type { Item, Kind, Verdict } from '../types.ts'
import type { References, Usage } from '../usage.ts'
import { hash, tilde } from '../util.ts'

export interface Context {
  config: Config
  usage: Usage
  history: History
  now: number
  warn(message: string): void
  measure(target: string): Promise<Measurement>
  /** When set, only these items are collected: the second look before a delete. */
  only: Set<string> | null
}

export function itemId(kind: Kind, key: string): string {
  return `${kind}-${hash(key).slice(0, 6)}`
}

export function wanted(ctx: Context, id: string): boolean {
  return !ctx.only || ctx.only.has(id)
}

/** Collects reasons and turns them into a verdict: one blocker is enough. */
export class Judge {
  readonly blockers: string[] = []
  readonly doubts: string[] = []

  block(when: unknown, reason: string): void {
    if (when) this.blockers.push(reason)
  }

  doubt(when: unknown, reason: string): void {
    if (when) this.doubts.push(reason)
  }

  references(found: References): void {
    this.doubt(found.files.length, `named in ${found.files.slice(0, 3).map(tilde).join(', ')}`)
    this.doubt(!found.complete, 'could not search every folder for scripts that use it')
  }

  get verdict(): Verdict {
    return this.blockers.length ? 'blocked' : this.doubts.length ? 'check' : 'ready'
  }

  get reasons(): string[] {
    return [...this.blockers, ...this.doubts]
  }
}

export type Collector = (ctx: Context) => Promise<Item[]>
