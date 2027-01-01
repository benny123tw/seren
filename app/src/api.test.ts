import { expect, test, vi } from 'vitest'

vi.hoisted(() => vi.stubGlobal('window', { SEREN_OS: 'mac' }))
vi.mock('@tauri-apps/api/core', () => ({ convertFileSrc: () => '', invoke: async () => {} }))
const { clock } = await import('./api')

test('the length of a video reads like a clock', () => {
  expect([0.2, 7.4, 59.6, 754, 3600, 3723].map(clock)).toEqual(['0:01', '0:07', '1:00', '12:34', '1:00:00', '1:02:03'])
})
