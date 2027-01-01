import { appendFile, mkdir, readFile } from 'node:fs/promises'
import { dirname } from 'node:path'
import type { Person } from './google-claims'

/** Who said hello, with the moment they did. One JSON line each in the file. */
export interface Signup extends Person {
  at: string
}

let known: Set<string> | null = null
let knownFile = ''
let queue: Promise<void> = Promise.resolve()

async function readKnown(file: string): Promise<Set<string>> {
  if (known && knownFile === file) return known
  const emails = new Set<string>()
  try {
    const text = await readFile(file, 'utf8')
    for (const line of text.split('\n')) {
      if (!line.trim()) continue
      try {
        const who = JSON.parse(line) as { email?: unknown }
        if (typeof who.email === 'string') emails.add(who.email.toLowerCase())
      } catch {
        // One damaged line is skipped; the rest of the file still counts.
      }
    }
  } catch (error) {
    if ((error as NodeJS.ErrnoException).code !== 'ENOENT') throw error
  }
  known = emails
  knownFile = file
  return emails
}

async function add(file: string, signup: Signup): Promise<void> {
  const emails = await readKnown(file)
  const email = signup.email.toLowerCase()
  if (emails.has(email)) return
  await mkdir(dirname(file), { recursive: true })
  await appendFile(file, `${JSON.stringify({ name: signup.name, email: signup.email, at: signup.at })}\n`, 'utf8')
  emails.add(email)
}

/** Keeps a person once, also when two sign-ins of the same email arrive together. */
export function keepSignup(file: string, signup: Signup): Promise<void> {
  const job = queue.then(() => add(file, signup))
  queue = job.catch(() => {})
  return job
}
