import { forget, whoAsks } from '../../utils/holdings'

/** Deletes who asks, with all that we hold about them. It cannot be undone. */
export default defineEventHandler(async (event) => {
  const { user } = await whoAsks(event)
  await forget(user.id)
  setResponseStatus(event, 204)
  return null
})
