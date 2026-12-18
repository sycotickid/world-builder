import type { StateCreator } from "zustand";
import type { AppState } from "./types";

/** A slice creator with access to the whole store. */
export type Slice<T> = StateCreator<AppState, [], [], T>;
