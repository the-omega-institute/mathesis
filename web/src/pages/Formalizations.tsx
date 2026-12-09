import '../styles/formalizations.css';
import { t } from '../i18n/locale';
import { ResearchGraphPage } from './ResearchGraph';
import { Link, useRouter } from '../routing/router';
import { useEffect } from 'react';
import { SharedLibraryGraph } from '../components/SharedLibraryGraph';
import { SharedRequests } from '../components/SharedRequests';
import { FormalizationNav } from '../components/FormalizationNav';
import { PreparedTargets, PreparedTargetDetail } from '../components/PreparedTargets';

export function FormalizationsPage({
  msc,
  focus,
  q,
  before,
  view,
}: {
  msc?: string;
  focus?: string;
  q?: string;
  before?: string;
  view?: 'list' | 'graph';
}) {
  const { route, navigate } = useRouter();
  const selected =
    route.kind === 'formalizations' && (route.request || route.target || route.prepared);
  const graph = !selected && (view === 'graph' || (!view && !!(focus || msc)));
  const requests =
    route.kind === 'formalizations' &&
    (route.source === 'requests' || !!route.request || !!route.target);
  useEffect(() => {
    if (route.kind === 'research_graph')
      navigate({ kind: 'formalizations', view: 'graph', focus, q, before }, { replace: true });
  }, [route.kind, navigate, focus, q, before]);
  return (
    <div className="page formalizations-page">
      {!selected ? (
        <header className="page-head formalizations-head">
          <div>
            <h1>{t('Formalizations')}</h1>
            <p className="lede">
              {t(
                graph
                  ? 'Explore checked results and contribute a missing proof.'
                  : 'Browse precise statements, their prerequisites and the Lean work still to do.',
              )}
            </p>
          </div>
        </header>
      ) : null}
      <FormalizationNav active={graph ? 'graph' : 'requests'} />
      {!graph ? (
        route.kind === 'formalizations' && route.prepared ? (
          <PreparedTargetDetail identity={route.prepared} />
        ) : (
          <>
            {!selected ? (
              <nav className="formalization-sources" aria-label={t('Target sources')}>
                <Link
                  to={{ kind: 'formalizations', view: 'list' }}
                  aria-current={!requests ? 'page' : undefined}
                >
                  {t('Paper targets')}
                </Link>
                <Link
                  to={{ kind: 'formalizations', view: 'list', source: 'requests' }}
                  aria-current={requests ? 'page' : undefined}
                >
                  {t('Shared requests')}
                </Link>
              </nav>
            ) : null}
            {requests ? <SharedRequests initialQuery={q} /> : <PreparedTargets initialQuery={q} />}
          </>
        )
      ) : (
        <>
          {!focus || focus.startsWith('module:') || focus.startsWith('library:') ? (
            <SharedLibraryGraph
              msc={msc}
              focus={focus?.startsWith('module:') ? focus.slice(7) : undefined}
            />
          ) : (
            <ResearchGraphPage embedded focus={focus} q={q} before={before} />
          )}
        </>
      )}
    </div>
  );
}
