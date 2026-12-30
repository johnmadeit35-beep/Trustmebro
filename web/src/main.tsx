import './styles.css'
import { QueryClientProvider } from '@tanstack/react-query'
import { MotionConfig } from 'motion/react'
import { Tooltip } from 'radix-ui'
import { Component, type ReactNode, StrictMode, useCallback, useEffect, useState } from 'react'
import { createRoot } from 'react-dom/client'
import { BrowserRouter, Link, Route, Routes } from 'react-router'
import { Door } from './auth.tsx'
import { cache, onSignedOut, send, setCsrf } from './lib/api.ts'
import { connect, disconnect } from './lib/live.ts'
import { applyLook, useLook } from './lib/look.ts'
import { Mascot } from './mascot.tsx'
import { ROUTES } from './nav.ts'
import { Shell } from './shell.tsx'
import { Button, Confirmer, Empty, Failed, Toaster } from './ui.tsx'
import { Compass } from 'lucide-react'

export type Session = { setup: boolean; needs_code: boolean; signed_in: boolean; csrf: string | null; version: string; appearance: object | null }

/** A page that crashes shows a way out instead of a white screen. */
class Guard extends Component<{ children: ReactNode }, { error: Error | null }> {
  state = { error: null as Error | null }
  static getDerivedStateFromError = (error: Error) => ({ error })
  render() {
    if (!this.state.error) return this.props.children
    return (
      <div className="grid min-h-dvh place-items-center p-6 text-center">
        <div>
          <Mascot mood="error" drawn className="mx-auto h-40" />
          <h1 className="mt-4 text-lg font-semibold">This page fell over</h1>
          <p className="mx-auto mt-1 max-w-md text-dim">{this.state.error.message}</p>
          <Button look="solid" className="mt-4" onClick={() => location.reload()}>Reload</Button>
        </div>
      </div>
    )
  }
}

function App() {
  const [session, setSession] = useState<Session | null>(null)
  const [error, setError] = useState<Error | null>(null)
  const look = useLook()
  const load = useCallback(async () => {
    setError(null)
    try {
      const s = await send<Session>('GET', '/api/session')
      setCsrf(s.csrf)
      if (s.appearance) applyLook(s.appearance)
      setSession(s)
      if (s.signed_in) connect()
    } catch (e) {
      setError(e as Error)
    }
  }, [])
  useEffect(() => {
    onSignedOut.run = () => {
      disconnect()
      cache.clear()
      void load()
    }
    void load()
  }, [load])
  if (error) return <div className="grid min-h-dvh place-items-center"><Failed error={error} retry={() => void load()} /></div>
  if (!session) return null
  return (
    <MotionConfig reducedMotion={look.reduced || look.motion === 0 ? 'always' : 'user'}>
      {session.signed_in ? (
        <Routes>
          <Route element={<Shell />}>
            {ROUTES.map((r) => (
              <Route key={r.path} path={r.path} element={<r.page />} />
            ))}
            <Route path="*" element={<Empty icon={Compass} title="There is no page here" action={<Link to="/" className="text-accent2 hover:underline">Back to the overview</Link>}>Even the bot could not make this one up.</Empty>} />
          </Route>
        </Routes>
      ) : (
        <Door session={session} enter={() => void load()} />
      )}
    </MotionConfig>
  )
}

applyLook(null)
createRoot(document.getElementById('root')!).render(
  <StrictMode>
    <QueryClientProvider client={cache}>
      <Tooltip.Provider delayDuration={300} skipDelayDuration={200}>
        <BrowserRouter>
          <Guard>
            <App />
          </Guard>
          <Confirmer />
          <Toaster />
        </BrowserRouter>
      </Tooltip.Provider>
    </QueryClientProvider>
  </StrictMode>,
)
