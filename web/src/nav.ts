import {
  Activity, BarChart3, Blocks, BrainCircuit, Cable, CalendarClock, Clapperboard, Database, Drama, FlaskConical, LayoutDashboard, Network, Palette, ScrollText, Settings, ShieldCheck, Sticker, Users, Workflow, type LucideIcon,
} from 'lucide-react'
import { type ComponentType, lazy } from 'react'

export type Route = { path: string; name: string; icon: LucideIcon; words: string; page: ComponentType }
const page = (load: () => Promise<{ default: ComponentType }>) => lazy(load)
export const NAV: { section: string; items: Route[] }[] = [
  {
    section: 'General',
    items: [
      { path: '/', name: 'Overview', icon: LayoutDashboard, words: 'home dashboard status', page: page(() => import('./pages/overview.tsx')) },
      { path: '/live', name: 'Live Activity', icon: Activity, words: 'events stream timeline', page: page(() => import('./pages/activity.tsx')) },
      { path: '/groups', name: 'Groups', icon: Users, words: 'telegram chats permissions', page: page(() => import('./pages/groups.tsx')) },
    ],
  },
  {
    section: 'Intelligence',
    items: [
      { path: '/brain', name: 'AI Brain', icon: BrainCircuit, words: 'sliders model reasoning creativity sarcasm', page: page(() => import('./pages/brain.tsx')) },
      { path: '/personality', name: 'Personality', icon: Drama, words: 'presets moods rare events', page: page(() => import('./pages/personality.tsx')) },
      { path: '/simulator', name: 'Brain Simulator', icon: FlaskConical, words: 'test laboratory battle scenarios', page: page(() => import('./pages/simulator.tsx')) },
      { path: '/intelligence', name: 'Group Intelligence', icon: Network, words: 'humor topics learning confidence', page: page(() => import('./pages/intelligence.tsx')) },
      { path: '/memory', name: 'Memory Explorer', icon: Database, words: 'jokes preferences consent forget', page: page(() => import('./pages/memory.tsx')) },
    ],
  },
  {
    section: 'Entertainment',
    items: [
      { path: '/stickers', name: 'Sticker Studio', icon: Sticker, words: 'packs emotions collections', page: page(() => import('./pages/stickers.tsx')) },
      { path: '/library', name: 'Media Library', icon: Clapperboard, words: 'videos memes pictures gifs jokes upload approve', page: page(() => import('./pages/library.tsx')) },
      { path: '/sources', name: 'Content Sources', icon: Cable, words: 'feeds api refresh import', page: page(() => import('./pages/sources.tsx')) },
      { path: '/automation', name: 'Automation Builder', icon: Workflow, words: 'rules when if then else', page: page(() => import('./pages/automation.tsx')) },
      { path: '/schedule', name: 'Scheduling', icon: CalendarClock, words: 'calendar timeline quiet hours queue', page: page(() => import('./pages/schedule.tsx')) },
    ],
  },
  {
    section: 'Monitoring',
    items: [
      { path: '/analytics', name: 'Analytics', icon: BarChart3, words: 'charts numbers tokens', page: page(() => import('./pages/analytics.tsx')) },
      { path: '/providers', name: 'AI Providers', icon: Blocks, words: 'keys models quota fallback benchmark', page: page(() => import('./pages/providers.tsx')) },
      { path: '/logs', name: 'System Logs', icon: ScrollText, words: 'errors severity export', page: page(() => import('./pages/logs.tsx')) },
    ],
  },
  {
    section: 'System',
    items: [
      { path: '/settings', name: 'Settings', icon: Settings, words: 'telegram token owner backups demo mode', page: page(() => import('./pages/settings.tsx')) },
      { path: '/appearance', name: 'Appearance', icon: Palette, words: 'theme accent font motion', page: page(() => import('./pages/appearance.tsx')) },
      { path: '/security', name: 'Security', icon: ShieldCheck, words: 'password sessions', page: page(() => import('./pages/security.tsx')) },
    ],
  },
]
export const ROUTES = NAV.flatMap((s) => s.items)
