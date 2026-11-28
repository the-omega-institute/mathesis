#!/usr/bin/env python3
"""Prepare an editable local Lean workspace; this is not a proof checker."""
import hashlib
import json
from pathlib import Path
import re
import sys


def prepare(root, target_id):
    if not re.fullmatch(r"[A-Za-z0-9_-]{1,100}", target_id):
        raise ValueError("Choose one target ID from targets.json")
    registry = json.loads((root / "targets.json").read_text())
    target = registry["targets"][target_id]
    if target["state"] != "ready":
        raise ValueError("This target is not ready for contributions")
    source = (root / "targets" / target_id / "Target.lean").read_bytes()
    if (source.decode() != target["lean"]
            or hashlib.sha256(source).hexdigest() != target["target_digest"]):
        raise ValueError("The registered target and source disagree")
    proof = root / "proofs" / target_id
    proof.mkdir(parents=True, exist_ok=True)
    solution = proof / "Solution.lean"
    if not solution.exists():
        solution.write_text("import Target\n\ntheorem wishpool_solution : wishpool_target_prop := by\n  sorry\n")
    workspace = root / ".proof-work" / target_id
    workspace.mkdir(parents=True, exist_ok=True)
    for name in ["lean-toolchain", "lake-manifest.json"]:
        (workspace / name).write_bytes((root / "environment" / name).read_bytes())
    (workspace / "Target.lean").write_bytes(source)
    modules = {"Solution": solution}
    helpers = proof / "Modules"
    if helpers.exists():
        for helper in helpers.iterdir():
            name = helper.name if helper.is_dir() else helper.stem
            if (not re.fullmatch(r"[A-Za-z_][A-Za-z0-9_]{0,63}", name)
                    or name in {"Target", "Solution", "Challenge"}
                    or (not helper.is_dir() and helper.suffix != ".lean")):
                raise ValueError("Use ordinary Lean module names for helper files")
            if name in modules:
                raise ValueError("Colliding helper module roots")
            modules[name] = helper
    lakefile = (root / "environment" / "lakefile.toml").read_text()
    for name, path in sorted(modules.items()):
        link = workspace / path.name
        if link.is_symlink():
            if link.resolve() != path.resolve():
                raise ValueError("Workspace module points somewhere else")
        elif link.exists():
            raise ValueError("Workspace has a regular module file; preserve your edits before preparing again")
        else:
            link.symlink_to(path.resolve(), target_is_directory=path.is_dir())
        lakefile += f'\n[[lean_lib]]\nname = "{name}"\n'
    lakefile += '\n[[lean_lib]]\nname = "Target"\n'
    (workspace / "lakefile.toml").write_text(lakefile)
    print(f"Edit {solution.relative_to(root)}; workspace edits follow the same file.")
    print(f"cd {workspace.relative_to(root)}")
    print("lake exe cache get")
    print("lake build Solution")
    print("Open this workspace in VS Code with the Lean 4 extension.")
    print("After adding a new helper root, run the preparation command again.")
    print("Commit only Solution.lean and Modules helpers. Local compilation is not the independent CI receipt.")
    return workspace


if __name__ == "__main__":
    if len(sys.argv) != 2:
        sys.exit("usage: python3 tools/prepare-proof.py TARGET_ID")
    prepare(Path(__file__).resolve().parents[1], sys.argv[1])
