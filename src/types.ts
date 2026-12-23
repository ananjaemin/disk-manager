export type Kind = 'cache' | 'model' | 'worktree' | 'simulator' | 'runtime' | 'emulator'

/** ready: safe to offer. check: a person should read the reasons. blocked: never deleted. */
export type Verdict = 'ready' | 'check' | 'blocked'

export interface Size {
  /** Freed for certain: blocks no other file shares. Null when it could not be measured. */
  min: number | null
  /** Freed at most: what `du` reports. */
  max: number
}

export interface HistoryEntry {
  source: string
  title: string
  at: string | null
  /** Session file, thread id or URL to read for more detail. */
  ref: string
  live?: boolean
  open?: boolean
}

export type Action =
  | { type: 'remove-path'; path: string; root: string }
  | { type: 'worktree'; path: string; repo: string }
  | { type: 'simulator'; udid: string }
  | { type: 'runtime'; id: string }
  | { type: 'emulator'; path: string; ini: string }

export interface Item {
  id: string
  kind: Kind
  name: string
  path: string | null
  size: Size
  what: string
  lastActivity: { at: string; source: string } | null
  verdict: Verdict
  /** Why the verdict is not `ready`. Empty when it is. */
  reasons: string[]
  /** What it takes to get it back. */
  recovery: string
  /** Things that would be gone for good. */
  loses: string[]
  history: HistoryEntry[]
  facts: Record<string, string | number | boolean | null>
  /** Changes when the item changes, so a stale confirmation is refused. */
  fingerprint: string
  action: Action
}

export interface Plan {
  id: string
  host: string
  /** Which Mac this is, so a plan is never used on another one. */
  machine: string
  createdAt: string
  free: number
  total: number
  items: Item[]
  warnings: string[]
}
