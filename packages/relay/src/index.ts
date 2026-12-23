import { createRelay } from './relay'

// Made once per isolate, so requests share Google's access token.
export default createRelay()
