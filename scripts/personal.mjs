// What must not be in anything that is handed out: the names of whoever builds it, and of their computer.
import { execFileSync } from 'node:child_process'
import { hostname, userInfo } from 'node:os'

export function personal() {
  const names = new Set([userInfo().username, hostname().replace(/\.local$/, '')])
  if (process.platform === 'darwin') for (const k of ['ComputerName', 'LocalHostName']) names.add(execFileSync('scutil', ['--get', k], { encoding: 'utf8' }).trim())
  // The computer's name as it is often written: straight or curly apostrophe. (A first name alone would match other people's.)
  for (const n of [...names]) names.add(n.replace(/['’]/g, (c) => (c === "'" ? '’' : "'")))
  return [...names].filter((n) => n.length >= 3)
}
