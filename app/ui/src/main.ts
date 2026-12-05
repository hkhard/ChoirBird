import { mount } from 'svelte'
import './app.css'
import App from './App.svelte'
import { initSkins } from './lib/skins'
import { applyTextSize } from './lib/i18n.svelte'
import { initInsets } from './lib/insets'
import { loadEdition } from './lib/edition.svelte'
import { initScrollTop } from './lib/scrollTop'

// Apply the skin before first paint so there is no light/dark flash.
initSkins()
initInsets()
// iOS: a status-bar tap scrolls the visible pane to the top.
initScrollTop()
// COND-02: ChoirBird or ConductorBird (reactive; the UI follows when known).
void loadEdition()
applyTextSize()
// Dynamic Type changes while the app runs arrive as a resize/visibility change.
document.addEventListener('visibilitychange', applyTextSize)

const app = mount(App, {
  target: document.getElementById('app')!,
})

export default app
