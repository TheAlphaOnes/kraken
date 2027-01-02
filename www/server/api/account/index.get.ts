import { accountOf, countsOf, reportsOf, whoAsks } from '../../utils/holdings'

const DAYS = 14
const MOST_ROWS = 50

/** What the account page shows: all about the account, the newest reports, and how many there are. */
export default defineEventHandler(async (event) => {
  setResponseHeader(event, 'Cache-Control', 'private, no-store')
  const found = await whoAsks(event)
  const zone = zoneOf(getQuery(event).zone)
  const since = new Date(Date.now() - (DAYS + 1) * 86_400_000)
  const [account, counts, reports] = await Promise.all([
    accountOf(found),
    countsOf(found.user.id, since, zone),
    reportsOf(found.user.id, MOST_ROWS),
  ])
  return { ...account, ...counts, reports }
})

/** The time zone of the page, so that a day is the day of the user. */
function zoneOf(value: unknown): string {
  try {
    return new Intl.DateTimeFormat('en', { timeZone: String(value) }).resolvedOptions().timeZone
  } catch {
    return 'UTC'
  }
}
