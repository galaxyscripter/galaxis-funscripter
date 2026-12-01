import type { GalaxyApi } from '../shared/api'

declare global {
  interface Window {
    galaxy: GalaxyApi
  }
}
