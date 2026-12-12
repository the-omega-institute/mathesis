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
# Only the portal can submit a signed, single-file input on the generated main.
{id:363727369, login:"lean4human[bot]", type:"Bot"} as $app |
{id:1479728351, full_name:"the-omega-institute/lean4human-prover-template", is_template:true} as $origin |
(.repo.full_name = "lean4human/L4H-20261212-012345-6789-Topic" |
 .repo.template_repository = $origin | .repo.fork = false |
 .event.repository = .repo | .event.deleted = false | .event.sender = $app |
 .event.before = ("a"*40) | .event.after = ("b"*40) |
 .commit = {sha:.event.after, author:$app, parents:[{sha:.event.before}],
            commit:{verification:{verified:true}, message:"Publish Lean4Human problem.json"},
            files:[{filename:"problem.json",status:"added"}]} |
 .current = ($template + {repository:$origin.full_name,auto_merge:false}) | .previous = .current) as $input |
($input | check("signed input"; true)) |
{id:1494331159, full_name:"the-omega-institute/lean4human-prover-template-staging", is_template:true} as $stage_template |
{id:366727284, login:"lean4human-staging[bot]", type:"Bot"} as $stage_app |
($input | .repo.full_name = "lean4human-staging/L4H-20261212-012345-6789-Topic" |
 .event.sender = $stage_app | .commit.author = $stage_app |
 .repo.template_repository = $stage_template | .event.repository = .repo) as $stage |
($stage | check("staging input"; true)) |
($stage | .event.sender = $app | check("production sender in staging"; false)) |
($stage | .commit.author = $app | check("production signature in staging"; false)) |
($input | .event.sender = $stage_app | check("staging sender in production"; false)) |
($input | .commit.author = $stage_app | check("staging signature in production"; false)) |
($stage | .event.sender.id = $app.id | check("staging sender with wrong ID"; false)) |
($stage | .commit.author.login = $app.login | check("staging author with wrong login"; false)) |
($stage | .commit.commit.verification.verified = false | check("unsigned staging input"; false)) |
($stage | .repo.template_repository = $origin | check("production template in staging"; false)) |
($input | .repo.template_repository = $stage_template | check("staging template in production"; false)) |
($stage | .repo.template_repository.id = $origin.id | check("staging with wrong template ID"; false)) |
($stage | .repo.template_repository.full_name = $origin.full_name | check("staging with wrong template name"; false)) |
($stage | .current.repository = $stage_template.full_name | .previous = .current | check("relabeled workspace"; false)) |
($stage | .event.created = true | .commit.parents = [] | .previous = null) as $root |
($root | check("unbound staging root"; true)) |
($root | .repo.template_repository = $origin | check("cross-environment root"; false)) |
($input | .repo.template_repository.id += 1 | check("other template"; false)) |
($input | del(.repo.id,.event.repository.id) | check("missing repository id"; false)) |
($input | del(.event.after,.commit.sha) | check("missing commit id"; false)) |
($input | .repo.fork = true | check("forked input"; false)) |
($input | .repo.full_name = "other/L4H-20261212-012345-6789-Topic" |
 .event.repository = .repo | check("other owner"; false)) |
($input | .event.sender.id += 1 | check("another sender"; false)) |
($input | .commit.author.login = "someone[bot]" | check("another author"; false)) |
($input | del(.commit.commit.verification) | check("unknown signature"; false)) |
($input | .commit.commit.message = "maintenance" | check("other portal action"; false)) |
($input | .commit.parents[0].sha = ("c"*40) | check("wrong base"; false)) |
($input | .event.forced = true | check("forced input"; false)) |
($input | .commit.files += [{filename:"README.md",status:"modified"}] | check("mixed input"; false)) |
($input | .commit.files[0].filename = "sub/problem.json" | check("other path"; false)) |
($input | .commit.files[0].status = "modified" | check("unbound edit"; false)) |
($input | .current.repository = .repo.full_name |
 .current.targets.proposition = {state:"preparing",source:{revision:("e"*40)},target_digest:("d"*64)} |
 .previous = .current | .commit.files[0].status = "modified") as $edit |
($edit | check("signed correction"; true)) |
($edit | .repo = $stage.repo | .event.repository = .repo | .current.repository = .repo.full_name |
 .event.sender = $stage_app | .commit.author = $stage_app |
 .previous = .current) as $stage_edit |
($stage_edit | check("signed staging correction"; true)) |
($stage_edit | .repo.template_repository = $origin | check("cross-environment correction"; false)) |
($edit | .previous.environment = {} | check("changed registry"; false)) |
($edit | .current.targets.proposition.state = "ready" | .previous = .current | check("ready input"; false)) |
($edit | .current.targets.second = .current.targets.proposition | .previous = .current | check("multiple targets"; false)) |
($edit | .commit.files[0].status = "added" | check("bound addition"; false)) |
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
