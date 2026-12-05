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
  view?: 'list';
}) {
  const { route, navigate } = useRouter();
  const selected =
    route.kind === 'formalizations' && (route.request || route.target || route.prepared);
  useEffect(() => {
    if (route.kind === 'research_graph')
      navigate({ kind: 'formalizations', focus, q, before }, { replace: true });
  }, [route.kind, navigate, focus, q, before]);
  return (
    <div className="page formalizations-page">
      {!selected ? (
        <header className="page-head formalizations-head">
          <div>
            <h1>{t(view === 'list' ? 'Contribute a Lean proof' : 'Formalizations')}</h1>
            {view !== 'list' ? (
              <>
                <p className="lede">
                  {t('Explore checked results and contribute a missing proof.')}
                </p>
                <p className="formalization-invitation">
                  <Link className="button" to={{ kind: 'formalizations', view: 'list' }}>
                    {t('Contribute a Lean proof')}
                  </Link>
                </p>
              </>
            ) : null}
          </div>
        </header>
      ) : null}
      <FormalizationNav active={view === 'list' ? 'requests' : 'graph'} />
      {view === 'list' ? (
        route.kind === 'formalizations' && route.prepared ? (
          <PreparedTargetDetail identity={route.prepared} />
        ) : (
          <>
            {!selected ? <PreparedTargets initialQuery={q} /> : null}
            <SharedRequests initialQuery={q} />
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
