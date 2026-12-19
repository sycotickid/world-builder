import type { SavedProject } from "@terraforge/engine-api";
import { useCallback, useEffect, useState } from "react";
import { Modal } from "../../components/Modal";
import { Section } from "../../components/controls";
import { engine } from "../../engine";
import { attempt, runJob } from "../../lib/jobs";
import { useStore } from "../../store";
import { adoptProject, openFinished } from "../timeline/actions";

export function LibraryPanel() {
  const project = useStore((s) => s.project);
  const busy = useStore((s) => s.job !== null);
  const pushToast = useStore((s) => s.pushToast);
  const [items, setItems] = useState<SavedProject[] | null>(null);
  const [recipeOpen, setRecipeOpen] = useState(false);
  const [recipe, setRecipe] = useState("");
  const [confirmDelete, setConfirmDelete] = useState<SavedProject | null>(null);

  const refresh = useCallback(async () => {
    setItems((await attempt("Library", () => engine.listProjects())) ?? []);
  }, []);

  useEffect(() => {
    void refresh();
  }, [refresh]);

  const open = async (path: string) => {
    const p = await runJob("other", "Open project", (onP) => engine.openProject(path, onP));
    if (p) await adoptProject(p);
  };

  const save = async () => {
    if (!project) return;
    const s = await attempt("Save project", () => engine.saveProject(project.id));
    if (s) {
      pushToast("success", `Saved ${s.name}`);
      await refresh();
    }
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
    setRecipeOpen(false);
    const p = await runJob("history", "Rebuild from recipe", (onP) => engine.projectFromRecipe(recipe.trim(), onP));
    if (p) await adoptProject(p);
  };

  const openFile = async () => {
    const path = await attempt("Open dialog", () => engine.pickOpenPath([{ name: "Terracana project", extensions: ["terracana", "terraforge"] }]));
    if (path) await open(path);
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
                <button className="small" disabled={busy} onClick={() => void open(it.path)}>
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
          <p className="hint">A recipe recreates the world exactly: config, seed and branch operations.</p>
          <textarea aria-label="Recipe" className="recipe" value={recipe} onChange={(e) => setRecipe(e.target.value)} rows={8} spellCheck={false} />
        </Modal>
      )}
    </div>
  );
}
