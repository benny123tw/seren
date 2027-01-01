import '@fontsource/lxgw-wenkai-tc/400.css'
import { getCurrentWindow } from '@tauri-apps/api/window'
import { createApp } from 'vue'
import { mac } from './api'
import './style.css'

const root = document.documentElement
root.classList.add(mac ? 'mac' : 'win')
// The web view's own menu prints and reloads the page. In a text field it is still good for pasting
window.addEventListener('contextmenu', (e) => (e.target as Element).closest('input') || e.preventDefault())
const { label } = getCurrentWindow()
if (label === 'try' || label === 'tray') root.classList.add('panel')
const page =
  label === 'try'
    ? import('./Try.vue')
    : label === 'tray'
      ? import('./Tray.vue')
      : label === 'settings'
        ? import('./Prefs.vue')
        : import('./App.vue')
page.then((m) => createApp(m.default).mount('#app'))
