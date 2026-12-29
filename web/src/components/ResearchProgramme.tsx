import { useState } from 'react';
import v12 from '../data/programme-institutions.json';
import { t } from '../i18n/locale';
import type { ProjectNote } from '../lib/projectNotes';
import { AuthorLine } from './AuthorLine';
import { PdfPreview } from './PdfPreview';
import { ExternalLink } from './ui';
import '../styles/research-programme.css';

type Institution = { name: string; url?: string };

// The v1.3 appendix moves Berkeley to correspondence. Both additions to
// the printed cover were already in the v1.2 directory.
const berkeley = 'University of California, Berkeley';
const alphabetical = new Intl.Collator('en').compare;
const v13 = {
  coauthors: v12.coauthors,
  correspondence: [...v12.correspondence, berkeley].sort(alphabetical),
  outreach: v12.outreach.filter((name) => name !== berkeley),
  cover: [...v12.cover, berkeley, 'University of Washington'].sort(alphabetical),
};
// v1.4 changes only the project credit on the cover.
const editions = { '2': v12, '3': v13, '4': v13 };

function normalise(value: string) {
  return value.normalize('NFKD').replace(/\p{M}/gu, '').toLowerCase().trim();
}

function Directory({ directory, total }: { directory: typeof v12; total: number }) {
  const [query, setQuery] = useState('');
  const term = normalise(query);
  const groups = [
    {
      title: 'Joint preprints',
      description:
        'Our coauthors listed these affiliations on joint preprints. Select a name to read the paper.',
      entries: directory.coauthors,
    },
    {
      title: 'Research correspondence',
      description: 'We corresponded with researchers at these institutions.',
      entries: directory.correspondence.map((name) => ({ name })),
    },
    {
      title: 'Further outreach',
      description:
        'We contacted researchers at these institutions by email. This group includes only outgoing correspondence.',
      entries: directory.outreach.map((name) => ({ name })),
    },
  ];
  const matches = groups.map((group) => ({
    ...group,
    entries: group.entries.filter(({ name }) => normalise(name).includes(term)),
  }));
  const count = matches.reduce((sum, group) => sum + group.entries.length, 0);
  return (
    <div className="programme-directory">
      <p>
        {t(
          'Affiliations come from public preprints, researcher profiles and institutional email addresses. Each institution appears once.',
        )}
      </p>
      <div className="programme-search">
        <div className="field">
          <label htmlFor="institution-search">{t('Search institutions')}</label>
          <input
            id="institution-search"
            type="search"
            value={query}
            onChange={(event) => setQuery(event.target.value)}
          />
        </div>
        <span role="status">
          {count
            ? t('{count} of {total} institutions', { count, total })
            : t('No matching institutions')}
        </span>
      </div>
      {matches.map(({ title, description, entries }) =>
        entries.length ? (
          <section key={title} aria-label={t(title)}>
            <h3>
              {t(title)} <span>{entries.length}</span>
            </h3>
            <p>{t(description)}</p>
            <ul className="programme-names" lang="en">
              {entries.map(({ name, url }: Institution) => (
                <li key={name}>{url ? <ExternalLink href={url}>{name}</ExternalLink> : name}</li>
              ))}
            </ul>
          </section>
        ) : null,
      )}
    </div>
  );
}

// The same family of rotating ellipses appears on the programme's printed cover.
function CoverArt() {
  return (
    <svg className="programme-art" viewBox="-75 -75 150 150" aria-hidden="true">
      {Array.from({ length: 30 }, (_, index) => (
        <ellipse
          key={index}
          rx="72"
          ry="32"
          transform={`rotate(${6 * index})`}
          fill="none"
          stroke="currentColor"
          strokeWidth=".4"
        />
      ))}
      {Array.from({ length: 18 }, (_, index) => (
        <circle
          key={index}
          cx="72"
          r="1.25"
          transform={`rotate(${20 * index})`}
          fill="currentColor"
        />
      ))}
    </svg>
  );
}

export default function ResearchProgramme({
  note,
  edition,
}: {
  note: ProjectNote;
  edition: keyof typeof editions;
}) {
  const [expanded, setExpanded] = useState(false);
  const [title, subtitle] = note.title.split(': ');
  const directory = editions[edition];
  const correspondents = directory.coauthors.length + directory.correspondence.length;
  const total = correspondents + directory.outreach.length;
  const openResearch = edition !== '2';
  return (
    <div className="research-programme">
      <div className="programme-intro">
        <div>
          <p className="programme-label">
            {openResearch ? t('Lean4Human · Open research programme') : t('Research programme')}
          </p>
          <h1 lang="en" aria-label={note.title}>
            {title}
            <span className="visually-hidden">: </span>
            <em>{subtitle}</em>
          </h1>
          {openResearch ? (
            <>
              <p className="programme-credit">
                {edition === '4' ? (
                  <span lang="en">Lean4Human (The Omega Institute)</span>
                ) : (
                  t('Omega · A Chrono AI project')
                )}{' '}
                <span className="programme-credit-separator" aria-hidden="true">
                  ·
                </span>{' '}
                <time dateTime="2026-12-29">{t('29 December 2026')}</time>
              </p>
              <p className="programme-aim">
                <strong>
                  {t(
                    'Together, we’ve verified 5,176 results in mathematics and physics on Lean4Human.',
                  )}
                </strong>{' '}
                {t(
                  'People choose the questions. AI agents search for proofs and counterexamples. Lean 4 checks each proof so anyone can build on it.',
                )}
              </p>
            </>
          ) : (
            <p className="programme-aim" lang="en">
              We work with AI to solve open problems and share proofs that other researchers can
              check, challenge and build on.
            </p>
          )}
          <div className="programme-links">
            <a className="button" href={note.pdf.url}>
              {t('Read the paper')}
            </a>
            <a href="#abstract-h">{t('Abstract')}</a>
            {openResearch ? (
              <ExternalLink href="https://lean4human.org/en/problems">
                {t('Explore problems on Lean4Human')}
              </ExternalLink>
            ) : null}
          </div>
        </div>
        {openResearch ? (
          <PdfPreview url={note.pdf.url} title={t('Lean4Human programme cover')} coverOnly />
        ) : (
          <CoverArt />
        )}
      </div>
      <section className="programme-community" aria-labelledby="programme-community">
        <h2 id="programme-community">
          <span className="programme-label">{t('Our research community')}</span>
          {t('Coauthors and correspondents at {count} institutions', { count: correspondents })}
        </h2>
        {openResearch ? (
          <p>{t('Our research connects scholars across 38 countries and regions.')}</p>
        ) : null}
        <details onToggle={(event) => setExpanded(event.currentTarget.open)}>
          <summary>
            {t('Explore all {count} institutions, including outreach', { count: total })}
          </summary>
          {expanded ? <Directory directory={directory} total={total} /> : null}
        </details>
        {!expanded ? (
          <ul className="programme-names" aria-label={t('Selected institutions')} lang="en">
            {directory.cover.map((name) => (
              <li key={name}>{name}</li>
            ))}
          </ul>
        ) : null}
      </section>
      <details className="programme-byline">
        <summary>
          {t('Authors and affiliations')} ({note.authors.length})
        </summary>
        <AuthorLine authors={note.authors} />
      </details>
    </div>
  );
}
