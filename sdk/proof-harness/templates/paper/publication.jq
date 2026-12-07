def frozen_file:
  . == "lean/targets.json" or . == "README.md" or . == ".chrono-harness/FILEMAP.json" or
  . == ".chrono-harness/template-answers.yml" or . == "lean/engineering/.chrono-harness/template-answers.yml" or
  startswith("lean/preparation/") or test("^lean/targets/[^/]+/Target\\.lean$");

def initial_publication($current; $previous; $repo; $commit; $event; $revision):
  $repo.template_repository as $template |
  $repo.id == $event.repository.id and $repo.full_name == $event.repository.full_name and
  $template.is_template == true and ($template.full_name | type == "string") and $template.full_name != $repo.full_name and
  $current.schema == "mathesis.paper-targets.v1" and $current.branch == $repo.default_branch and
  $event.ref == ("refs/heads/" + $current.branch) and
  $current.harness_revision == $revision and $commit.sha == $event.after and
  (if $event.created == true then
     $commit.parents == [] and $current.repository == $template.full_name and $current.targets == {}
   else
     $event.created == false and $event.forced == false and [$commit.parents[].sha] == [$event.before] and $current.repository == $repo.full_name and
     $previous.targets == {} and ($previous | del(.repository,.targets)) == ($current | del(.repository,.targets)) and
     ($commit.files | length > 0 and length < 100) and
     (if $previous.repository == $template.full_name and $current.targets == {} then
        any($commit.files[]; .filename == "lean/targets.json") and
        all($commit.files[]; (.status == "added" or .status == "modified") and (.filename | frozen_file))
      else
        $previous.repository == $repo.full_name and [$commit.files[] | [.filename,.status]] == [["lean/targets.json","modified"]] and
        ($current.targets | type == "object" and length == 1) and
        all($current.targets[]; .state == "preparing" and .source.revision == $event.before and
          (.target_digest | type == "string" and test("^[0-9a-f]{64}$")))
      end)
   end);
