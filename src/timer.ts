import fs from 'node:fs'
import path from 'node:path'
import { exists, HOME, must, run, tilde } from './util.ts'

const LABEL = 'disk-manager.sample'
const PLIST = path.join(HOME, 'Library/LaunchAgents', `${LABEL}.plist`)

const xml = (s: string) => s.replaceAll('&', '&amp;').replaceAll('<', '&lt;').replaceAll('>', '&gt;')

/** Only free space is recorded in the background: a launch agent may not read folders like Documents. */
export async function setTimer(on: boolean): Promise<string> {
  const domain = `gui/${process.getuid!()}`
  if (exists(PLIST)) await run('launchctl', ['bootout', `${domain}/${LABEL}`])
  if (!on) {
    fs.rmSync(PLIST, { force: true })
    return 'Timer is off.'
  }
  const program = [process.execPath, path.join(import.meta.dirname, 'cli.ts'), 'sample']
  fs.mkdirSync(path.dirname(PLIST), { recursive: true })
  fs.writeFileSync(PLIST, `<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
	<key>Label</key><string>${LABEL}</string>
	<key>ProgramArguments</key><array>${program.map((p) => `<string>${xml(p)}</string>`).join('')}</array>
	<key>StartInterval</key><integer>3600</integer>
	<key>RunAtLoad</key><true/>
	<key>ProcessType</key><string>Background</string>
</dict>
</plist>
`)
  await must('launchctl', ['bootstrap', domain, PLIST])
  return `Timer is on: ${tilde(PLIST)}`
}
