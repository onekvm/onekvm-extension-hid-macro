import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { runInNewContext } from 'node:vm'

let tool
let listener
let textListener
const h = (type, props, children) => ({ type, props, children })
const ref = value => ({ value })
const computed = get => ({ get value() { return get() } })
const vue = { defineComponent: value => value, h, ref, computed, watch: () => {}, onMounted: () => {}, onBeforeUnmount: () => {} }
const naive = Object.fromEntries(['NButton', 'NCheckbox', 'NDropdown', 'NAlert', 'NEmpty', 'NSpin', 'NInput'].map(name => [name, name]))
naive.useDialog = () => ({ warning: () => { throw new Error('unexpected confirmation') } })
const translator = messages => (key, values = {}) =>
  (messages.default[key] ?? key).replace(/\{(\w+)\}/g, (_, name) => String(values[name]))
const window = { OneKVMPluginUI: { v1: {
  vue, naive, i18n: { createTranslator: translator }, icons: { Upload: 'Upload', Ellipsis: 'Ellipsis' },
  toolbox: { Window: 'SharedWindow', register: (_extension, _id, definition) => { tool = definition } },
} } }
runInNewContext(readFileSync(new URL('../web/scripts.js', import.meta.url), 'utf8'), {
  document: { currentScript: { src: 'https://device/api/extension-pages/hid-macro/0.1.4/web/scripts.js' } }, URL,
  window, Uint8Array, DataView, Date, TextDecoder, TextEncoder, btoa, atob,
})
assert.ok(tool)
let imported
let minimized = false
let activity = null
let mapping = { a: { normal: [{ modifiers: 0, keys: [4] }, { modifiers: 0, keys: [] }] } }
const host = {
  presentation: { value: 'fullscreen' },
  showRecordingStatus: value => { activity = value; minimized = true; return () => { minimized = false; activity = null } },
  subscribeHIDReports: callback => { listener = callback; return () => { listener = null } },
  subscribeKeyboardText: callback => { textListener = callback; return () => { textListener = null } },
  invoke: async (method, payload) => {
    if (method === 'import_script') { imported = payload; return { validation: { valid: true } } }
    if (method === 'list_scripts') return { scripts: [] }
    if (method === 'run_status') return { state: 'idle' }
    if (method === 'recording_layout') return { mapping }
    throw new Error(`unexpected method ${method}`)
  },
}
const render = tool.component.setup({ host })
function find(node, predicate) {
  if (Array.isArray(node)) return node.map(child => find(child, predicate)).find(Boolean)
  if (!node || typeof node !== 'object') return null
  if (predicate(node)) return node
  const children = node.children && typeof node.children.default === 'function' ? node.children.default() : node.children
  return find(children, predicate) || (Array.isArray(node.props) ? find(node.props, predicate) : null)
}
const record = find(render(), node => node.type === 'NButton' && node.children?.default?.() === 'Record')
assert.ok(record)
record.props.onClick()
const start = find(render(), node => node.type === 'NButton' && node.children?.default?.() === 'Start recording')
assert.ok(start)
await start.props.onClick()
assert.equal(minimized, true)
listener(Uint8Array.of(1, 2, 4, 0, 0, 0, 0, 0), 1000)
listener(Uint8Array.of(1, 0, 0, 0, 0, 0, 0, 0), 1060)
listener(Uint8Array.of(2, 1, 5, 252, 0), 1090)
listener(Uint8Array.of(3, 0, 0xff, 0x7f, 100, 0), 1110)
assert.ok(activity)
assert.deepEqual({ ...activity.stats.value }, { receivedReports: 4, writtenActions: 4 })
assert.equal(find(render(), node => node.type === 'SharedWindow' && node.props.key === 'record').props.open, false)
activity.stop()
assert.equal(listener, null)
assert.equal(minimized, false)
const editor = find(render(), node => node.type === tool.component || node.type?.props?.includes?.('filename'))
assert.ok(editor)
assert.match(editor.props.source, /HOLD SHIFT\nHOLD a\nDELAY 60\nRELEASE a\nRELEASE SHIFT\nDELAY 30\nHOLD LEFTCLICK\nMOUSE_MOVE 5 -4\nDELAY 20\nMOUSE_MOVE_ABSOLUTE 0 32767 100/)
await editor.props.save()
assert.match(imported.filename, /^macro-.*\.txt$/)
assert.match(Buffer.from(imported.content, 'base64').toString(), /MOUSE_MOVE_ABSOLUTE 0 32767 100/)

