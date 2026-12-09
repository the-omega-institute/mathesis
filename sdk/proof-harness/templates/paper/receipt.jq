def needs_receipt_publisher($evidence_step):
  [.jobs[] | select(.name == "Paper contribution checks")] |
  if length != 1 then true
  else .[0] |
    (.conclusion == "skipped" or
     any(.steps[]?;
       (.name == $evidence_step or .name == "Preserve actual inputs and receipts") and
       .conclusion == "skipped")) | not
  end;
