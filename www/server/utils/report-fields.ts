import type { H3Event } from 'h3'
import { limitReports } from './report-limit'

const MOST_BYTES = 32_768

/** JSON body of an app report, with a limit that no report needs to pass. */
export async function readReportBody(event: H3Event): Promise<Record<string, unknown>> {
  await limitReports(event)
  const tooLarge = () => createError({ statusCode: 413, statusMessage: 'That report is too large.' })
  if (Number(getHeader(event, 'content-length') || 0) > MOST_BYTES) throw tooLarge()
  // Counted too, because a body can come without its length.
  const text = (await readRawBody(event)) ?? ''
  if (Buffer.byteLength(text) > MOST_BYTES) throw tooLarge()
  let body: unknown
  try {
    body = JSON.parse(text)
  } catch {
    throw createError({ statusCode: 400, statusMessage: 'Send JSON.' })
  }
  if (!body || typeof body !== 'object' || Array.isArray(body)) {
    throw createError({ statusCode: 400, statusMessage: 'Send JSON.' })
  }
  return body as Record<string, unknown>
}

function shortText(value: unknown, max: number): string | null {
  if (typeof value !== 'string') return null
  const text = value.trim()
  return text.length > 0 && text.length <= max ? text : null
}

export interface Device {
  deviceId: string
  appVersion: string
  platform: string
}

/** The fields that every report carries about the app that sent it. */
export function deviceOf(body: Record<string, unknown>): Device {
  const deviceId = shortText(body.deviceId, 64)
  const appVersion = shortText(body.appVersion, 40)
  const platform = shortText(body.platform, 80)
  if (!deviceId || !appVersion || !platform) {
    throw createError({ statusCode: 400, statusMessage: 'Send deviceId, appVersion and platform.' })
  }
  return { deviceId, appVersion, platform }
}

/** A number kept within what makes sense, or null when there is none. */
export function bounded(value: unknown, min: number, max: number, whole: boolean): number | null {
  if (value === undefined || value === null) return null
  if (typeof value !== 'number' || !Number.isFinite(value)) {
    throw createError({ statusCode: 400, statusMessage: 'Send numbers for the measurements.' })
  }
  const kept = Math.min(max, Math.max(min, value))
  return whole ? Math.round(kept) : Math.round(kept * 100) / 100
}

/** A string that a report may leave out. */
export function optionalText(value: unknown, max: number): string | null {
  if (value === undefined || value === null) return null
  if (typeof value !== 'string') throw createError({ statusCode: 400, statusMessage: 'Send text.' })
  const text = value.trim()
  if (text.length > max) throw createError({ statusCode: 400, statusMessage: 'That text is too long.' })
  return text.length > 0 ? text : null
}

/** A string that a report has to have. */
export function requiredText(value: unknown, max: number, what: string): string {
  const text = shortText(value, max)
  if (!text) throw createError({ statusCode: 400, statusMessage: `Send ${what}.` })
  return text
}
