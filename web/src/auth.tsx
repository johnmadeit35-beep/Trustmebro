import { ArrowRight, KeyRound } from 'lucide-react'
import { motion } from 'motion/react'
import { type FormEvent, useState } from 'react'
import { send, setCsrf } from './lib/api.ts'
import type { Session } from './main.tsx'
import { Mascot } from './mascot.tsx'
import { Button, Field, Input } from './ui.tsx'

/** First start: choose a password. Later: type it. There is no registration and no way around it. */
export function Door({ session, enter }: { session: Session; enter: () => void }) {
  const [password, setPassword] = useState('')
  const [again, setAgain] = useState('')
  const [code, setCode] = useState('')
  const [error, setError] = useState('')
  const [busy, setBusy] = useState(false)
  const setup = session.setup
  const submit = async (e: FormEvent) => {
    e.preventDefault()
    if (setup && password !== again) return setError('The two passwords are different')
    setBusy(true)
    setError('')
    try {
      const r = await send<{ csrf: string }>('POST', setup ? '/api/setup' : '/api/login', setup ? { password, code: code || undefined } : { password })
      setCsrf(r.csrf)
      enter()
    } catch (e) {
      setError((e as Error).message)
      setBusy(false)
    }
  }
  return (
    <main className="grid min-h-dvh place-items-center p-4">
      <div className="ambient" aria-hidden />
      <motion.form initial={{ opacity: 0, y: 16 }} animate={{ opacity: 1, y: 0 }} transition={{ type: 'spring', stiffness: 260, damping: 28 }} onSubmit={submit} className="panel w-full max-w-sm overflow-hidden rounded-2xl">
        <div className="relative flex h-44 items-end justify-center overflow-hidden border-b border-line bg-[radial-gradient(80%_120%_at_50%_0%,color-mix(in_srgb,var(--accent)_34%,transparent),transparent_70%)]">
          <Mascot mood={error ? 'suspicious' : busy ? 'detective' : 'chill'} className="h-40" />
        </div>
        <div className="flex flex-col gap-4 p-6">
          <div>
            <h1 className="text-lg font-semibold tracking-tight">{setup ? 'Welcome to TrustMeBro HQ' : 'TrustMeBro HQ'}</h1>
            <p className="text-[0.8125rem] text-dim">{setup ? 'Choose the owner password. It is the only account there will ever be.' : 'Prove you are the owner. "Trust me bro" is not enough.'}</p>
          </div>
          {session.needs_code && (
            <Field label="Setup code" hint="It is printed in the window where TrustMeBro runs.">
              <Input value={code} onChange={(e) => setCode(e.target.value)} required />
            </Field>
          )}
          <Field label="Password" hint={setup ? 'At least 10 characters. It is stored only as a hash.' : undefined}>
            <Input type="password" autoFocus autoComplete={setup ? 'new-password' : 'current-password'} value={password} minLength={setup ? 10 : undefined} onChange={(e) => setPassword(e.target.value)} required />
          </Field>
          {setup && (
            <Field label="Password again">
              <Input type="password" autoComplete="new-password" value={again} onChange={(e) => setAgain(e.target.value)} required />
            </Field>
          )}
          {error && <p role="alert" className="text-[0.8125rem] text-bad">{error}</p>}
          <Button type="submit" look="solid" size="lg" busy={busy} icon={setup ? ArrowRight : KeyRound}>{setup ? 'Create the password' : 'Sign in'}</Button>
        </div>
      </motion.form>
    </main>
  )
}
