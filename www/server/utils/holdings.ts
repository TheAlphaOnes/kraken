import type { H3Event } from 'h3'
import { and, count, desc, eq, gte, max, min, sql } from 'drizzle-orm'
import { auth } from '~~/lib/auth'
import { account, deviceCode, session, user } from '~~/server/database/auth-schema'
import { db } from '~~/server/database/client'
import { crashReport, performanceReport, usageEvent } from '~~/server/database/schema'

/** All that the server holds about one person. A new table with a user in it belongs here too, or the page lies. */

const KINDS = { usage: usageEvent, performance: performanceReport, crash: crashReport } as const
type Kind = keyof typeof KINDS
const NAMES = Object.keys(KINDS) as Kind[]

/** Who asks. Everything here is only ever about them. */
export async function whoAsks(event: H3Event) {
  const found = await auth.api.getSession({ headers: event.headers })
  if (!found) throw createError({ statusCode: 401, statusMessage: 'Sign in to see your data.' })
  return found
}

type Found = Awaited<ReturnType<typeof whoAsks>>

/** The account. A secret, such as a token, is only named and never shown, because whoever has it is the user. */
export async function accountOf({ user, session: current }: Found) {
  const [sessions, logins, codes] = await Promise.all([
    db
      .select({
        id: session.id,
        createdAt: session.createdAt,
        expiresAt: session.expiresAt,
        ipAddress: session.ipAddress,
        userAgent: session.userAgent,
      })
      .from(session)
      .where(eq(session.userId, user.id))
      .orderBy(desc(session.createdAt)),
    db.select().from(account).where(eq(account.userId, user.id)),
    db.select({ count: count() }).from(deviceCode).where(eq(deviceCode.userId, user.id)),
  ])
  return {
    user: {
      id: user.id,
      name: user.name,
      email: user.email,
      emailVerified: user.emailVerified,
      image: user.image ?? null,
      createdAt: user.createdAt,
    },
    sessions: sessions.map((one) => ({ ...one, isThis: one.id === current.id })),
    logins: logins.map((one) => ({
      provider: one.providerId,
      accountId: one.accountId,
      scope: one.scope,
      createdAt: one.createdAt,
      tokens: [one.accessToken && 'access', one.refreshToken && 'refresh', one.idToken && 'identity'].filter(
        (token): token is string => Boolean(token),
      ),
    })),
    approvalCodes: codes[0]?.count ?? 0,
  }
}

/** Deletes all of it, or nothing. The sessions and the Google login go with the user. */
export async function forget(userId: string) {
  await db.transaction(async (all) => {
    for (const table of Object.values(KINDS)) await all.delete(table).where(eq(table.userId, userId))
    await all.delete(deviceCode).where(eq(deviceCode.userId, userId))
    await all.delete(user).where(eq(user.id, userId))
  })
}

/** The reports of each kind, the newest first. Without the id of the user, which stands above them. */
export async function reportsOf(userId: string, most?: number) {
  const rows = async (kind: Kind) => {
    const table = KINDS[kind]
    const all = db.select().from(table).where(eq(table.userId, userId)).orderBy(desc(table.createdAt)).$dynamic()
    return (await (most ? all.limit(most) : all)).map(({ userId: _, ...row }) => row)
  }
  const [usage, performance, crash] = await Promise.all(NAMES.map(rows))
  return { usage, performance, crash } as {
    usage: Omit<typeof usageEvent.$inferSelect, 'userId'>[]
    performance: Omit<typeof performanceReport.$inferSelect, 'userId'>[]
    crash: Omit<typeof crashReport.$inferSelect, 'userId'>[]
  }
}

/** How many reports there are of each kind, on each day since `since`, and from which computers. */
export async function countsOf(userId: string, since: Date, zone: string) {
  const found = await Promise.all(
    NAMES.map(async (kind) => {
      const table = KINDS[kind]
      const day = sql<string>`to_char(${table.createdAt} at time zone 'UTC' at time zone ${zone}, 'YYYY-MM-DD')`
      const [days, devices] = await Promise.all([
        db
          .select({ day, count: count() })
          .from(table)
          .where(and(eq(table.userId, userId), gte(table.createdAt, since)))
          .groupBy(sql`1`),
        db
          .select({
            deviceId: table.deviceId,
            platform: max(table.platform),
            count: count(),
            first: min(table.createdAt),
            last: max(table.createdAt),
          })
          .from(table)
          .where(eq(table.userId, userId))
          .groupBy(table.deviceId),
      ])
      return { kind, days, devices }
    }),
  )
  const devices = new Map<string, { id: string; platform: string; count: number; first: Date; last: Date }>()
  for (const one of found.flatMap(({ devices }) => devices)) {
    const first = one.first ?? new Date()
    const last = one.last ?? first
    const known = devices.get(one.deviceId)
    if (!known)
      devices.set(one.deviceId, { id: one.deviceId, platform: one.platform ?? '', count: one.count, first, last })
    else {
      known.count += one.count
      if (first < known.first) known.first = first
      if (last > known.last) known.last = last
    }
  }
  return {
    days: Object.fromEntries(
      found.map(({ kind, days }) => [kind, Object.fromEntries(days.map(({ day, count }) => [day, count]))]),
    ) as Record<Kind, Record<string, number>>,
    totals: Object.fromEntries(
      found.map(({ kind, devices }) => [kind, devices.reduce((sum, one) => sum + one.count, 0)]),
    ) as Record<Kind, number>,
    devices: [...devices.values()].sort((a, b) => b.last.getTime() - a.last.getTime()),
  }
}
