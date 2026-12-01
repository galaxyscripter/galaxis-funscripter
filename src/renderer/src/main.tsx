import { StrictMode } from 'react'
import { createRoot } from 'react-dom/client'
import '@fontsource/kode-mono/700.css'
import '@fontsource/nunito-sans/400.css'
import '@fontsource/nunito-sans/600.css'
import './styles.css'
import './design/motion.css'
import { App } from './App'

createRoot(document.getElementById('root')!).render(
  <StrictMode>
    <App />
  </StrictMode>
)
