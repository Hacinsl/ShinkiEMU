// Dedicated, short-lived Luau VM. No game files, patch hooks or secrets.
import create from './shinki-extension-worker.js'
const ready = create()
self.onmessage = async ({data: {request,bytes}}) => {
  try {
    const vm = await ready
    vm.FS.writeFile('/request.json',JSON.stringify(request))
    if (bytes) vm.FS.writeFile('/data',bytes)
    const rc = vm._dispatch()
    if (rc === 2) throw Error('Luau worker I/O')
    const result = JSON.parse(vm.FS.readFile('/response.json',{encoding:'utf8'}))
    self.postMessage(rc ? {error:result} : {result})
  } catch(e) { self.postMessage({error:String(e)}) }
}
