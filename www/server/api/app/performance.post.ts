import { randomUUID } from 'node:crypto'
import { db } from '~~/server/database/client'
import { performanceReport } from '~~/server/database/schema'
import { bounded, deviceOf, readReportBody } from '../../utils/report-fields'
import { userIdOf } from '../../utils/session-user'

/** How the app used memory and processor in a stretch of time, and whether its window froze. */
export default defineEventHandler(async (event) => {
  const body = await readReportBody(event)
  const device = deviceOf(body)
  const userId = await userIdOf(event)
  await db.insert(performanceReport).values({
    id: randomUUID(),
    userId,
    ...device,
    memoryMb: bounded(body.memoryMb, 0, 1_000_000, false),
    peakMemoryMb: bounded(body.peakMemoryMb, 0, 1_000_000, false),
    cpuPercent: bounded(body.cpuPercent, 0, 10_000, false),
    freezes: bounded(body.freezes, 0, 1_000_000, true) ?? 0,
    longestFreezeMs: bounded(body.longestFreezeMs, 0, 3_600_000, true) ?? 0,
    agents: bounded(body.agents, 0, 10_000, true) ?? 0,
    startMs: bounded(body.startMs, 0, 3_600_000, true),
    minutes: bounded(body.minutes, 0, 10_000, true),
    busyMinutes: bounded(body.busyMinutes, 0, 10_000, true),
  })
  return { ok: true, kept: 1 }
})
