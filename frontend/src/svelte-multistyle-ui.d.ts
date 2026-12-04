import type { Component } from 'svelte';

declare module 'svelte-multistyle-ui' {
  export interface CommonProps {
    style?: string;
    theme?: string;
    class?: string;
    [key: string]: any;
  }

  export const Card: Component<{ children?: any; padding?: string; elevated?: boolean } & CommonProps>;
  export const Alert: Component<{ children?: any; variant?: string; preset?: string; title?: string; icon?: string; dismissible?: boolean; ondismiss?: () => void } & CommonProps>;
  export const Button: Component<{ children?: any; variant?: string; onclick?: (e: MouseEvent) => void; disabled?: boolean } & CommonProps>;
  export const Input: Component<{ label?: string; placeholder?: string; value?: string; type?: string } & CommonProps>;
  export const Select: Component<{ label?: string; options?: any[]; value?: any } & CommonProps>;
  export const Chip: Component<{ children?: any; variant?: string } & CommonProps>;
  export const Modal: Component<{ open?: boolean; onclose?: () => void; children?: any } & CommonProps>;
  export function initMultistyleUI(config: { style?: string; theme?: string; mode?: 'light' | 'dark' | 'system' }): void;
}
