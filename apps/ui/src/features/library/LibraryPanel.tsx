import type { ProjectInfo, SavedProject, VersionCheck } from "@terraforge/engine-api";
import { useCallback, useEffect, useRef, useState } from "react";
import { flushSync } from "react-dom";
import { Modal } from "../../components/Modal";
import { Section } from "../../components/controls";
import { engine } from "../../engine";
import { attempt, runJob } from "../../lib/jobs";
import { useStore } from "../../store";
import { adoptProject, openFinished } from "../timeline/actions";
import { saveCurrentProject } from "./actions";
import { type ProjectSource, unmatchedNotes, VersionNotice } from "./VersionNotice";

/** A project made with another engine version, waiting for the user to agree to rebuild it. */
interface PendingOpen {
  check: VersionCheck;
  source: ProjectSource;
  /** Resolves to whether the project was opened. */
  open: () => Promise<boolean>;
  download: () => void;
}

export function LibraryPanel() {
  const project = useStore((s) => s.project);
  const jobRunning = useStore((s) => s.job !== null);
  const pushToast = useStore((s) => s.pushToast);
  const [items, setItems] = useState<SavedProject[] | null>(null);
  const [recipeOpen, setRecipeOpen] = useState(false);
  const [recipe, setRecipe] = useState("");
  const [confirmDelete, setConfirmDelete] = useState<SavedProject | null>(null);
  const [pendingOpen, setPendingOpen] = useState<PendingOpen | null>(null);
  const [checking, setChecking] = useState(false);
  const checkRunning = useRef(false);
  const shown = useRef(false);
  const busy = jobRunning || checking;
  const inBrowser = engine.downloadProject !== undefined;

  const refresh = useCallback(async () => {
    setItems((await attempt("Library", () => engine.listProjects())) ?? []);
  }, []);

  useEffect(() => {
    void refresh();
  }, [refresh]);

  useEffect(() => {
    shown.current = true;
    return () => {
      shown.current = false;
    };
  }, []);

  const adopt = async (opening: Promise<ProjectInfo | null>): Promise<boolean> => {
    const p = await opening;
    if (p) await adoptProject(p);
    return p !== null;
  };

  /**
   * Opens at once when the engine version matches, else asks first. Leaving the panel drops the
   * request, whatever the version: a project that opens later would replace the one in use.
   */
  const openChecked = async (label: string, readVersion: () => Promise<VersionCheck>, pending: Omit<PendingOpen, "check">) => {
    if (!shown.current || checkRunning.current) return;
    checkRunning.current = true;
    const opener = document.activeElement;
    setChecking(true);
    const check = await attempt(label, readVersion);
    checkRunning.current = false;
    if (!shown.current) return;
    flushSync(() => setChecking(false));
    // A disabled button loses focus, and the notice returns focus to where it was.
    if (document.activeElement === document.body && opener instanceof HTMLElement) opener.focus();
    if (!check) return;
    if (check.relation !== "same") {
      setPendingOpen({ check, ...pending });
      return;
    }
    if ((await pending.open()) && check.unmatchedChronicles > 0) pushToast("info", unmatchedNotes(check.unmatchedChronicles));
  };

  const open = async (path: string, from: "library" | "dialog") => {
    const fromBrowser: ProjectSource = { kind: from === "library" ? "browserLibrary" : "pickedFile" };
    await openChecked("Open project", () => engine.projectVersion(path), {
      source: inBrowser ? fromBrowser : { kind: "file", path },
      open: () => adopt(runJob("other", "Open project", (onP) => engine.openProject(path, onP))),
      download: () => void attempt("Download project", async () => engine.downloadProject?.(path)),
    });
  };

  const save = async () => {
    if (await saveCurrentProject()) await refresh();
  };

  const remove = async (item: SavedProject) => {
    setConfirmDelete(null);
    await attempt("Delete project", () => engine.deleteProject(item.path));
    await refresh();
  };

  const copyRecipe = async () => {
    if (!project) return;
    const r = await attempt("Recipe", () => engine.recipe(project.id));
    if (!r) return;
    try {
      await navigator.clipboard.writeText(r);
      pushToast("success", "Recipe copied to the clipboard");
    } catch {
      setRecipe(r);
      setRecipeOpen(true);
    }
  };

  const openRecipeDialog = async () => {
    let text = "";
    try {
      text = await navigator.clipboard.readText();
    } catch {
      /* clipboard permission denied: paste manually */
    }
    setRecipe(text.trim());
    setRecipeOpen(true);
  };

  const fromRecipe = async () => {
    // Closed at once, so that focus is back on the panel before its buttons are disabled.
    flushSync(() => setRecipeOpen(false));
    const text = recipe.trim();
    await openChecked("Recipe", () => engine.recipeVersion(text), {
      source: { kind: "recipe" },
      open: () => adopt(runJob("history", "Rebuild from recipe", (onP) => engine.projectFromRecipe(text, onP))),
      download: () => {},
    });
  };

  const openFile = async () => {
    const path = await attempt("Open dialog", () => engine.pickOpenPath([{ name: "Terracana project", extensions: ["terracana", "terraforge"] }]));
    if (!path) return;
    // The file chooser does not block the page, so another project may be opening by now.
    if (checkRunning.current) pushToast("info", "The file was not opened, because another project is still being read. Open it again when that is done.");
    else await open(path, "dialog");
  };

  return (
    <div>
      <Section title="Current project">
        {project ? (
          <>
            <p className="hint">
              <strong>{project.name}</strong> · seed <code>{project.config.seed}</code> · {project.branches.length} branch(es) ·{" "}
              {project.branches.reduce((n, b) => n + b.worlds.length, 0)} finished world(s)
            </p>
            {project.branches.some((b) => b.worlds.length > 0) && (
              <ul className="finished-list">
                {project.branches.flatMap((b) =>
                  b.worlds.map((w) => (
                    <li key={w.worldId}>
                      <span>
                        {b.name} @ {w.timeMyr} Myr{w.pending ? <span className="hint"> · saved, rebuilt on open</span> : null}
                      </span>
                      <button className="small" disabled={busy} onClick={() => void openFinished(w.worldId, b.id, w.timeMyr, w.pending)}>
                        {w.pending ? "Rebuild" : "Open"}
                      </button>
                    </li>
                  )),
                )}
              </ul>
            )}
            <div className="row gap wrap">
              <button onClick={() => void save()} disabled={busy}>
                Save
              </button>
              <button onClick={() => void copyRecipe()}>Copy recipe</button>
            </div>
          </>
        ) : (
          <p className="hint">No project open.</p>
        )}
        <div className="row gap wrap top-gap">
          <button onClick={() => void openRecipeDialog()} disabled={busy}>
            Open from recipe…
          </button>
          <button onClick={() => void openFile()} disabled={busy}>
            Open file…
          </button>
        </div>
        <p className="hint" role="status">
          {checking && "Reading the project…"}
        </p>
      </Section>

      <Section
        title="Library"
        actions={
          <button className="small" onClick={() => void refresh()}>
            Refresh
          </button>
        }
      >
        {items === null && <p className="hint">Loading…</p>}
        {items?.length === 0 && <p className="hint">No saved projects yet.</p>}
        <ul className="library">
          {items?.map((it) => (
            <li key={it.path} className={project?.id === it.id ? "current" : ""}>
              <div className="thumb">{it.thumbnail ? <img src={it.thumbnail} alt="" /> : <span>🌐</span>}</div>
              <div className="meta">
                <strong>{it.name}</strong>
                <span className="muted small">{new Date(it.modified).toLocaleString()}</span>
                <span className="muted small path" title={it.path}>
                  {it.path}
                </span>
              </div>
              <div className="actions">
                <button className="small" disabled={busy} onClick={() => void open(it.path, "library")}>
                  Open
                </button>
                <button className="small danger" disabled={busy} onClick={() => setConfirmDelete(it)}>
                  Delete
                </button>
              </div>
            </li>
          ))}
        </ul>
      </Section>

      {confirmDelete && (
        <Modal
          title="Delete project"
          onClose={() => setConfirmDelete(null)}
          footer={
            <>
              <button onClick={() => setConfirmDelete(null)}>Cancel</button>
              <button className="danger" disabled={busy} onClick={() => void remove(confirmDelete)}>
                Delete
              </button>
            </>
          }
        >
          <p>
            Delete “<strong>{confirmDelete.name}</strong>”? This removes <code>{confirmDelete.path}</code>.
          </p>
        </Modal>
      )}

      {pendingOpen && (
        <VersionNotice
          check={pendingOpen.check}
          source={pendingOpen.source}
          inBrowser={inBrowser}
          busy={busy}
          onCancel={() => setPendingOpen(null)}
          onDownload={pendingOpen.download}
          onOpen={() => {
            setPendingOpen(null);
            void pendingOpen.open();
          }}
        />
      )}

      {recipeOpen && (
        <Modal
          title="Recipe"
          onClose={() => setRecipeOpen(false)}
          footer={
            <>
              <button onClick={() => setRecipeOpen(false)}>Close</button>
              <button className="primary-inline" disabled={!recipe.trim()} onClick={() => void fromRecipe()}>
                Open from recipe
              </button>
            </>
          }
        >
          <p className="hint">A recipe holds the config, seed and branch operations. It recreates the world exactly in the engine version that made it.</p>
          <textarea aria-label="Recipe" className="recipe" value={recipe} onChange={(e) => setRecipe(e.target.value)} rows={8} spellCheck={false} />
        </Modal>
      )}
    </div>
  );
}
