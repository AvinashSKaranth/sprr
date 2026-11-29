// Standardized Toast Notification Store (Svelte 5 Runes)

export type ToastKind = 'success' | 'danger' | 'info' | 'warning';

export interface ToastItem {
  id: number;
  kind: ToastKind;
  message: string;
}

class ToastStore {
  items = $state<ToastItem[]>([]);
  private nextId = 1;

  show(message: string, kind: ToastKind = 'info', durationMs = 4000) {
    const id = this.nextId++;
    this.items = [...this.items, { id, kind, message }];
    if (durationMs > 0 && typeof setTimeout !== 'undefined') {
      setTimeout(() => this.dismiss(id), durationMs);
    }
    return id;
  }

  success(message: string, durationMs = 3500) {
    return this.show(message, 'success', durationMs);
  }

  error(message: string, durationMs = 5000) {
    return this.show(message, 'danger', durationMs);
  }

  info(message: string, durationMs = 3500) {
    return this.show(message, 'info', durationMs);
  }

  warning(message: string, durationMs = 4500) {
    return this.show(message, 'warning', durationMs);
  }

  dismiss(id: number) {
    this.items = this.items.filter((t) => t.id !== id);
  }

  clear() {
    this.items = [];
  }
}

export const toast = new ToastStore();
