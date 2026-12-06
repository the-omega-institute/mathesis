"""Materialize a synthetic paper contribution from the upstream verifier's published D5 fixture."""
import hashlib
import json
from pathlib import Path
import subprocess
import sys

checker, revision, selected_ref, output, checkout = sys.argv[1:]
output = Path(output).resolve()
checkout = Path(checkout).resolve()
topic = output / "topic"
topic.mkdir(parents=True)
library = json.loads((checkout / "infra/verifier/library-proof.json").read_text())
name = "fixture/paper"
target_id = "library-demo"
target = library["target"]
source = "Synthetic engineering fixture. No contribution credit. For all real y and b, completing the square gives -y²/2 + b*y = -(y-b)²/2 + b²/2.\n"
def hash_text(s):
    return hashlib.sha256(s.encode()).hexdigest()
def packed(value):
    return json.dumps(value,ensure_ascii=False,sort_keys=True,indent=2)+"\n"
def save(path, text):
    path = topic / path
    path.parent.mkdir(parents=True,exist_ok=True)
    path.write_text(text)
def git(*args):
    return subprocess.check_output(["git","-C",topic,"-c","user.name=Fixture","-c","user.email=fixture@example.invalid",*args],text=True).strip()
def commit(message):
    git("add",".")
    git("commit","-qm",message)
    return git("rev-parse","HEAD")

git("init","-q","-b","main")
save("source.md",source)
source_commit=commit("Synthetic upstream theorem source")
subprocess.run([checker,"paper-init",topic,name,"main",revision,"mathlib","--fork-precheck"],check=True)
registry=json.loads((topic/"lean/targets.json").read_text())
original={"revision":source_commit,"path":"source.md","sha256":hash_text(source),"locator":"Complete synthetic statement","authors":["Engineering fixture"],"prior_credit":"No contribution credit. Synthetic example of the upstream verifier."}
scope={"source_sha256":hash_text(source),"target_digest":hash_text(target),"preparer":"synthetic-proposal-fixture","reviewer":"synthetic-audit-fixture","domains":"The variables y and b range over all real numbers.","boundary_cases":"The real variables can be zero or equal.","nonvacuity":"There are real arguments with distinct values.","dependencies":"Mathlib real arithmetic and equality.","correspondence":{"reviewer":"synthetic-audit-fixture","source_statement":source,"definitions":"The square and division are the real operations.","hypotheses":"There are no additional constraints on the two real arguments.","conclusion":"Complete the square to obtain the displayed equality.","correspondence":"Both the synthetic source and the target quantify over the same two real arguments.","scope":"Synthetic engineering fixture without publication or contributor credit."}}
row={"kind":"written-result","state":"ready","source":original,"target_digest":hash_text(target),"reading":{l:{"title":"Completing a square","statement":source,"value":"It exercises the resolver and the existing kernel verifier."} for l in ("en","zh")},"review":scope.copy()}
proposal={"schema":"mathesis.paper-target-proposal.v1","repository":name,"target_id":target_id,"source_digest":hash_text(source),"source":original,"kind":row["kind"],"producer_operation":scope["preparer"],"target":{"state":"preparing","lean":target,"target_digest":hash_text(target)},"environment":registry["environment"],"sources":{"source.md":{"sha256":hash_text(source)}},"clauses":[{"id":"whole","source":"source.md","excerpt":source,"lean_fragment":"wishpool_target_prop"}],"review_scope":scope,"reading":{l:{f:source for f in ("title","statement","motivation","contribution","credit")} for l in ("en","zh")}}
proposal_bytes=packed(proposal)
audit={"schema":"mathesis.paper-target-audit.v1","repository":name,"target_id":target_id,"source_digest":hash_text(source),"proposal_digest":hash_text(proposal_bytes),"reviewer_operation":scope["reviewer"],"disposition":"supported","omitted_source_clauses":[],"source_completeness_argument":"The fixture covers both variables and the complete equality, with multiplication, the real exponents and both divisions by two.","clauses":[{"clause":"whole","verdict":"matches",**{k:source for k in ("quantifiers","definitions","hypotheses","conclusion","boundary_cases","nonvacuity","dependencies","scope_and_credit")}}]}
audit_bytes=packed(audit)
save("lean/preparation/"+target_id+"/proposal.json",proposal_bytes)
save("lean/preparation/"+target_id+"/audit.json",audit_bytes)
row["review"]["evidence"]={"proposal_sha256":hash_text(proposal_bytes),"audit_sha256":hash_text(audit_bytes),"owner_pull_request":3}
registry["targets"]={target_id:row}
save("lean/targets.json",packed(registry))
save("lean/targets/"+target_id+"/Target.lean",target)
base=commit("Create synthetic fixed target and its fixture inputs")
proof=library["solution"]
if selected_ref != "dev":
    proof=f"-- trureturing-ref: {selected_ref}\n"+proof
save("lean/proofs/"+target_id+"/Solution.lean",proof)
head=commit("Call the published D5 theorem")
event={"number":7,"repository":{"full_name":name,"default_branch":"main"},"pull_request":{"number":7,"base":{"ref":"main","sha":base,"repo":{"full_name":name}},"head":{"sha":head},"user":{"id":42,"login":"fixture-contributor"}}}
(output/"event.json").write_text(packed(event))
(output/"base").write_text(base)
(output/"head").write_text(head)
