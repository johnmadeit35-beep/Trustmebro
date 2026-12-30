import { useMemo } from 'react'
import { MOODS, frog } from './frog.ts'

import { cx } from './lib/format.ts'
import { useQuery } from '@tanstack/react-query'
import type { Status } from './lib/types.ts'

/** The owner can replace the drawing with an own picture. */
export function useOwnMascot() {
  return useQuery({ queryKey: ['/api/mascot'], queryFn: async () => (await fetch('/api/mascot')).headers.get('content-type') === 'image/png', staleTime: Infinity }).data ?? false
}
export const faceOf = (s: Status | null | undefined) => (!s || s.state === 'stopped' || s.state === 'no_token' ? 'offline' : s.problem ? 'error' : s.state === 'paused' ? 'sleepy' : s.mood)

export function Mascot({ mood = 'chill', className, still, drawn }: { mood?: string; className?: string; still?: boolean; drawn?: boolean }) {
  const own = useOwnMascot()
  const layers = useMemo(() => frog(MOODS[mood] ?? MOODS.chill), [mood])
  if (own && !drawn) return <img src="/api/mascot" alt="TrustMeBro mascot" className={cx('object-contain', className)} />
  return (
    <svg viewBox="40 -40 432 552" role="img" aria-label="TrustMeBro mascot, a frog in sunglasses and a suit" className={cx('mascot', still && 'still', className)}>
      {layers.map((l) => (
        <g key={l.id} data-part={l.id}>
          {l.shapes.map((s, i) => (
            <path key={i} d={s.d} fill={s.fill ?? 'none'} stroke={s.stroke} strokeWidth={s.w ?? 8} strokeLinecap="round" strokeLinejoin="round" opacity={s.o} />
          ))}
        </g>
      ))}
    </svg>
  )
}
