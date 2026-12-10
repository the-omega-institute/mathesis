import type { SharedFormalizationRequest, SharedRequestsSnapshot } from '../api/types';
import { compareRequests } from './requestPriority';

export type HomeReadings = {
  /** Requests still open in the shared request record. */
  openRequests: number;
  /** Fixed targets a contributor can prove now. */
  readyTargets: number;
  mergedProofs: number;
  contributors: number;
  observedAt: string | null;
  /** One unclaimed fixed target for the copyable proof instruction. */
  featured: SharedFormalizationRequest | null;
};

function active(row: SharedFormalizationRequest) {
  return row.state === 'open' || row.state === 'claimed';
}

/** Exact counts of one shared-request snapshot; nothing is estimated or carried between snapshots. */
export function homeReadings(snapshot: SharedRequestsSnapshot): HomeReadings {
  const ready = snapshot.requests.filter(
    (row) => active(row) && !!row.contribution_target && row.completions.length === 0,
  );
  const readyNumbers = new Set(ready.map((row) => row.number));
  const paperTargets = snapshot.paper_targets ?? [];
  const independentReady = paperTargets.filter(
    (target) =>
      target.state === 'ready' &&
      !!target.solution_path &&
      !!target.contribution_url &&
      !(target.request_alias && readyNumbers.has(target.request_alias.request)),
  );
  const completions = snapshot.requests.flatMap((row) => row.completions);
  // A proof of an aliased paper target is already recorded on its request.
  const paperProofs = paperTargets
    .filter((target) => !target.request_alias)
    .flatMap((target) => target.proofs ?? []);
  const contributors = new Set(
    [...completions, ...paperProofs].map((proof) => proof.contributor.login),
  );
  const featured =
    ready
      .filter((row) => row.state === 'open' && row.claimants.length === 0)
      .sort(compareRequests)[0] ?? null;
  return {
    openRequests: snapshot.requests.filter(active).length,
    readyTargets: ready.length + independentReady.length,
    mergedProofs: completions.length + paperProofs.length,
    contributors: contributors.size,
    observedAt: snapshot.observed_at,
    featured,
  };
}
