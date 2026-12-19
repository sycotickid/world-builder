/** Stand-in for the wasm-bindgen glue, loaded by the engine worker in tests. */
export const calls: string[] = [];
let pending = 0;

export async function initialize(): Promise<void> {}
export default initialize;

export function set_cancel_buffer(): void {}

export function engine_info(): string {
  return JSON.stringify({ version: "test" });
}

export function queue_detail(count: number): void {
  pending = count;
}

export function detail_step(): boolean {
  calls.push("detail_step");
  pending = Math.max(0, pending - 1);
  return pending > 0;
}

export function ping(): string {
  calls.push("ping");
  return "pong";
}
