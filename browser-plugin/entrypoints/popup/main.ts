const out = document.getElementById('out')
document.getElementById('connect')?.addEventListener('click', async () => {
  const accounts = ['uregtest1' + Math.random().toString(36).slice(2, 12)]
  await browser.storage.local.set({ accounts })
  if (out) out.textContent = `Account: ${accounts[0]}`
})
