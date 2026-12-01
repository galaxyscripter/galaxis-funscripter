import { app } from 'electron'
import { join } from 'node:path'
import { bring } from './bring'
import { useOwnMedia } from './media'

// Imported before anything else: the first thing that happens.
// Development: GALAXY_USER_DATA=/some/folder keeps settings, library and thumbnails apart from the real ones.
if (!app.isPackaged && process.env['GALAXY_USER_DATA']) app.setPath('userData', process.env['GALAXY_USER_DATA'])
// Until 2 December 2026 the program was called Galaxy Player. Only for the usual folder, not for one given.
else if (app.getPath('userData') === join(app.getPath('appData'), app.getName())) {
  try {
    bring(join(app.getPath('appData'), 'Galaxy Player'), app.getPath('userData'))
  } catch (e) {
    // It is tried again at the next start; what was there before is untouched.
    console.error('could not bring the settings over', e)
    app.exit(1)
  }
}

useOwnMedia()
