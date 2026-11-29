import { api, unauthorized, type Perm, type User } from './api';

export type Action = 'read' | 'write' | 'update' | 'delete' | 'approve';

class SessionStore {
  user = $state<User | null>(null);
  isLoading = $state(true);
  isAuthenticated = $derived(!!this.user);

  constructor() {
    unauthorized.addEventListener('401', () => (this.user = null));
    this.init();
  }

  /** The session cookie is HttpOnly, so ask the server who we are. */
  async init() {
    try {
      this.user = (await api.me()).user;
    } catch {
      this.user = null;
    }
    this.isLoading = false;
  }

  checkAuth() {
    return this.init();
  }

  setUser(user: User) {
    this.user = user;
  }

  /** Mirrors the backend matrix; the server still enforces every call. */
  can(module: string, action: Action = 'read'): boolean {
    const u = this.user;
    if (!u) return false;
    if (u.is_superadmin) return true;
    const p: Perm | undefined = u.permissions[module];
    return !!p?.[action];
  }

  async logout() {
    try {
      await api.logout();
    } catch {
      // already gone
    }
    this.user = null;
  }
}

export const session = new SessionStore();
