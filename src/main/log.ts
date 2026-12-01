import { app } from 'electron'
import { appendFileSync, mkdirSync } from 'node:fs'
import { join } from 'node:path'

/** Log file you can send when something goes wrong.
 *  Mac: ~/Library/Logs/Galaxy Player/galaxy-player.log */
export const logFile = (() => {
  const dir = app.getPath('logs')
  mkdirSync(dir, { recursive: true })
  return join(dir, 'galaxy-player.log')
})()

type Level = 'info' | 'warn' | 'error'

function write(level: Level, message: string, detail?: unknown): void {
  const extra = detail === undefined ? '' : ' ' + (detail instanceof Error ? detail.stack ?? detail.message : JSON.stringify(detail))
  const line = `${new Date().toISOString()} ${level.toUpperCase().padEnd(5)} ${message}${extra}\n`
  try {
    appendFileSync(logFile, line)
  } catch {
    // Logging must never crash the app.
  }
  if (level === 'error') console.error(line.trimEnd())
  else console.log(line.trimEnd())
}

export const log = {
  info: (m: string, d?: unknown) => write('info', m, d),
  warn: (m: string, d?: unknown) => write('warn', m, d),
  error: (m: string, d?: unknown) => write('error', m, d)
}
