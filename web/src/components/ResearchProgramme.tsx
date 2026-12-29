import { useState } from 'react';
import directory from '../data/programme-institutions.json';
import { t } from '../i18n/locale';
import type { ProjectNote } from '../lib/projectNotes';
import { AuthorLine } from './AuthorLine';
import { ExternalLink } from './ui';
import '../styles/research-programme.css';

type Institution = { name: string; url?: string };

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

const correspondents = directory.coauthors.length + directory.correspondence.length;
const total = correspondents + directory.outreach.length;

function normalise(value: string) {
  return value.normalize('NFKD').replace(/\p{M}/gu, '').toLowerCase().trim();
}

function Directory() {
  const [query, setQuery] = useState('');
  const term = normalise(query);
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

export default function ResearchProgramme({ note }: { note: ProjectNote }) {
  const [expanded, setExpanded] = useState(false);
  const [title, subtitle] = note.title.split(': ');
  return (
    <div className="research-programme">
      <div className="programme-intro">
        <div>
          <p className="programme-label">{t('Research programme')}</p>
          <h1 lang="en" aria-label={note.title}>
            {title}
            <span className="visually-hidden">: </span>
            <em>{subtitle}</em>
          </h1>
          <p className="programme-aim" lang="en">
            We work with AI to solve open problems and share proofs that other researchers can
            check, challenge and build on.
          </p>
          <div className="programme-links">
            <a className="button" href={note.pdf.url}>
              {t('Read the paper')}
            </a>
            <a href="#abstract-h">{t('Abstract')}</a>
          </div>
        </div>
        <CoverArt />
      </div>
      <section className="programme-community" aria-labelledby="programme-community">
        <h2 id="programme-community">
          <span className="programme-label">{t('Our research community')}</span>
          {t('Coauthors and correspondents at {count} institutions', { count: correspondents })}
        </h2>
        <details onToggle={(event) => setExpanded(event.currentTarget.open)}>
          <summary>
            {t('Explore all {count} institutions, including outreach', { count: total })}
          </summary>
          {expanded ? <Directory /> : null}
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
