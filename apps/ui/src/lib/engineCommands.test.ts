/** The names and arguments both hosts are called with exist on the Rust side. */
import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { describe, expect, it } from "vitest";

/** Source text without its comments, as code that is commented out does nothing. */
const withoutComments = (source: string) => source.replace(/\/\*[\s\S]*?\*\//g, "").replace(/(^|\s)\/\/.*$/gm, "$1");
const read = (path: string) => withoutComments(readFileSync(resolve(__dirname, "../../../..", path), "utf8"));
const camelCase = (name: string) => name.replace(/_(\w)/g, (_, letter: string) => letter.toUpperCase());

/** Parameters of the `pub fn`s that follow `attribute`, by function name. */
function rustFunctions(path: string, attribute: string): Map<string, { name: string; type: string }[]> {
  const functions = new Map<string, { name: string; type: string }[]>();
  for (const [, name, parameters] of read(path).matchAll(new RegExp(`${attribute}\\s*(?:#\\[.*\\]\\s*)*pub (?:async )?fn (\\w+)\\(([^)]*)\\)`, "g"))) {
    functions.set(
      name!,
      [...parameters!.matchAll(/(\w+): ([^,<]+(?:<[^>]*>)?)/g)].map(([, parameter, type]) => ({ name: parameter!, type: type!.trim() })),
    );
  }
  return functions;
}

it("does not count code that is commented out", () => {
  const source = ["commands::open,", "// commands::save,", "commands::close, // commands::list,", "/* commands::cancel,", "*/ commands::export,"].join("\n");
  expect(withoutComments(source).match(/\w+(?=,)/g)).toEqual(["open", "close", "export"]);
});

describe("desktop commands", () => {
  const commands = rustFunctions("apps/desktop/src-tauri/src/commands.rs", "#\\[tauri::command\\]");
  const registered = new Set([...read("apps/desktop/src-tauri/src/lib.rs").matchAll(/commands::(\w+),/g)].map(([, name]) => name));
  const invocations = [...read("packages/engine-api/src/native.ts").matchAll(/invoke(?:<[^>]*>)?\("(\w+)"(?:, \{ (.*) \})?\)/g)].map(([, name, passed]) => ({
    name: name!,
    passed: (passed ?? "").split(/, (?=\w+(?:,|:|$))/).flatMap((argument) => /^\w+/.exec(argument)?.[0] ?? []),
  }));

  it("finds every call", () => {
    expect(invocations.length).toBe(read("packages/engine-api/src/native.ts").match(/\binvoke[<(]/g)!.length);
    expect(invocations.map((i) => i.name)).toEqual(expect.arrayContaining(["project_version", "recipe_version", "open_project"]));
  });

  it.each(invocations)("$name is registered and gets its arguments", ({ name, passed }) => {
    expect(registered).toContain(name);
    const parameters = commands.get(name)!.filter((p) => !/^(tauri::)?(AppHandle|State|Window|WebviewWindow)/.test(p.type));
    expect(new Set(passed)).toEqual(new Set(parameters.map((p) => camelCase(p.name))));
  });
});

describe("web engine calls", () => {
  const functions = rustFunctions("crates/worldwasm/src/lib.rs", "#\\[wasm_bindgen\\]");
  const called = [...read("packages/engine-api/src/wasm.ts").matchAll(/this\.(?:json|call)(?:<[^(]*>)?\("(\w+)"/g)].map(([, name]) => name!);

  it.each(called)("%s is exported", (name) => {
    expect(functions.has(name)).toBe(true);
  });
  it("finds the version checks", () => {
    expect(called).toEqual(expect.arrayContaining(["project_version", "recipe_version", "project_file"]));
  });
});
