import { useEffect, useRef } from 'react';
import { analyticsConfig } from './analytics.config';
import { useRouter } from './routing/router';
import type { Route } from './routing/routes';

type Config = typeof analyticsConfig;
declare global {
  interface Window {
    dataLayer?: IArguments[];
    [key: `ga-disable-${string}`]: boolean | undefined;
  }
}

// Route kinds are constants. Never use path parameters, query strings or the
// document title (which can contain the author, paper title or workspace ID).
const publicPages = new Set<Route['kind']>([
  'home',
  'papers',
  'paper',
  'result',
  'statement',
  'conjectures',
  'conjecture',
  'preprints',
  'subjects',
  'subject',
  'research_graph',
  'research_problem',
  'formalizations',
  'learn_lean',
  'leaderboard',
  'supporters',
  'policy',
  'authors',
  'author',
  'contributors',
  'contribute',
]);

function referrerOrigin() {
  if (!URL.canParse(document.referrer)) return '';
  const url = new URL(document.referrer);
  return /^https?:$/.test(url.protocol) ? url.origin + '/' : '';
}

const unavailable = () => console.warn('[analytics] GA4 unavailable');

function recordPage(kind: Route['kind'] | null, config: Config) {
  const id = config.measurementId;
  const key = `ga-disable-${id}` as const;
  const loaded = document.querySelector<HTMLScriptElement>('script[data-page-analytics]');
  // Only resume a tag paused by this router. Respect an existing site opt-out.
  if (loaded?.dataset.failed || (window[key] && !loaded?.dataset.paused)) return;
  if (!kind) {
    if (loaded) {
      loaded.dataset.paused = 'true';
      window[key] = true;
    }
    return;
  }
  if (loaded?.dataset.paused) {
    delete loaded.dataset.paused;
    window[key] = false;
  }

  const queue = (window.dataLayer ??= []);
  const gtag: (...args: unknown[]) => void = function () {
    // eslint-disable-next-line prefer-rest-params -- gtag commands require an Arguments object.
    queue.push(arguments);
  };
  const page = {
    page_location: config.origin + (kind === 'home' ? '/' : '/' + kind.replaceAll('_', '-')),
    page_title: kind === 'home' ? 'Mathesis' : 'Mathesis · ' + kind.replaceAll('_', ' '),
    page_referrer: referrerOrigin(),
  };
  if (!loaded) {
    gtag('consent', 'default', {
      analytics_storage: 'denied',
      ad_storage: 'denied',
      ad_user_data: 'denied',
      ad_personalization: 'denied',
    });
  }
  // The container can fire before config. Disable automatic views before bootstrap.
  const settings = {
    send_page_view: false,
    allow_google_signals: false,
    allow_ad_personalization_signals: false,
  };
  gtag('set', { ...settings, ...page });
  if (!loaded) {
    gtag('js', new Date());
    gtag('config', id, settings);
    const script = document.createElement('script');
    script.dataset.pageAnalytics = id;
    script.async = true;
    script.crossOrigin = 'anonymous';
    script.referrerPolicy = 'no-referrer';
    script.onerror = () => {
      script.dataset.failed = 'true';
      unavailable();
    };
    script.src = config.scriptUrl + '?id=' + id;
    document.head.append(script);
  }
  gtag('event', 'page_view', { ...page, send_to: id });
}

export function PageAnalytics({ config = analyticsConfig }: { config?: Config }) {
  const { route } = useRouter();
  const previous = useRef<string | null>(null);
  useEffect(() => {
    try {
      const browser = navigator as Navigator & { globalPrivacyControl?: boolean };
      if (location.origin !== config.origin || !/^G-[A-Z0-9]+$/.test(config.measurementId)) return;
      if (
        !config.enabled ||
        !publicPages.has(route.kind) ||
        browser.globalPrivacyControl ||
        browser.doNotTrack === '1' ||
        Reflect.get(window, 'doNotTrack') === '1'
      ) {
        previous.current = null;
        recordPage(null, config);
        return;
      }
      // Keep the actual path local for deduplication, including StrictMode replays.
      const path = location.pathname.replace(/\/+$/, '') || '/';
      if (previous.current === path) return;
      previous.current = path;
      recordPage(route.kind, config);
    } catch {
      unavailable();
    }
  }, [route, config]);
  return null;
}
