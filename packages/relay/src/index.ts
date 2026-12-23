import { createRelay } from './relay'

// Made once per isolate, so requests share the push services' tokens.
export default createRelay()
