import { type IncomingMessage, createServer } from 'node:http'

export const TOKEN = '123456789:AAFakeFakeFakeFakeFakeFakeFakeFakeFak'
export const OWNER = 77
export const POND = -1001234567890
const BOT = { id: 4242, is_bot: true, first_name: 'TrustMeBro', username: 'trustmebro_bot' }
const CHAT = { id: POND, type: 'supergroup', title: 'The Pond' }
const MAY = Object.fromEntries(['send_messages', 'send_audios', 'send_documents', 'send_photos', 'send_videos', 'send_video_notes', 'send_voice_notes', 'send_polls', 'send_other_messages', 'add_web_page_previews', 'invite_users'].map((k) => [`can_${k}`, true]))
const now = () => Math.floor(Date.now() / 1000)
const read = (r: IncomingMessage) => new Promise<Buffer>((ok) => { const b: Buffer[] = []; r.on('data', (c) => b.push(c)).on('end', () => ok(Buffer.concat(b))) })

/** Enough of the Telegram Bot API for the real program to believe it. Nothing leaves this computer. */
export async function fakeTelegram(port: number, sticker: Buffer) {
  const calls: { method: string; body: any; size: number }[] = []
  const inbox: { update_id: number }[] = []
  let next = 9000
  const server = createServer(async (req, res) => {
    const say = (code: number, v: unknown) => res.writeHead(code, { 'content-type': 'application/json' }).end(JSON.stringify(v))
    const [, file, method = ''] = /^\/(file\/)?bot[^/]+\/(.+)$/.exec(req.url ?? '') ?? []
    const raw = await read(req)
    if (!req.url?.includes(`bot${TOKEN}/`)) return say(401, { ok: false, error_code: 401, description: 'Unauthorized' })
    if (file) return res.writeHead(200).end(sticker)
    const name = method.toLowerCase()
    const text = raw.toString('latin1')
    const field = (k: string) => text.split(`name="${k}"`)[1]?.split('\r\n\r\n')[1]?.split('\r\n')[0]
    const body = req.headers['content-type']?.includes('json') ? JSON.parse(raw.toString() || '{}') : { chat_id: Number(field('chat_id')), caption: field('caption'), supports_streaming: field('supports_streaming') }
    if (name === 'getupdates') {
      for (let i = 0; i < 20 && !inbox.some((u) => u.update_id >= (body.offset ?? 0)); i++) await new Promise((ok) => setTimeout(ok, 25))
      return say(200, { ok: true, result: inbox.filter((u) => u.update_id >= (body.offset ?? 0)) })
    }
    calls.push({ method: name, body, size: raw.length })
    const sent = { message_id: next++, date: now(), chat: CHAT, from: BOT }
    const f = { file_id: `F${next}`, file_unique_id: `u${next}`, file_size: 1000 }
    const answers: Record<string, () => unknown> = {
      getme: () => ({ ...BOT, can_join_groups: true, can_read_all_group_messages: true, supports_inline_queries: false, can_connect_to_business: false, has_main_web_app: false }),
      getchat: () => ({ ...CHAT, accent_color_id: 0, max_reaction_count: 11, permissions: MAY, accepted_gift_types: { unlimited_gifts: false, limited_gifts: false, unique_gifts: false, premium_subscription: false, gifts_from_channels: false } }),
      getchatmember: () => ({ status: 'member', user: BOT }),
      sendmessage: () => ({ ...sent, text: body.text }),
      sendsticker: () => ({ ...sent, sticker: { ...f, type: 'regular', width: 512, height: 512, is_animated: false, is_video: false } }),
      sendphoto: () => ({ ...sent, photo: [{ ...f, width: 640, height: 640 }] }),
      sendvideo: () => ({ ...sent, video: { ...f, width: 720, height: 1280, duration: 4 } }),
      sendanimation: () => ({ ...sent, animation: { ...f, width: 480, height: 480, duration: 2 } }),
      getstickerset: () => ({ name: 'pondlife', title: 'Pond Life', sticker_type: 'regular', stickers: ['😂', '💀'].map((emoji, i) => ({ file_id: `S${i}`, file_unique_id: `s${i}`, type: 'regular', width: 512, height: 512, is_animated: false, is_video: false, emoji, file_size: sticker.length })) }),
      getfile: () => ({ ...f, file_path: `stickers/${body.file_id}.webp` }),
    }
    say(200, { ok: true, result: answers[name]?.() ?? true })
  })
  await new Promise<void>((ok) => server.listen(port, '127.0.0.1', ok))
  const update = (v: object) => void inbox.push({ update_id: 500 + inbox.length, ...v })
  return {
    calls,
    sent: () => calls.filter((c) => c.method === 'sendmessage').map((c) => ({ text: String(c.body.text), to: c.body.reply_parameters?.message_id as number | undefined })),
    join: () => update({ my_chat_member: { chat: CHAT, from: { id: OWNER, is_bot: false, first_name: 'Owner' }, date: now(), old_chat_member: { status: 'left', user: BOT }, new_chat_member: { status: 'member', user: BOT } } }),
    says: (id: number, name: string, text: string) => {
      const message_id = next++
      update({ message: { message_id, date: now(), chat: CHAT, from: { id, is_bot: false, first_name: name }, text, entities: text.startsWith('@trustmebro_bot') ? [{ type: 'mention', offset: 0, length: 15 }] : [] } })
      return message_id
    },
    stop: () => new Promise<void>((ok) => { server.closeAllConnections(); server.close(() => ok()) }),
  }
}
