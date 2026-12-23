import fs from 'node:fs'
import path from 'node:path'
import { DatabaseSync } from 'node:sqlite'
import type { HistoryEntry } from './types.ts'
import { children, exists, HOME, isInside, iso } from './util.ts'

/** Finds the agent threads and sessions that worked in a folder. Titles only: no conversation is read. */
export interface History {
  of(folder: string): HistoryEntry[]
  /** Sources that could not be read, so "no agent is running" is not proven. */
  failed: string[]
}

interface Located extends HistoryEntry {
  cwd: string
}

const T3_DB = path.join(HOME, '.t3/userdata/statev2.sqlite')

export function t3Threads(file = T3_DB): Located[] {
  if (!exists(file)) return []
  const db = new DatabaseSync(file, { readOnly: true })
  try {
    const rows = db
      .prepare(
        `select t.thread_id as id, t.title as title, t.updated_at as at, t.archived_at as archived,
                json_extract(t.payload_json, '$.worktreePath') as cwd,
                json_extract(t.payload_json, '$.settledAt') as settled,
                exists (select 1 from orchestration_v2_projection_runs r
                        where r.thread_id = t.thread_id and r.status in ('running', 'queued')) as live
         from orchestration_v2_projection_threads t
         where t.deleted_at is null and json_extract(t.payload_json, '$.worktreePath') is not null`,
      )
      .all() as { id: string; title: string; at: string; archived: string | null; cwd: string; settled: string | null; live: number }[]
    return rows.map((r) => ({
      source: 'T3 Code', title: r.title, at: r.at, ref: r.id, cwd: r.cwd,
      live: r.live === 1, open: !r.settled && !r.archived,
    }))
  } finally {
    db.close()
  }
}

/** Claude Code names each project folder after the working directory, with other characters as dashes. */
export function claudeSessions(folder: string, root = path.join(HOME, '.claude/projects')): HistoryEntry[] {
  const files = children(path.join(root, folder.replace(/[^A-Za-z0-9]/g, '-'))).filter((f) => f.endsWith('.jsonl'))
  return newest(files.map((file) => ({ file, mtime: fs.statSync(file).mtimeMs })), 'Claude Code')
}

function codexSessions(root = path.join(HOME, '.codex/sessions')): { cwd: string; file: string; mtime: number }[] {
  if (!exists(root)) return []
  return fs.readdirSync(root, { recursive: true, encoding: 'utf8' }).filter((f) => f.endsWith('.jsonl')).flatMap((name) => {
    const file = path.join(root, name)
    const fd = fs.openSync(file, 'r')
    try {
      const head = Buffer.alloc(2048)
      const text = head.toString('utf8', 0, fs.readSync(fd, head))
      const cwd = /"cwd":("(?:[^"\\]|\\.)*")/.exec(text)?.[1]
      return cwd ? [{ cwd: JSON.parse(cwd) as string, file, mtime: fs.fstatSync(fd).mtimeMs }] : []
    } finally {
      fs.closeSync(fd)
    }
  })
}

function newest(found: { file: string; mtime: number }[], source: string): HistoryEntry[] {
  if (!found.length) return []
  const last = found.reduce((a, b) => (b.mtime > a.mtime ? b : a))
  return [{ source, title: found.length === 1 ? '1 session' : `${found.length} sessions`, at: iso(last.mtime), ref: last.file }]
}

export function readHistory(warn: (message: string) => void): History {
  const failed: string[] = []
  const attempt = <T>(name: string, read: () => T[]): T[] => {
    try {
      return read()
    } catch (error) {
      if (!failed.includes(name)) failed.push(name)
      warn(`${name} history could not be read: ${(error as Error).message}`)
      return []
    }
  }
  const threads = attempt('T3 Code', t3Threads)
  const codex = attempt('Codex', codexSessions)
  return {
    failed,
    of(folder) {
      const own = threads.filter((t) => isInside(t.cwd, folder)).map(({ cwd: _cwd, ...entry }) => entry)
      return [
        ...own,
        ...attempt('Claude Code', () => claudeSessions(folder)),
        ...newest(codex.filter((s) => isInside(s.cwd, folder)), 'Codex'),
      ].sort((a, b) => (b.at ?? '').localeCompare(a.at ?? ''))
    },
  }
}
