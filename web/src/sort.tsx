import { ChevronDown, ChevronUp, GripVertical } from 'lucide-react'
import { Reorder, useDragControls } from 'motion/react'
import { type ReactNode, useEffect, useState } from 'react'
import { cx } from './lib/format.ts'
import { Button } from './ui.tsx'

/** A list you can put in order by dragging the handle or with the arrow buttons. */
export function SortList<T extends { id: number }>({ items, onOrder, name, children, className }: { items: T[]; onOrder: (ids: number[]) => void; name: (t: T) => string; children: (t: T, handle: ReactNode) => ReactNode; className?: string }) {
  const [ids, setIds] = useState(items.map((i) => i.id))
  const key = items.map((i) => i.id).join()
  useEffect(() => setIds(key ? key.split(',').map(Number) : []), [key])
  const move = (id: number, by: number) => {
    const i = ids.indexOf(id)
    const next = [...ids]
    next.splice(i, 1)
    next.splice(i + by, 0, id)
    setIds(next)
    onOrder(next)
  }
  return (
    <Reorder.Group axis="y" values={ids} onReorder={setIds} className={className}>
      {ids.map((id, i) => {
        const t = items.find((x) => x.id === id)
        return t && <Row key={id} id={id} done={() => ids.join() !== key && onOrder(ids)} up={i > 0 ? () => move(id, -1) : undefined} down={i < ids.length - 1 ? () => move(id, 1) : undefined} name={name(t)}>{(h) => children(t, h)}</Row>
      })}
    </Reorder.Group>
  )
}
function Row({ id, done, up, down, name, children }: { id: number; done: () => void; up?: () => void; down?: () => void; name: string; children: (handle: ReactNode) => ReactNode }) {
  const controls = useDragControls()
  const [held, setHeld] = useState(false)
  return (
    <Reorder.Item value={id} dragListener={false} dragControls={controls} onDragStart={() => setHeld(true)} onDragEnd={() => (setHeld(false), done())} className={cx('relative', held && 'z-10')}>
      {children(
        <span className="flex shrink-0 items-center">
          <span className="flex flex-col">
            <Button look="ghost" className="!size-5" size="sm" icon={ChevronUp} disabled={!up} aria-label={`Move ${name} up`} onClick={up} />
            <Button look="ghost" className="!size-5" size="sm" icon={ChevronDown} disabled={!down} aria-label={`Move ${name} down`} onClick={down} />
          </span>
          <span onPointerDown={(e) => (e.preventDefault(), controls.start(e))} className="cursor-grab touch-none p-1 text-faint hover:text-text active:cursor-grabbing" title="Drag to change the order"><GripVertical className="size-4" /></span>
        </span>,
      )}
    </Reorder.Item>
  )
}
