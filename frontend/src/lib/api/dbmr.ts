import { createDbmrClient } from 'svelte-multistyle-ui';
import { csrfToken, unauthorized } from './index';

/**
 * svelte-multistyle-ui `createDbmrClient` for a dbmr collection (pairs with `<CrudView>`).
 * Adds the CSRF header, and sends DISCOVER as `POST` + `X-HTTP-Method-Override: DISCOVER`
 * (supported by dbmr 0.0.4+): the Vite dev proxy (Node) and some load balancers reject
 * custom HTTP methods outright.
 */
export function dbmr(base: string, idField: string) {
  return createDbmrClient(base, {
    idField,
    versionField: 'version',
    headers: () => {
      const token = csrfToken();
      return token ? { 'x-csrf-token': token } : {};
    },
    fetch: (url: string, init: RequestInit = {}) => {
      if (init.method === 'DISCOVER') {
        const headers = new Headers(init.headers);
        headers.set('x-http-method-override', 'DISCOVER');
        init = { ...init, method: 'POST', headers };
      }
      return globalThis.fetch(url, init).then((res) => {
        if (res.status === 401) unauthorized.dispatchEvent(new Event('401'));
        return res;
      });
    },
  });
}