record.props.onClick()
const movement = find(render(), node => node.type === 'NCheckbox')
assert.ok(movement)
movement.props.onUpdateChecked(false)
await find(render(), node => node.type === 'NButton' && node.children?.default?.() === 'Start recording').props.onClick()
listener(Uint8Array.of(3, 0, 10, 0, 20, 0), 2000)
listener(Uint8Array.of(3, 0, 30, 0, 40, 0), 2010)
listener(Uint8Array.of(3, 1, 30, 0, 40, 0), 2020)
assert.deepEqual({ ...activity.stats.value }, { receivedReports: 3, writtenActions: 2 })
listener(Uint8Array.of(3, 1, 35, 0, 45, 0), 2030)
listener(Uint8Array.of(3, 0, 35, 0, 45, 0), 2040)
listener(Uint8Array.of(2, 0, 4, 2, 0), 2050)
listener(Uint8Array.of(2, 0, 5, 3, 0), 2060)
listener(Uint8Array.of(2, 1, 0, 0, 0), 2070)
listener(Uint8Array.of(2, 0, 0, 0, 0), 2080)
activity.stop()
const compact = find(render(), node => node.type === tool.component || node.type?.props?.includes?.('filename'))
assert.ok(compact)
assert.match(compact.props.source, /MOUSE_MOVE_ABSOLUTE 0 30 40\nMOUSE_MOVE_ABSOLUTE 1 30 40/)
assert.match(compact.props.source, /MOUSE_MOVE_ABSOLUTE 1 35 45\nDELAY 10\nMOUSE_MOVE_ABSOLUTE 0 35 45/)
assert.doesNotMatch(compact.props.source, /MOUSE_MOVE_ABSOLUTE 0 10 20/)
assert.match(compact.props.source, /MOUSE_MOVE 4 2\nDELAY 10\nMOUSE_MOVE 5 3\nDELAY 10\nHOLD LEFTCLICK/)
record.props.onClick()
await find(render(), node => node.type === 'NButton' && node.children?.default?.() === 'Start recording').props.onClick()
assert.equal(typeof textListener, 'function')
textListener('hello\nworld', 3000)
activity.stop()
const typed = find(render(), node => node.type === tool.component || node.type?.props?.includes?.('filename'))
assert.match(typed.props.source, /STRINGLN hello\nSTRING world/)
assert.equal(textListener, null)
assert.equal(activity, null)
assert.equal(minimized, false)
host.presentation.value = 'window'
record.props.onClick()
await find(render(), node => node.type === 'NButton' && node.children?.default?.() === 'Start recording').props.onClick()
assert.equal(minimized, true, 'desktop recording also uses the console status bar')
activity.stop()
assert.equal(activity, null)

async function capture(reports) {
  record.props.onClick()
  find(render(), node => node.type === 'NCheckbox').props.onUpdateChecked(true)
  await find(render(), node => node.type === 'NButton' && node.children?.default?.() === 'Start recording').props.onClick()
  reports.forEach((report, index) => listener(Uint8Array.from(report), 4000 + 25 * index))
  activity.stop()
  return find(render(), node => node.type?.props?.includes?.('filename')).props.source
}
const scroll = await capture([[1, 0, 0x47, 0, 0, 0, 0, 0], [1, 0, 0, 0, 0, 0, 0, 0]])
assert.match(scroll, /HOLD SCROLLLOCK\nDELAY 25\nRELEASE SCROLLLOCK/)
assert.doesNotMatch(scroll, /HID_KEYBOARD/)

// Core's layout, rather than a US usage table, determines character names.
mapping = { q: { normal: [{ modifiers: 0, keys: [4] }, { modifiers: 0, keys: [] }] } }
assert.match(await capture([[1, 0, 4, 0, 0, 0, 0, 0], [1, 0, 0, 0, 0, 0, 0, 0]]), /HOLD q\nDELAY 25\nRELEASE q/)

const wheel = await capture([[2, 1, 3, 254, 1], [2, 0, 0, 0, 0]])
assert.match(wheel, /HOLD LEFTCLICK\nMOUSE_MOVE 3 -2\nMOUSE_SCROLL 1\nDELAY 25\nRELEASE LEFTCLICK/)
assert.doesNotMatch(wheel, /HID_MOUSE/)

for (const reports of [
  [[1, 32, 4, 0, 0, 0, 0, 0], [1, 0, 0, 0, 0, 0, 0, 0]], // right Shift
  [[1, 0, 0x59, 0, 0, 0, 0, 0], [1, 0, 0, 0, 0, 0, 0, 0]], // keypad
  [[1, 15, 4, 0, 0, 0, 0, 0], [2, 1, 0, 0, 0]], // six combined holds
]) {
  const source = await capture(reports)
  assert.match(source, /HID_KEYBOARD/)
  assert.doesNotMatch(source, /^(HOLD|RELEASE) /m, 'unsupported input keeps the entire raw state sequence')
}

console.log('HID recording: BadUSB conversion, Core layout, timing, raw fallback, compact mouse and shared recording status passed')
