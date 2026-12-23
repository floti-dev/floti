import { type AppPort, installWrapper } from './wrapper'

installWrapper(window, (window as unknown as { flotiApp: AppPort }).flotiApp)
