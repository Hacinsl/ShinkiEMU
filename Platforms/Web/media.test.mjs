import test from 'node:test'
import assert from 'node:assert/strict'
import { gameHandle, gameLink, knownLocations } from './directory.js'

test('image grants resolve to the exact file and reconnect by path', async () => {
  const image = { kind: 'file', name: 'EBOOT.PBP' }
  const folder = { getFileHandle: async (name) => {
    assert.equal(name, image.name)
    return image
  } }
  const root = {
    getDirectoryHandle: async (name) => {
      assert.equal(name, 'PSP')
      return folder
    },
    resolve: async (handle) => handle === image ? ['PSP', image.name] : null,
  }
  const handle = await gameHandle(root, 'PSP/EBOOT.PBP', true)
  assert.equal(handle, image)
  assert.equal(await gameHandle(root, 'PSP', false), folder)
  const signal = new AbortController().signal
  assert.deepEqual(await knownLocations(root, 'games', [{ handle, id: 'psp-ULJM-05437' }], signal),
    [['PSP/EBOOT.PBP', 'psp-ULJM-05437']])
  await assert.rejects(gameHandle(root, 'PSP/..', true))
})

test('file-list grants expose only one image under its original basename', () => {
  const entries = ['PSP/a.cso', 'PSP/a.cso.bak', 'PSP/b.chd', 'other/a.cso'].map(path => ({ path }))
  const link = gameLink(entries, 'PSP/a.cso', true)
  assert.deepEqual(link.entries.map(e => e.path.slice(link.prefix.length)), ['a.cso'])
  assert.equal(gameLink(entries, 'PSP', false).prefix, 'PSP/')
})
