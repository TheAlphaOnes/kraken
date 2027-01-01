import { randomUUID } from 'node:crypto'
import { db } from '~~/server/database/client'
import { usageEvent } from '~~/server/database/schema'
import { deviceOf, readReportBody } from '../../utils/report-fields'
import { userIdOf } from '../../utils/session-user'

/** Basic usage of the app: that it started, and which views opened. Never what the user does inside. */
export default defineEventHandler(async (event) => {
  const body = await readReportBody(event)
  const device = deviceOf(body)
  if (!Array.isArray(body.events) || body.events.length === 0 || body.events.length > 50) {
    throw createError({ statusCode: 400, statusMessage: 'Send 1 to 50 events.' })
  }
  const events: { name: string; props: Record<string, unknown> | undefined }[] = []
  for (const raw of body.events) {
    if (!raw || typeof raw !== 'object' || Array.isArray(raw)) {
      throw createError({ statusCode: 400, statusMessage: 'One event is not an object.' })
    }
    const { name, props } = raw as Record<string, unknown>
    if (typeof name !== 'string' || name.length === 0 || name.length > 64) {
      throw createError({ statusCode: 400, statusMessage: 'An event needs a name.' })
    }
    let kept: Record<string, unknown> | undefined
    if (props !== undefined && props !== null) {
      if (typeof props !== 'object' || Array.isArray(props) || JSON.stringify(props).length > 2000) {
        throw createError({ statusCode: 400, statusMessage: 'Event details are too large.' })
      }
      kept = props as Record<string, unknown>
    }
    events.push({ name, props: kept })
  }
  const userId = await userIdOf(event)
  await db.insert(usageEvent).values(
    events.map((one) => ({
      id: randomUUID(),
      userId,
      ...device,
      name: one.name,
      props: one.props,
    })),
  )
  return { ok: true, kept: events.length }
})
