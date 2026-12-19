import { type PointerEvent as ReactPointerEvent, useEffect, useRef } from "react";

/**
 * Pointer-drag handler for resize handles. Returns an `onPointerDown` handler; while dragging,
 * `onMove(dx, dy, start)` gets the offset from the press point and the value `getStart()` returned
 * at press time. Listeners are removed on pointerup, pointercancel, lost capture and unmount.
 */
export function useDragResize<T>(onMove: (dx: number, dy: number, start: T) => void, getStart: () => T): (e: ReactPointerEvent) => void {
  const stop = useRef<(() => void) | null>(null);
  const move = useRef(onMove);
  move.current = onMove;
  useEffect(() => () => stop.current?.(), []);

  return (e: ReactPointerEvent) => {
    if (e.button !== 0) return;
    e.preventDefault();
    stop.current?.();
    const x0 = e.clientX;
    const y0 = e.clientY;
    const start = getStart();
    const target = e.currentTarget as Element;
    const id = e.pointerId;
    try {
      target.setPointerCapture(id);
    } catch {
      // capture unsupported (synthetic events); window listeners still work
    }
    const onPointerMove = (ev: PointerEvent) => move.current(ev.clientX - x0, ev.clientY - y0, start);
    const end = () => {
      window.removeEventListener("pointermove", onPointerMove);
      window.removeEventListener("pointerup", end);
      window.removeEventListener("pointercancel", end);
      target.removeEventListener("lostpointercapture", end);
      stop.current = null;
    };
    window.addEventListener("pointermove", onPointerMove);
    window.addEventListener("pointerup", end);
    window.addEventListener("pointercancel", end);
    target.addEventListener("lostpointercapture", end);
    stop.current = end;
  };
}
