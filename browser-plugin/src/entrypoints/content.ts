export default defineContentScript({
  matches: ['<all_urls>'],
  main () {
    const script = document.createElement('script')
    script.src = browser.runtime.getURL('injected.js')
    script.onload = () => script.remove()
    ;(document.head || document.documentElement).appendChild(script)

    window.addEventListener('message', (event) => {
      if (event.source !== window) return
      const msg = event.data
      if (!msg || msg.channel !== 'zconnect-zsa-voting' || msg.direction !== 'to-extension') return
      browser.runtime.sendMessage({ type: 'zconnect', method: msg.method, params: msg.params }, (response: any) => {
        const r = response as any
        window.postMessage({
          channel: 'zconnect-zsa-voting',
          direction: 'to-page',
          id: msg.id,
          result: r?.result,
          error: r?.error || (globalThis as any).chrome?.runtime?.lastError?.message
        }, '*')
      })
    })
  }
})
