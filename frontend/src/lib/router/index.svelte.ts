// SvelteKit-Compatible Client-Side Router for Svelte 5
// Scans /src/routes for +page.svelte and +layout.svelte via import.meta.glob.

import type { Component } from 'svelte';

export interface RouteEntry {
  pattern: RegExp;
  paramNames: string[];
  loadPage: () => Promise<{ default: Component<any> }>;
  path: string;
}

class PageState {
  url = $state<URL>(
    new URL(typeof window !== 'undefined' ? window.location.href : 'http://localhost/')
  );
  path = $derived(this.url.pathname);
  search = $derived(this.url.search);
  params = $state<Record<string, string>>({});
  query = $derived(Object.fromEntries(this.url.searchParams.entries()));
}

export const page = new PageState();

let routes: RouteEntry[] = [];
let errorComponentLoader: (() => Promise<{ default: Component<any> }>) | null = null;
let layoutComponentLoader: (() => Promise<{ default: Component<any> }>) | null = null;

export function setupRoutes() {
  const pageModules = import.meta.glob('/src/routes/**/+page.svelte');
  const layoutModules = import.meta.glob('/src/routes/**/+layout.svelte');
  const errorModules = import.meta.glob('/src/routes/**/+error.svelte');

  // Find root layout
  for (const [filePath, loader] of Object.entries(layoutModules)) {
    if (filePath.endsWith('/routes/+layout.svelte')) {
      layoutComponentLoader = loader as any;
      break;
    }
  }

  // Find root error page
  for (const [filePath, loader] of Object.entries(errorModules)) {
    if (filePath.endsWith('/routes/+error.svelte')) {
      errorComponentLoader = loader as any;
      break;
    }
  }

  const entries: RouteEntry[] = [];

  for (const [filePath, loader] of Object.entries(pageModules)) {
    // Convert /src/routes/items/[id]/+page.svelte -> /items/:id
    let routePath = filePath
      .replace(/^\/src\/routes/, '')
      .replace(/\/\+page\.svelte$/, '');

    if (routePath === '') routePath = '/';

    const paramNames: string[] = [];
    // Convert [param] -> ([^/]+)
    const regexPattern = routePath
      .replace(/\[([^\]]+)\]/g, (_, name) => {
        paramNames.push(name);
        return '([^/]+)';
      })
      .replace(/\//g, '\\/');

    const pattern = new RegExp(`^${regexPattern}\\/?$`);

    entries.push({
      pattern,
      paramNames,
      loadPage: loader as any,
      path: routePath,
    });
  }

  // Sort routes: exact static paths first, then dynamic paths with params, root / last
  entries.sort((a, b) => {
    if (a.path === '/') return 1;
    if (b.path === '/') return -1;
    const aParams = a.paramNames.length;
    const bParams = b.paramNames.length;
    if (aParams !== bParams) return aParams - bParams;
    return b.path.length - a.path.length;
  });

  routes = entries;
}

export function matchRoute(pathname: string) {
  for (const r of routes) {
    const match = pathname.match(r.pattern);
    if (match) {
      const extractedParams: Record<string, string> = {};
      r.paramNames.forEach((name, idx) => {
        extractedParams[name] = decodeURIComponent(match[idx + 1] || '');
      });
      return {
        entry: r,
        params: extractedParams,
      };
    }
  }
  return null;
}

export function getLayoutLoader() {
  return layoutComponentLoader;
}

export function getErrorLoader() {
  return errorComponentLoader;
}

export function goto(href: string, options: { replace?: boolean } = {}) {
  if (typeof window === 'undefined') return;

  const targetUrl = new URL(href, window.location.origin);
  if (options.replace) {
    window.history.replaceState({}, '', targetUrl.href);
  } else {
    window.history.pushState({}, '', targetUrl.href);
  }

  page.url = targetUrl;
  window.scrollTo(0, 0);
}

export function initClientRouter() {
  if (typeof window === 'undefined') return;

  setupRoutes();

  // Listen for browser forward/back buttons
  window.addEventListener('popstate', () => {
    page.url = new URL(window.location.href);
  });

  // Intercept standard <a href="..."> clicks for SPA routing
  document.addEventListener('click', (e) => {
    const target = (e.target as HTMLElement).closest('a');
    if (!target) return;

    // Skip if modified click, middle click, download, or external target
    if (
      e.defaultPrevented ||
      e.button !== 0 ||
      e.metaKey ||
      e.ctrlKey ||
      e.shiftKey ||
      e.altKey ||
      target.target === '_blank' ||
      target.hasAttribute('download')
    ) {
      return;
    }

    const href = target.getAttribute('href');
    if (!href || href.startsWith('#') || href.startsWith('mailto:') || href.startsWith('tel:')) {
      return;
    }

    // Skip API, health, and static OpenAPI endpoints
    if (href.startsWith('/api') || href.startsWith('/health') || href.startsWith('/openapi.json')) {
      return;
    }

    const url = new URL(href, window.location.origin);
    if (url.origin === window.location.origin) {
      e.preventDefault();
      goto(url.pathname + url.search + url.hash);
    }
  });
}

// --- Auth guards ---------------------------------------------------------------
// `public`: anyone. `auth`: any signed-in user. `[module, action]`: needs that
// permission. Longest matching prefix wins; unknown paths need sign-in.
// UX only — the API enforces the same rules on every request.
export type Access = 'public' | 'auth' | [string, 'read' | 'write' | 'update' | 'delete' | 'approve'];
export const ACCESS: Record<string, Access> = {
  '/': 'public',
  '/login': 'public',
  '/health': 'public',
  '/reset-password': 'public',
  '/verify-email': 'public',
  '/accept-invite': 'public',
  '/profile': 'auth',
  '/settings': 'auth',
  '/tenants': 'auth',
  '/jobs': ['jobs', 'read'],
  '/audit': ['audit', 'read'],
  '/api-keys': ['api_keys', 'read'],
  '/admin/roles': ['roles', 'read'],
  '/admin/providers': 'auth',
  '/admin': ['users', 'read'],
  // gen:crud access
};

export function accessFor(path: string): Access {
  const key = Object.keys(ACCESS)
    .filter((k) => path === k || (k !== '/' && path.startsWith(k + '/')))
    .sort((a, b) => b.length - a.length)[0];
  return key ? ACCESS[key] : 'auth';
}
