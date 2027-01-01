import { randomUUID } from 'node:crypto'
import { db } from '~~/server/database/client'
import { crashReport } from '~~/server/database/schema'
import { deviceOf, optionalText, readReportBody, requiredText } from '../../utils/report-fields'
import { userIdOf } from '../../utils/session-user'

/** One breaking report of the app: a panic in Rust, or an error of the page. */
export default defineEventHandler(async (event) => {
  const body = await readReportBody(event)
  const device = deviceOf(body)
  const source = body.source === 'rust' || body.source === 'frontend' ? body.source : null
  if (!source) throw createError({ statusCode: 400, statusMessage: 'Send rust or frontend as the source.' })
  const message = requiredText(body.message, 1000, 'the message')
  const stack = optionalText(body.stack, 8000)
  const userId = await userIdOf(event)
  await db.insert(crashReport).values({ id: randomUUID(), userId, ...device, source, message, stack })
  return { ok: true, kept: 1 }
})
