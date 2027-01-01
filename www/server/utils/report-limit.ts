import { createHmac } from 'node:crypto'
import { lt, sql } from 'drizzle-orm'
import type { H3Event } from 'h3'
import { db } from '~~/server/database/client'
import { reportLimit } from '~~/server/database/schema'

/** One app sends a few in a minute at most. Several can share an address, such as in an office. */
const MOST = 300
const WINDOW_SECONDS = 600

/**
 * Counted in the database, because each instance of the server has a memory of its own. The app keeps a report that
 * got a 429 and sends it later.
 */
export async function limitReports(event: H3Event): Promise<void> {
  // Vercel sets the first one itself, so a sender cannot choose it.
  const address =
    getHeader(event, 'x-vercel-forwarded-for')?.split(',')[0]?.trim() || event.node.req.socket?.remoteAddress || 'unknown'
  const secret = process.env.BETTER_AUTH_SECRET
  if (!secret) throw new Error('BETTER_AUTH_SECRET is not set.')
  const key = createHmac('sha256', secret).update(address).digest('hex')
  const oldest = sql`now() - make_interval(secs => ${WINDOW_SECONDS})`
  const isOver = sql`${reportLimit.startedAt} < ${oldest}`
  const [row] = await db
    .insert(reportLimit)
    .values({ key })
    .onConflictDoUpdate({
      target: reportLimit.key,
      set: {
        count: sql`case when ${isOver} then 1 else ${reportLimit.count} + 1 end`,
        startedAt: sql`case when ${isOver} then now() else ${reportLimit.startedAt} end`,
      },
    })
    .returning({ count: reportLimit.count })
  if (row && row.count > MOST) {
    setResponseHeader(event, 'Retry-After', WINDOW_SECONDS)
    throw createError({ statusCode: 429, statusMessage: 'Too many reports. Try again later.' })
  }
  // A new place is the moment to forget the old ones.
  if (row?.count === 1) await db.delete(reportLimit).where(lt(reportLimit.startedAt, oldest))
}
