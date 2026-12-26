/** A project from another engine version is opened only after the user agrees to rebuild it. */
import type { SavedProject, VersionCheck } from "@terraforge/engine-api";
import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import { setEngine } from "../../engine";
import { useStore } from "../../store";
import { flush, project, TestEngine } from "../../test/fakeEngine";
import { LibraryPanel } from "./LibraryPanel";

(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;

const PATH = "/library/old.terracana";
const saved: SavedProject = { id: "old", name: "Old world", path: PATH, modified: "2026-12-01T00:00:00Z", thumbnail: null };
const older: VersionCheck = { fileVersion: "0.16.9", engineVersion: "0.16.17", relation: "older", unmatchedChronicles: 0 };

let container: HTMLDivElement;
let root: Root;
let calls: string[];
let engine: TestEngine;

const dialog = () => container.querySelector<HTMLElement>('[role="dialog"]');

async function press(label: string, within: ParentNode = container): Promise<void> {
  const button = Array.from(within.querySelectorAll("button")).find((b) => b.textContent === label);
  if (!button) throw new Error(`There is no "${label}" button.`);
  await act(async () => {
    button.click();
    await flush();
  });
}

const libraryRow = () => container.querySelector(".library li")!;

async function show(check: VersionCheck): Promise<void> {
  engine.projectVersion = async () => check;
  engine.recipeVersion = async () => check;
  await act(async () => {
    root.render(<LibraryPanel />);
    await flush();
  });
}

async function openRecipe(recipe: string): Promise<void> {
  await press("Open from recipe…");
  const text = container.querySelector<HTMLTextAreaElement>("textarea.recipe")!;
  await act(async () => {
    Object.getOwnPropertyDescriptor(HTMLTextAreaElement.prototype, "value")!.set!.call(text, recipe);
    text.dispatchEvent(new Event("input", { bubbles: true }));
  });
  await press("Open from recipe");
}

beforeEach(() => {
  calls = [];
  engine = new TestEngine();
  engine.listProjects = async () => [saved];
  engine.openProject = async (path) => {
    calls.push(`open:${path}`);
    return project("p2");
  };
  engine.projectFromRecipe = async (recipe) => {
    calls.push(`recipe:${recipe}`);
    return project("p2");
  };
  engine.saveProject = async (id) => {
    calls.push(`save:${id}`);
    return saved;
  };
  engine.pickOpenPath = async () => "/elsewhere/picked.terracana";
  engine.getTimeline = async () => ({ branchId: 0, metrics: [], markers: [], startMyr: 0, endMyr: 0 });
  setEngine(engine);
  useStore.setState({ project: project("p1"), world: null, worldKind: null, job: null, toasts: [] });
  container = document.createElement("div");
  document.body.append(container);
  root = createRoot(container);
});

afterEach(() => {
  act(() => root.unmount());
  container.remove();
});

describe("opening a project from another engine version", () => {
  it("names both versions and waits, then opens without saving", async () => {
    await show(older);
    await press("Open", libraryRow());
    expect(dialog()?.textContent).toContain("saved with engine 0.16.9");
    expect(dialog()?.textContent).toContain("This app has engine 0.16.17");
    expect(dialog()?.textContent).toContain(`make a copy of ${PATH}`);
    expect(calls).toEqual([]);
    await press("Open and rebuild");
    expect(dialog()).toBeNull();
    expect(calls).toEqual([`open:${PATH}`]);
    expect(useStore.getState().project?.id).toBe("p2");
  });

  it("leaves the open project alone on Cancel", async () => {
    await show(older);
    await press("Open", libraryRow());
    await press("Cancel");
    expect(dialog()).toBeNull();
    expect(calls).toEqual([]);
    expect(useStore.getState().project?.id).toBe("p1");
  });

  it("opens a project of the same version at once", async () => {
    await show({ ...older, fileVersion: "0.16.17", relation: "same" });
    await press("Open", libraryRow());
    expect(dialog()).toBeNull();
    expect(calls).toEqual([`open:${PATH}`]);
  });

  it("suggests an update for a newer project only", async () => {
    await show({ ...older, fileVersion: "0.17.0", relation: "newer" });
    await press("Open", libraryRow());
    expect(dialog()?.textContent).toContain("Update the app first");
    await press("Cancel");
    await show(older);
    await press("Open", libraryRow());
    expect(dialog()?.textContent).not.toContain("Update the app first");
  });

  it("says so when the file names no version", async () => {
    await show({ ...older, fileVersion: null, relation: "unknown" });
    await press("Open", libraryRow());
    expect(dialog()?.textContent).toContain("does not say which engine version");
    await press("Open and rebuild");
    expect(calls).toEqual([`open:${PATH}`]);
  });

  it("asks for a file from the open dialog too", async () => {
    await show(older);
    await press("Open file…");
    expect(dialog()?.textContent).toContain("make a copy of /elsewhere/picked.terracana");
    expect(calls).toEqual([]);
  });

  it("asks for a recipe too, which saving never changes", async () => {
    await show(older);
    await openRecipe(" TF1.abc ");
    expect(dialog()?.textContent).toContain("What you opened is not changed");
    expect(calls).toEqual([]);
    await press("Open and rebuild");
    expect(calls).toEqual(["recipe:TF1.abc"]);
  });

  it("mentions pins and notes for projects only, as recipes have none", async () => {
    await show(older);
    await press("Open", libraryRow());
    expect(dialog()?.textContent).toContain("Your pins, labels and chronicle notes are kept");
    await press("Cancel");
    await openRecipe("TF1.abc");
    expect(dialog()?.textContent).not.toContain("pins");
  });

  it("says when notes cannot be shown", async () => {
    await show({ ...older, unmatchedChronicles: 2 });
    await press("Open", libraryRow());
    expect(dialog()?.textContent).toContain("Chronicle names and notes of 2 worlds cannot be shown");
    await press("Cancel");
    await show(older);
    await press("Open", libraryRow());
    expect(dialog()?.textContent).not.toContain("cannot be shown, because");
  });

  it("describes the dialog with its text", async () => {
    await show(older);
    await press("Open", libraryRow());
    const description = document.getElementById(dialog()!.getAttribute("aria-describedby")!);
    expect(description?.textContent).toContain("saved with engine 0.16.9");
  });

  it("reads the version once on a double click and shows that it is working", async () => {
    await show({ ...older, relation: "same" });
    let answer = (_: VersionCheck) => {};
    let reads = 0;
    engine.projectVersion = () => {
      reads++;
      return new Promise((resolve) => (answer = resolve));
    };
    const open = libraryRow().querySelector("button")!;
    await act(async () => {
      open.click();
      open.click();
    });
    expect(open.disabled).toBe(true);
    expect(container.querySelector('[role="status"]')?.textContent).toBe("Reading the project…");
    await act(async () => {
      answer({ ...older, relation: "same" });
      await flush();
    });
    expect(reads).toBe(1);
    expect(calls).toEqual([`open:${PATH}`]);
    expect(open.disabled).toBe(false);
    expect(container.querySelector('[role="status"]')?.textContent).toBe("");
    expect(useStore.getState().toasts.filter((toast) => toast.text.includes("Busy"))).toEqual([]);
  });

  /** Holds version checks back until the returned function answers them. */
  function holdChecks(): (check: VersionCheck) => Promise<void> {
    let answer = (_: VersionCheck) => {};
    engine.projectVersion = (path) => {
      calls.push(`check:${path}`);
      return new Promise((resolve) => (answer = resolve));
    };
    return (check) =>
      act(async () => {
        answer(check);
        await flush();
      });
  }

  it.each(["same", "older"] as const)("drops the request when the panel is left during the check (%s version)", async (relation) => {
    await show(older);
    const answer = holdChecks();
    await press("Open", libraryRow());
    act(() => root.render(<p>Another tab</p>));
    await answer({ ...older, relation });
    act(() => root.render(<LibraryPanel />));
    expect(dialog()).toBeNull();
    expect(calls).toEqual([`check:${PATH}`]);
    expect(useStore.getState().project?.id).toBe("p1");
  });

  it("says so when a file is picked while another project is read", async () => {
    await show(older);
    const answer = holdChecks();
    let pick = (_: string) => {};
    engine.pickOpenPath = () => new Promise((resolve) => (pick = resolve));
    await press("Open file…");
    await press("Open", libraryRow());
    await act(async () => {
      pick("/elsewhere/picked.terracana");
      await flush();
    });
    expect(useStore.getState().toasts.map((toast) => toast.text)).toContainEqual(expect.stringContaining("The file was not opened"));
    await answer({ ...older, relation: "same" });
    expect(calls).toEqual([`check:${PATH}`, `open:${PATH}`]);
  });

  it("returns focus to the button after the check and after the notice", async () => {
    await show(older);
    const answer = holdChecks();
    const button = libraryRow().querySelector("button")!;
    button.focus();
    await press("Open", libraryRow());
    // Browsers take focus from a button that is disabled.
    button.blur();
    expect(document.activeElement).toBe(document.body);
    await answer(older);
    expect(dialog()!.contains(document.activeElement)).toBe(true);
    await press("Cancel");
    expect(document.activeElement).toBe(button);
  });

  it("says when a project of the same version has notes that cannot be shown", async () => {
    const mentions = () => useStore.getState().toasts.filter((toast) => toast.text.includes("notes of one world cannot be shown"));
    await show({ ...older, relation: "same" });
    await press("Open", libraryRow());
    expect(mentions()).toHaveLength(0);
    await show({ ...older, relation: "same", unmatchedChronicles: 1 });
    await press("Open", libraryRow());
    expect(calls).toEqual([`open:${PATH}`, `open:${PATH}`]);
    expect(mentions()).toHaveLength(1);
  });

  it("shows why a file cannot be read instead of opening it", async () => {
    await show(older);
    engine.projectVersion = async () => {
      throw new Error("update the app to open it");
    };
    await press("Open", libraryRow());
    expect(dialog()).toBeNull();
    expect(calls).toEqual([]);
    expect(useStore.getState().toasts.some((t) => t.text.includes("update the app to open it"))).toBe(true);
  });
});

describe("in the browser, where the library is not a folder", () => {
  beforeEach(() => {
    (engine as { downloadProject?: (path: string) => Promise<void> }).downloadProject = async (path) => void calls.push(`download:${path}`);
  });

  it("offers a copy of a library project and stays open", async () => {
    await show(older);
    await press("Open", libraryRow());
    await press("Download a copy");
    expect(calls).toEqual([`download:${PATH}`]);
    expect(dialog()).not.toBeNull();
  });

  it("suggests a reload for a newer project, as there is no app to update", async () => {
    await show({ ...older, fileVersion: "0.17.0", relation: "newer" });
    await press("Open", libraryRow());
    expect(dialog()?.textContent).toContain("Reload the page first");
    expect(dialog()?.textContent).not.toContain("Update the app");
  });

  it("offers no copy of a picked file, which saving never changes", async () => {
    await show(older);
    await press("Open file…");
    expect(dialog()?.textContent).toContain("What you opened is not changed");
    expect(dialog()?.textContent).not.toContain("Download a copy");
  });
});
