import type { KeyboardEvent } from "react";

/**
 * Props that make a non-button element (list row, strip) clickable from the keyboard as well:
 * focusable, announced as a button, activated with Enter/Space. Keys from nested controls are ignored.
 */
export function clickable(fn: () => void, pressed?: boolean) {
  return {
    role: "button" as const,
    tabIndex: 0,
    "aria-pressed": pressed,
    onClick: fn,
    onKeyDown: (e: KeyboardEvent) => {
      if (e.target !== e.currentTarget) return;
      if (e.key === "Enter" || e.key === " ") {
        e.preventDefault();
        fn();
      }
    },
  };
}
