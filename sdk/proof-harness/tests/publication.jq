include "publication";
include "receipt";

def selected:
  initial_publication(.current; .previous; .repo; .commit; .event; "checker");

def check($label; expected):
  if selected == expected then . else error($label) end;

{schema:"mathesis.paper-targets.v1", harness_revision:"checker", branch:"main",
 repository:"example/template", targets:{}, environment:{lean_toolchain:"pinned"}} as $template |
{repo:{id:5, default_branch:"main", full_name:"example/paper", template_repository:{is_template:true, full_name:"example/template"}},
 current:$template, previous:null, commit:{sha:"head", parents:[]}, event:{after:"head",before:"base",ref:"refs/heads/main",repository:{id:5,full_name:"example/paper"},created:true,forced:false}} |
check("generated root"; true) |
(.current.targets.first.state = "ready" | check("populated root"; false)) |
.current = $template |
.event.created = false | .commit.parents = [{sha:"base"}] |
.commit.files = [{filename:"lean/targets.json",status:"modified"}, {filename:"lean/preparation/input.txt",status:"added"}] |
.previous = $template | .current.repository = .repo.full_name |
check("source binding"; true) |
(.commit.files += [{filename:"lean/environment/lakefile.toml",status:"modified"}] | check("foundation changed"; false)) |
.commit.files = [{filename:"lean/targets.json",status:"modified"}] | .previous = .current |
.current.targets.topic = {state:"preparing",source:{revision:"base"},target_digest:("e"*64)} |
check("first preparing target"; true) |
. as $registered |
(.event.forced = true | check("forced push"; false)) |
($registered | .current.branch = "other" | check("other branch"; false)) |
($registered | .commit.parents += [{sha:"merged"}] | check("merge"; false)) |
($registered | .current.environment.lean_toolchain = "changed" | check("different registry environment"; false)) |
($registered | .current.targets.topic.source.revision = "earlier" | check("stale source"; false)) |
($registered | .current.targets.topic.state = "ready" | check("ready target"; false)) |
($registered | .previous.targets.topic = .current.targets.topic | check("existing registration"; false)) |
($registered | .repo.template_repository = null | check("unknown template"; false)) |
# GitHub may finalize the run and job before indexing the actual step outcomes.
"Extract target statements for maintenance validation" as $step |
{jobs:[{name:"Paper contribution checks",conclusion:"success",steps:[
  {name:$step,conclusion:"success"},{name:"Preserve actual inputs and receipts",conclusion:"success"}
]}]} as $complete |
def verify_receipt($expected):
  if needs_receipt_publisher($step) == $expected then true else error("receipt selection: " + tostring) end;
($complete | verify_receipt(true)) |
({jobs:[]} | verify_receipt(true)) |
($complete | .jobs[0].steps = [] | verify_receipt(true)) |
($complete | .jobs[0].steps[0].conclusion = null | verify_receipt(true)) |
($complete | .jobs[0].conclusion = "skipped" | verify_receipt(false)) |
($complete | .jobs[0].steps[0].conclusion = "skipped" | verify_receipt(false)) |
($complete | .jobs[0].steps[1].conclusion = "skipped" | verify_receipt(false))
