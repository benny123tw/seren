import '@fontsource/lxgw-wenkai-tc/400.css'
import { getCurrentWindow } from '@tauri-apps/api/window'
import { createApp } from 'vue'
import { mac } from './api'
import './style.css'

const root = document.documentElement
root.classList.add(mac ? 'mac' : 'win')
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
