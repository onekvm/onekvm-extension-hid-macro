import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { runInNewContext } from 'node:vm'

let definition
const ref = value => ({ value })
const h = (type, props, children) => ({ type, props, children })
const runtime = {
  vue: { defineComponent: component => component, h, ref, computed: get => ({ get value() { return get() } }), onMounted() {}, onBeforeUnmount() {} },
  naive: Object.fromEntries(['NModal', 'NButton', 'NCheckbox', 'NDropdown', 'NAlert', 'NEmpty', 'NSpin', 'NInput'].map(name => [name, name])),
  i18n: { createTranslator: messages => key => messages.default[key] }, icons: {},
  toolbox: { Window: 'ToolWindow', register() { throw Error('Settings entrypoint registered a tool') } },
  register(id, value) { assert.equal(id, 'hid-macro'); definition = value },
}
runtime.naive.useDialog = () => ({})
runInNewContext(readFileSync(new URL('../web/scripts.js', import.meta.url), 'utf8'), {
  window: { OneKVMPluginUI: { v1: runtime } }, URL,
  document: { currentScript: { src: 'https://device/api/extension-pages/hid-macro/0.1.4/web/page.js' } },
})
const render = definition.component.setup({ host: {} })
const content = render().children
const actions = content[0].children
assert.ok(actions.some(node => node.props.href === '#/'), 'recording has an explicit route to the console')
assert.ok(!actions.some(node => node.children?.default?.() === 'Record'), 'settings do not offer recording without HID subscriptions')
actions.find(node => node.children?.default?.() === 'New script').props.onClick()
const editor = render().children.find(node => node?.props?.key === 'editor')
assert.equal(editor.props.open, true)
let closed = false
const modal = editor.type.setup(editor.props, { slots: editor.children, emit: event => { closed = event === 'close' } })()
assert.equal(modal.type, 'NModal', 'settings use the page overlay rather than requiring a console window owner')
assert.equal(modal.props.show, true)
modal.props['onUpdate:show'](false)
assert.equal(closed, true)
console.log('HID Advanced Settings registration, console recording route and editor modal passed')
