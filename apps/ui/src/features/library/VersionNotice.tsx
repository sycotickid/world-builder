import type { VersionCheck } from "@terraforge/engine-api";
import { Modal } from "../../components/Modal";

/** What the user is opening, which decides what saving does to it. */
export type ProjectSource =
  | { kind: "file"; path: string }
  /** A project in the browser's library, which has no file the user could copy. */
  | { kind: "browserLibrary" }
  /** A recipe or a file picked in the browser: saving makes a new library entry. */
  | { kind: "original" };

/** Asks before a project from another engine version is opened, because it is rebuilt differently. */
export function VersionNotice({
  check,
  source,
  busy,
  onOpen,
  onCancel,
  onDownload,
}: {
  check: VersionCheck;
  source: ProjectSource;
  busy: boolean;
  onOpen: () => void;
  onCancel: () => void;
  onDownload: () => void;
}) {
  return (
    <Modal
      title="Made with another engine version"
      onClose={onCancel}
      footer={
        <>
          <button onClick={onCancel}>Cancel</button>
          {source.kind === "browserLibrary" && <button onClick={onDownload}>Download a copy</button>}
          <button className="primary-inline" disabled={busy} onClick={onOpen}>
            Open and rebuild
          </button>
        </>
      }
    >
      <p className="wrap-anywhere">
        {check.fileVersion ? (
          <>
            This project was saved with engine <strong>{check.fileVersion}</strong>. This app has engine <strong>{check.engineVersion}</strong>.
          </>
        ) : (
          <>
            This project does not say which engine version it was saved with. This app has engine <strong>{check.engineVersion}</strong>.
          </>
        )}
      </p>
      {check.relation === "newer" && (
        <p className="warn">The project is newer than this app. Update the app first if you can: this version ignores settings it does not know, and saving would drop them.</p>
      )}
      <p>
        A project stores settings and history steps, not the terrain itself, so opening it builds the world again. Coastlines, terrain, rivers, lakes, climate and settlements may come out
        different, and the world as it was saved cannot be shown here.
      </p>
      <p>
        Your pins, labels and chronicle notes are kept, but they are not matched to the new terrain: pins stay at their coordinates, and renamed places may turn out to be different ones.
      </p>
      <p className="wrap-anywhere">
        {source.kind === "original" ? (
          "Saving adds a new project to the library. What you opened is not changed."
        ) : (
          <>
            Nothing is written until you save, and saving replaces the old project. To keep the project as it is, first{" "}
            {source.kind === "file" ? (
              <>
                make a copy of <code>{source.path}</code>.
              </>
            ) : (
              "download a copy."
            )}
          </>
        )}
      </p>
    </Modal>
  );
}
