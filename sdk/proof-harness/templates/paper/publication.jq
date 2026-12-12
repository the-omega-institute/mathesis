def frozen_file:
  . == "lean/targets.json" or . == "README.md" or . == ".chrono-harness/FILEMAP.json" or
  . == ".chrono-harness/template-answers.yml" or . == "lean/engineering/.chrono-harness/template-answers.yml" or
  startswith("lean/preparation/") or test("^lean/targets/[^/]+/Target\\.lean$");
def portal_bot($owner):
  .type == "Bot" and
  (($owner == "lean4human" and .id == 363727369 and .login == "lean4human[bot]") or
   ($owner == "lean4human-staging" and .id == 366727284 and .login == "lean4human-staging[bot]"));
def problem_input($current; $previous; $repo; $commit; $event; $workspace):
  ($repo.full_name | split("/")[0]) as $owner |
  ($repo.id | type == "number" and . > 0) and $repo.fork == false and $repo.default_branch == "main" and
  ($repo.full_name | test("^lean4human(-staging)?/L4H-[0-9]{8}-[0-9]{6}-[0-9A-F]{4,16}-[A-Za-z0-9-]+$")) and
  $event.created == false and $event.forced == false and $event.deleted == false and
  ($event.sender | portal_bot($owner)) and ($commit.author | portal_bot($owner)) and
  $commit.commit.message == "Publish Lean4Human problem.json" and $commit.commit.verification.verified == true and
  ([$event.before, $event.after] | all(.[]; type == "string" and test("^[0-9a-f]{40}$"))) and
  $event.before != $event.after and [$commit.parents[].sha] == [$event.before] and
  $current == $previous and $current.auto_merge == false and ($current | has("primary") | not) and
  (if $commit.files[0].status == "added" then
     $current.repository == $workspace and $current.targets == {}
   else
     $commit.files[0].status == "modified" and $current.repository == $repo.full_name and
     ($current.targets | keys == ["proposition"]) and $current.targets.proposition.state == "preparing" and
     ($current.targets.proposition.source.revision | type == "string" and test("^[0-9a-f]{40}$")) and
     ($current.targets.proposition.target_digest | type == "string" and test("^[0-9a-f]{64}$"))
   end);
def initial_publication($current; $previous; $repo; $commit; $event; $revision):
  $repo.template_repository as $template |
  # Both Lean4Human templates ship the original, unbound workspace identity.
  "the-omega-institute/lean4human-prover-template" as $origin |
  ($repo.full_name | split("/")[0]) as $owner |
  (if $owner == "lean4human" then
     if $template.id == 1479728351 and $template.full_name == $origin then $origin else null end
   elif $owner == "lean4human-staging" then
     if $template.id == 1494331159 and $template.full_name == ($origin + "-staging") then $origin else null end
   else $template.full_name end) as $workspace |
  $workspace != null and
  $repo.id == $event.repository.id and $repo.full_name == $event.repository.full_name and
  $template.is_template == true and ($template.full_name | type == "string") and $template.full_name != $repo.full_name and
  $current.schema == "mathesis.paper-targets.v1" and $current.branch == $repo.default_branch and
  $event.ref == ("refs/heads/" + $current.branch) and
  $current.harness_revision == $revision and $commit.sha == $event.after and
  (if $event.created == true then
     $commit.parents == [] and $current.repository == $workspace and $current.targets == {}
   elif [$commit.files[].filename] == ["problem.json"] then
     problem_input($current; $previous; $repo; $commit; $event; $workspace)
   else
     $event.created == false and $event.forced == false and [$commit.parents[].sha] == [$event.before] and $current.repository == $repo.full_name and
     $previous.targets == {} and ($previous | del(.repository,.targets)) == ($current | del(.repository,.targets)) and
     ($commit.files | length > 0 and length < 100) and
     (if $previous.repository == $workspace and $current.targets == {} then
        any($commit.files[]; .filename == "lean/targets.json") and
        all($commit.files[]; (.status == "added" or .status == "modified") and (.filename | frozen_file))
      else
        $previous.repository == $repo.full_name and [$commit.files[] | [.filename,.status]] == [["lean/targets.json","modified"]] and
        ($current.targets | type == "object" and length == 1) and
        all($current.targets[]; .state == "preparing" and .source.revision == $event.before and
          (.target_digest | type == "string" and test("^[0-9a-f]{64}$")))
      end)
   end);
