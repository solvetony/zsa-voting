export async function request (path, body, signal) {
  const response = await fetch(path, {
    method: body ? 'POST' : 'GET',
    headers: body ? { 'Content-Type': 'application/json' } : {},
    body: body ? JSON.stringify(body) : undefined,
    signal
  })
  const data = await response.json()
  if (!response.ok) throw new Error(data.error || 'Request failed')
  return data
}

export function zcashSnapshot (height) {
  return request(`/voting-api/zcash/snapshot/${height}`, null, AbortSignal.timeout(15000))
}

export function zcashTip () {
  return request('/voting-api/zcash/tip', null, AbortSignal.timeout(15000))
}
