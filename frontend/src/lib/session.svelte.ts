import { api, type User } from './api';

class SessionStore {
  user = $state<User | null>(null);
  token = $state<string | null>(localStorage.getItem('sprr_token'));
  isLoading = $state(true);

  isAuthenticated = $derived(!!this.token && !!this.user);

  constructor() {
    this.init();
  }

  async init() {
    if (this.token) {
      try {
        const res = await api.me(this.token);
        this.user = res.user;
      } catch {
        this.clear();
      }
    }
    this.isLoading = false;
  }

  async checkAuth() {
    return this.init();
  }

  setSession(token: string, user: User) {
    this.token = token;
    this.user = user;
    localStorage.setItem('sprr_token', token);
  }

  clear() {
    this.token = null;
    this.user = null;
    localStorage.removeItem('sprr_token');
  }

  async logout() {
    if (this.token) {
      try {
        await api.logout(this.token);
      } catch {
        // ignore
      }
    }
    this.clear();
  }
}

export const session = new SessionStore();
