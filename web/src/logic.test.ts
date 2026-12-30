import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { ago, bytes, clock, countdown, fromField, ms, num, plural, span, title, toField, when } from './lib/format.ts'
import { LOOK, applyLook, bright, useLook } from './lib/look.ts'
import { merge } from './parts.tsx'
import { parseModel, shuffled } from './sim/runs.tsx'

describe('numbers and times', () => {
  beforeEach(() => void vi.useFakeTimers({ now: new Date(2027, 0, 15, 12, 0) }))
  afterEach(() => void vi.useRealTimers())
  it('keeps numbers short', () => {
    expect([num(null), num(9999), num(12_345)]).toEqual(['–', '9,999', '12.3K'])
    expect([bytes(0), bytes(1536), bytes(200 * 1024 * 1024)]).toEqual(['0 B', '1.5 KB', '200 MB'])
    expect([ms(80), ms(1500), ms(12_400)]).toEqual(['80 ms', '1.5 s', '12 s'])
    expect([plural(1, 'member'), plural(0, 'member'), plural(2, 'memory', 'memories')]).toEqual(['1 member', '0 members', '2 memories'])
  })
  it('says how long', () => {
    expect([span(0), span(59), span(60), span(19_200, 2), span(86_400), span(3601, 2)]).toEqual(['0 s', '59 s', '1 min', '5 h 20 min', '1 day', '1 h'])
    const t = Date.now() / 1000
    expect([ago(0), ago(t - 10), ago(t - 7200), ago(t + 7200)]).toEqual(['never', 'just now', '2 h ago', 'in 2 h'])
    expect(countdown(9 * 3600 + 5 * 60 + 7.9)).toEqual(['09', '05', '07'])
    expect(countdown(-5)).toEqual(['00', '00', '00'])
  })
  it('names days by the calendar, not by 24 hours', () => {
    const at = (d: number, h: number) => new Date(2027, 0, d, h, 30).getTime() / 1000
    expect([when(at(15, 0)), when(at(16, 0)), when(at(14, 23))]).toEqual(['Today 00:30', 'Tomorrow 00:30', 'Yesterday 23:30'])
    expect(when(at(20, 9))).toMatch(/^Wed,? 20 Jan 09:30$/)
  })
  it('survives the trip through a date field', () => {
    const t = new Date(2027, 6, 1, 18, 45).getTime() / 1000
    expect(fromField(toField(t))).toBe(t)
    expect(clock(t)).toBe('18:45')
    expect(title('STICKER_WITH_TEXT')).toBe('Sticker with text')
  })
})

describe('settings', () => {
  it('lays changes over the defaults without touching either', () => {
    const base = { a: 1, deep: { x: 1, y: 2 }, list: [1, 2] }
    expect(merge(base, { deep: { y: 3 }, list: [9] })).toEqual({ a: 1, deep: { x: 1, y: 3 }, list: [9] })
    expect(base).toEqual({ a: 1, deep: { x: 1, y: 2 }, list: [1, 2] })
    expect(merge({ a: 1 }, undefined)).toEqual({ a: 1 })
    expect(merge({ until: 5 as number | null }, { until: null })).toEqual({ until: null })
  })
  it('knows light from dark, so text stays readable on every accent', () => {
    expect(bright('#ffffff')).toBeGreaterThan(bright('#8b5cf6'))
    expect(bright('#8b5cf6')).toBeGreaterThan(bright('#000000'))
  })
  it('ignores a broken saved look', () => {
    applyLook({ theme: 'arctic', nonsense: 1 })
    expect(document.documentElement.dataset.theme).toBe('arctic')
    applyLook(null)
    expect(useLook.getState().theme).toBe(LOOK.theme)
  })
})

describe('model battle', () => {
  it('shuffles fairly, and always the same way for the same case', () => {
    expect(shuffled(3, 98)).toEqual(shuffled(3, 98))
    const first = Array.from({ length: 400 }, (_, i) => shuffled(2, i + 1)[0]).filter((x) => x === 0).length
    expect(first).toBeGreaterThan(140)
    expect(first).toBeLessThan(260)
    expect([...shuffled(6, 5)].sort()).toEqual([0, 1, 2, 3, 4, 5])
  })
  it('reads the chosen model', () => {
    expect(parseModel('offline')).toEqual({ offline: true, provider: null, model: '' })
    expect(parseModel('3|qwen/qwen4|free')).toEqual({ offline: false, provider: 3, model: 'qwen/qwen4|free' })
  })
})
