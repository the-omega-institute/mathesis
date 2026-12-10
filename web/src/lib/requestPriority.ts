import type { SharedFormalizationRequest } from '../api/types';

/** Presentation guidance is useful only for the exact currently available target. */
export function currentPriority(row: SharedFormalizationRequest) {
  const priority = row.priority;
  const target = row.contribution_target;
  return priority &&
    target &&
    ['open', 'claimed'].includes(row.state) &&
    ['start_here', 'next', 'deep'].includes(priority.group) &&
    priority.source_digest.length === 64 &&
    priority.target_id === target.id &&
    priority.target_digest === target.target_digest &&
    priority.source_digest === row.source_digest &&
    priority.source_digest === target.request_source_digest
    ? priority
    : null;
}

export function compareRequests(a: SharedFormalizationRequest, b: SharedFormalizationRequest) {
  const ready = Number(!!b.contribution_target) - Number(!!a.contribution_target);
  if (ready) return ready;
  const claimed = a.contribution_target
    ? Number(a.state === 'claimed') - Number(b.state === 'claimed')
    : 0;
  if (claimed) return claimed;
  const pa = currentPriority(a);
  const pb = currentPriority(b);
  const groups: Record<string, number> = { start_here: 0, next: 1, deep: 2 };
  return (
    (pa && pb ? (groups[pa.group] ?? 2) - (groups[pb.group] ?? 2) : Number(!!pb) - Number(!!pa)) ||
    a.number - b.number
  );
}

/** The request's mathematical title, without its tracker prefix and source locator. */
export function requestDisplayTitle(title: string): string {
  return title.replace(/^\[Formalization\]\s*/, '').replace(/ \| (?:DOI:|No DOI(?= \||$)).*$/, '');
}

export function requestSearchText(row: SharedFormalizationRequest) {
  const curated = row.curated_target;
  const priority = currentPriority(row);
  return [
    row.title,
    row.body,
    curated?.statement,
    curated?.motivation,
    curated?.contribution,
    ...Object.values(curated?.translations ?? {}).flatMap((reading) => [
      reading.statement,
      reading.motivation,
      reading.contribution,
    ]),
    ...[priority?.reading, ...Object.values(priority?.translations ?? {})].flatMap((reading) =>
      reading ? [reading.why, reading.effort, ...reading.prerequisites] : [],
    ),
  ]
    .filter(Boolean)
    .join('\n');
}

/** Reviewed translations supply reading, never rename the original scholarly source. */
export function requestStatement(row: SharedFormalizationRequest, locale: string) {
  const reading = row.curated_target;
  const currentReading =
    reading?.source_digest === row.source_digest &&
    (!row.contribution_target ||
      row.contribution_target.request_source_digest === row.source_digest);
  return (
    (currentReading ? reading?.translations[locale]?.statement : undefined) ||
    row.contribution_target?.review.source_statement ||
    row.curated_target?.statement ||
    ''
  );
}
