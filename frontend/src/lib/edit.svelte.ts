// Edit store for optimistically-locked records (dbmr `version` column).
// save() sends the version it loaded; on 409 it fetches the server's copy into
// `conflict` and keeps the user's draft, so the UI can offer reload or overwrite.
import { ApiError } from './api';

type Versioned = { version?: number };

export class EditStore<T extends Versioned> {
  base = $state<T | null>(null);
  draft = $state<Partial<T>>({});
  conflict = $state<T | null>(null);
  saving = $state(false);
  error = $state('');

  constructor(
    private load: (current: T) => Promise<T>,
    private persist: (current: T, body: Partial<T>) => Promise<T>,
  ) {}

  open(record: T, fields: (keyof T)[]) {
    this.base = record;
    this.draft = Object.fromEntries(fields.map((f) => [f, record[f]])) as Partial<T>;
    this.conflict = null;
    this.error = '';
  }

  close() {
    this.base = null;
    this.conflict = null;
  }

  /** Resolves to the saved record, or null on conflict/error (see `conflict` / `error`). */
  async save(): Promise<T | null> {
    const cur = this.base;
    if (!cur) return null;
    this.saving = true;
    this.error = '';
    try {
      const saved = await this.persist(cur, { ...this.draft, version: cur.version } as Partial<T>);
      this.base = null;
      return saved;
    } catch (e) {
      if (e instanceof ApiError && e.status === 409) {
        this.conflict = await this.load(cur);
      } else {
        this.error = e instanceof Error ? e.message : String(e);
      }
      return null;
    } finally {
      this.saving = false;
    }
  }

  /** Discard my draft, continue from the server's version. */
  reload() {
    if (!this.conflict) return;
    this.open(this.conflict, Object.keys(this.draft) as (keyof T)[]);
  }

  /** Keep my draft, retry against the server's version. */
  overwrite() {
    if (!this.conflict || !this.base) return Promise.resolve(null);
    this.base = { ...this.base, version: this.conflict.version };
    this.conflict = null;
    return this.save();
  }
}
