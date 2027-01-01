import { auth } from '~~/lib/auth'

/** Every route of Better Auth, under /api/auth. */
export default defineEventHandler((event) => auth.handler(toWebRequest(event)))
