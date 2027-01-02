import { accountOf, reportsOf, whoAsks } from '../../utils/holdings'

/** All that we hold about who asks, as one file. */
export default defineEventHandler(async (event) => {
  const found = await whoAsks(event)
  const [account, reports] = await Promise.all([accountOf(found), reportsOf(found.user.id)])
  setResponseHeaders(event, {
    'Cache-Control': 'private, no-store',
    'Content-Type': 'application/json; charset=utf-8',
    'Content-Disposition': 'attachment; filename="krakencode-data.json"',
  })
  return JSON.stringify({ exportedAt: new Date(), ...account, reports }, null, 2)
})
