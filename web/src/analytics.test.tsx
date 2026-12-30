import { StrictMode } from 'react';
import { act, render } from '@testing-library/react';
import { afterEach, expect, it, vi } from 'vitest';
import { PageAnalytics } from './analytics';
import { RouterProvider } from './routing/router';
import { analyticsConfig } from './analytics.config';

const id = 'G-2K7MWX2RK6';
const host = window;
const originalTitle = document.title;
const testConfig = { ...analyticsConfig, enabled: true, origin: location.origin };

function visit(path: string) {
  act(() => {
    history.pushState(null, '', path);
    window.dispatchEvent(new PopStateEvent('popstate'));
  });
}

function mount(config = testConfig) {
  return render(
    <StrictMode>
      <RouterProvider>
        <PageAnalytics config={config} />
      </RouterProvider>
    </StrictMode>,
  );
}

function commands() {
  return (host.dataLayer ?? []).map((command) => Array.from(command));
}

const views = () => commands().filter(([type, event]) => type === 'event' && event === 'page_view');

afterEach(() => {
  document.querySelectorAll('script[data-page-analytics]').forEach((s) => s.remove());
  delete host.dataLayer;
  Reflect.deleteProperty(host, 'ga-disable-' + id);
  history.replaceState(null, '', '/');
  document.title = originalTitle;
  vi.restoreAllMocks();
});

it('uses the Mathesis stream only on its exact production origin', () => {
  expect(analyticsConfig.origin).toBe('https://mathesis-omega-research.apps.chrono-ai.fun');
  expect(analyticsConfig.measurementId).toBe(id);
  mount({ ...analyticsConfig, enabled: true });
  expect(host.dataLayer).toBeUndefined();
  expect(document.querySelector('script[data-page-analytics]')).toBeNull();
});

it('keeps the deployed configuration inactive until reporting is verified', () => {
  mount({ ...analyticsConfig, origin: location.origin });
  expect(host.dataLayer).toBeUndefined();
  expect(document.querySelector('script[data-page-analytics]')).toBeNull();
});

it.each([
  '/feedback/id/private',
  '/bindings/id/private',
  '/auth/login',
  '/submit',
  '/submissions',
  '/staff/submissions/private',
  '/people',
  '/tasks',
  '/queue',
  '/unknown',
])('does not load Google on %s', (url) => {
  visit(url);
  mount();
  expect(host.dataLayer).toBeUndefined();
  expect(document.querySelector('script[data-page-analytics]')).toBeNull();
});

it('counts visible public path changes once, without query, title, referrer path or route IDs', () => {
  document.title = 'private title';
  vi.spyOn(document, 'referrer', 'get').mockReturnValue('https://example.org/private?q=private');
  visit('/papers?q=private#private');
  mount();
  expect(commands()[0]).toEqual([
    'consent',
    'default',
    {
      analytics_storage: 'denied',
      ad_storage: 'denied',
      ad_user_data: 'denied',
      ad_personalization: 'denied',
    },
  ]);
  expect(commands()[1]).toEqual([
    'set',
    expect.objectContaining({
      send_page_view: false,
      allow_google_signals: false,
      page_location: location.origin + '/papers',
      page_referrer: 'https://example.org/',
    }),
  ]);
  expect(commands()).toContainEqual([
    'config',
    id,
    expect.objectContaining({
      send_page_view: false,
      allow_google_signals: false,
      allow_ad_personalization_signals: false,
    }),
  ]);
  expect(views()).toHaveLength(1);
  visit('/papers?author=private');
  visit('/papers/private-A');
  visit('/papers/private-B');
  expect(views()).toHaveLength(3);
  expect(views()[2]?.[2]).toMatchObject({ page_location: location.origin + '/paper' });
  visit('/bindings/id/private');
  expect(host[`ga-disable-${id}`]).toBe(true);
  expect(views()).toHaveLength(3);
  visit('/papers/private-B');
  expect(host[`ga-disable-${id}`]).toBe(false);
  expect(views()).toHaveLength(4);
  expect(JSON.stringify(commands())).not.toContain('private');
  const scripts = document.querySelectorAll<HTMLScriptElement>('script[data-page-analytics]');
  expect(scripts).toHaveLength(1);
  expect(scripts[0]?.src).toBe('https://www.googletagmanager.com/gtag/js?id=' + id);
  expect(scripts[0]?.referrerPolicy).toBe('no-referrer');
  expect(scripts[0]?.crossOrigin).toBe('anonymous');
  const warn = vi.spyOn(console, 'warn').mockImplementation(() => {});
  scripts[0]?.dispatchEvent(new Event('error'));
  expect(warn).toHaveBeenCalledOnce();
});

it.each([{ doNotTrack: '1' }, { globalPrivacyControl: true }])(
  'honors browser opt-outs %j',
  (prefs) => {
    vi.stubGlobal('navigator', { ...prefs });
    try {
      mount();
      expect(host.dataLayer).toBeUndefined();
    } finally {
      vi.unstubAllGlobals();
    }
  },
);

it('leaves the app usable if a Content Security Policy rejects script creation', () => {
  const warn = vi.spyOn(console, 'warn').mockImplementation(() => {});
  vi.spyOn(document.head, 'append').mockImplementation(() => {
    throw new Error('Blocked');
  });
  expect(() => mount()).not.toThrow();
  expect(warn).toHaveBeenCalledOnce();
});

it('pauses on invalid filters and resumes only on a valid route at the same path', () => {
  visit('/formalizations?msc=99');
  mount();
  expect(views()).toHaveLength(0);
  visit('/formalizations');
  expect(views()).toHaveLength(1);
  visit('/formalizations?msc=99');
  expect(host[`ga-disable-${id}`]).toBe(true);
  visit('/formalizations?view=list');
  expect(views()).toHaveLength(2);
});

it('pauses on a browser opt-out after initialization', () => {
  mount();
  vi.stubGlobal('navigator', { globalPrivacyControl: true });
  try {
    visit('/papers');
    expect(host[`ga-disable-${id}`]).toBe(true);
    expect(views()).toHaveLength(1);
  } finally {
    vi.unstubAllGlobals();
  }
});
