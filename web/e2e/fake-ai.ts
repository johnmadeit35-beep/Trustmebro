import { type Server, createServer } from 'node:http'
import type { AddressInfo } from 'node:net'

/** A small stand-in for an OpenAI-compatible service, so tests cost nothing and run without internet. */
export async function fakeAi(key = 'sk-test-0123456789abcdef'): Promise<{ url: string; key: string; asked: () => number; stop: () => Promise<void> }> {
  let asked = 0
  const server: Server = createServer((req, res) => {
    let body = ''
    req.on('data', (c) => (body += c)).on('end', () => {
      const say = (code: number, v: unknown) => res.writeHead(code, { 'content-type': 'application/json' }).end(JSON.stringify(v))
      if (req.headers.authorization !== `Bearer ${key}`) return say(401, { error: { message: 'wrong key' } })
      if (req.url?.endsWith('/models')) return say(200, { data: [{ id: 'frog-large' }, { id: 'frog-mini' }, { id: 'frog-paid' }] })
      asked++
      const q = JSON.parse(body) as { model: string; messages: { content: unknown }[] }
      const all = JSON.stringify(q.messages)
      const quick = q.model.includes('mini')
      const content = /sensitivity_risk/.test(all)
        ? JSON.stringify({ action: 'REPLY', confidence: 0.9, context_relevance: 0.9, humor_score: 0.8, sensitivity_risk: 0.02, reply_target: null, response: quick ? 'five minutes in which timezone' : 'your five minutes has its own calendar', emotion: 'suspicious', delay_seconds: 1, topic: 'gaming', tone: 'playful', summary: 'an old promise came back' })
        : /JSON/.test(all) ? '{"topic":"computers","funny":true}' : 'ram forgets, storage remembers'
      setTimeout(() => say(200, { id: 'x', model: q.model, choices: [{ message: { role: 'assistant', content }, finish_reason: 'stop' }], usage: { prompt_tokens: 120, completion_tokens: 18 } }), quick ? 15 : 60)
    })
  })
  await new Promise<void>((ok) => server.listen(0, '127.0.0.1', ok))
  return { url: `http://127.0.0.1:${(server.address() as AddressInfo).port}/v1`, key, asked: () => asked, stop: () => new Promise((ok) => { server.closeAllConnections(); server.close(() => ok()) }) }
}
