import { invoke } from "@tauri-apps/api/core";
import { useEffect, useState } from "react";

type Pack = { id: string; name: string; bytes: number; license: string; reason: string; installed: boolean; active: boolean };

export function ModelCatalog({ disabled }: { disabled: boolean }) {
  const [packs, setPacks] = useState<Pack[]>([]);
  const [busy, setBusy] = useState(false);
  const [status, setStatus] = useState("");
  const load = async () => setPacks((await invoke<{ packs: Pack[] }>("catalog")).packs);
  useEffect(() => { void load().catch(e => setStatus(String(e))); }, []);
  async function manage(id: string, action: string) {
    setBusy(true);
    setStatus(action === "install" ? "Preparing and testing model…" : "");
    try {
      await invoke("manage_pack", { id, action });
      setStatus(action === "remove" ? "Model removed." : "Model ready.");
    } catch (error) { setStatus(String(error)); }
    finally { setBusy(false); await load().catch(e => setStatus(String(e))); }
  }
  const active = packs.find(p => p.active);
  return <article><strong>Active model</strong><p>{active?.name ?? "Bundled Qwen3 0.6B"}</p>
    {active && <button disabled={disabled || busy} onClick={() => void manage("", "bundled")}>Use bundled model</button>}
    <details><summary>Optional models</summary>
      {packs.map(p => <div key={p.id}><p><strong>{p.name}</strong> · {Math.ceil(p.bytes / 1e6)} MB</p>
        {p.reason ? <small>{p.reason}</small> :
          <button disabled={disabled || busy || p.active} onClick={() => void manage(p.id, "install")}>
            {p.active ? "Active" : p.installed ? "Test and activate" : "Download and test"}
          </button>}
        {p.installed && <button disabled={disabled || busy} onClick={() => void manage(p.id, "remove")}>Remove</button>}
      </div>)}
    </details><p role="status">{status}</p>
  </article>;
}
