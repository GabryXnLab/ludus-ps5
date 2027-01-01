"""Bozze, elenco ed esecuzione delle macro del workspace, parte di `Agent`."""

from __future__ import annotations

from . import lan
from .perception import count_x
from .registry import RegistryError

# Usi riusciti di fila (zero fallimenti) prima di promuovere una macro: uno solo potrebbe essere
# fortuna (schermata giusta per caso), tre su azioni diverse nel tempo sono evidenza ragionevole
# senza costare molte azioni sulla PS5 vera. `approve` resta del proprietario, mai esposto.
PROMOTE_AFTER = 3

class ArtifactTools:
    """Usa `workspace`, `perc` e `tool_act` di `Agent`."""

    def tool_artifact_draft(self, kind: str, id: str, body: str) -> str:
        if kind == "macro":
            try:
                if count_x(lan.parse(body)):
                    return "rifiutata: una macro non può contenere X (la regola dell'X vale solo in act)"
            except lan.LanError as e:
                return f"LAN non valida: {e}"
        try:
            rec = self.workspace.draft(kind, id, body)
        except (RegistryError, OSError) as e:
            return f"rifiutata: {e}"
        return f"bozza {rec['id']} v{rec['version']}"

    def tool_artifact_list(self, kind: str | None = None, state: str | None = None) -> str:
        try:
            recs = sorted(self.workspace.find(kind, state), key=lambda r: (r["id"], r["version"]))
        except RegistryError as e:
            return f"registro illeggibile: {e}"
        if not recs:
            return "(nessuno)"
        return "\n".join(
            f"{r['id']} v{r['version']} {r['kind']} {r['state']} {r.get('successes', 0)}/{r.get('failures', 0)}"
            for r in recs)  # fmt: skip

    def tool_macro_run(self, id: str) -> str:
        ws = self.workspace
        try:
            cands = [r for r in ws.find("macro") if r["id"] == id and r["state"] != "retired"]
            if not cands:
                return f"macro {id} non esiste (o è ritirata)"
            rec = max(cands, key=lambda r: r["version"])
            text = ws.read_body(rec)
        except (RegistryError, OSError) as e:
            return f"rifiutata: {e}"
        before = self.perc.scr["id"] if self.perc.scr else "?"
        out = self.tool_act(text.strip())
        after = self.perc.scr["id"] if self.perc.scr else "?"
        ok = self.last_act_ok and after != "?"
        try:
            rec = ws.record_use(id, rec["version"], ok)
            msg = f"macro {id} v{rec['version']}: {'ok' if ok else 'fallita'}"
            if ok and rec["state"] == "draft":
                rec = ws.mark_tested(id, rec["version"], {
                    "kind": "live", "result": "pass", "detail": f"{before}→{after}"})
                msg += ", provata"
            if (rec["state"] == "tested" and rec.get("successes", 0) >= PROMOTE_AFTER
                    and rec.get("failures", 0) == 0):  # fmt: skip
                ws.promote(id, rec["version"])
                msg += ", promossa"
        except (RegistryError, OSError) as e:
            msg = f"macro eseguita ma registro non aggiornato: {e}"
        return f"{msg}\n{out}"
