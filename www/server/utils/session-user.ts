import type { H3Event } from 'h3'
import { auth } from '~~/lib/auth'

/** The user of the Bearer session token of the app, when it sent one that is still good. */
export async function userIdOf(event: H3Event): Promise<string | null> {
  const header = getHeader(event, 'authorization') ?? ''
  if (!header.toLowerCase().startsWith('bearer ')) return null
  try {
    const session = await auth.api.getSession({ headers: event.headers })
    return session?.user?.id ?? null
  } catch {
    return null
  }
}
