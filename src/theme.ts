import type { ThemeMode } from './api';

export type ResolvedTheme = 'light' | 'dark';

const THEME_DESCRIPTIONS: Record<ThemeMode, string> = {
  system: 'Follows your operating system appearance automatically.',
  light: 'Always uses the light appearance.',
  dark: 'Always uses the dark appearance.',
};

export class ThemeManager {
  private preference: ThemeMode = 'system';
  private mediaQuery: MediaQueryList;
  private onChangeCallbacks: Array<(pref: ThemeMode, resolved: ResolvedTheme) => void> = [];

  constructor() {
    this.mediaQuery = window.matchMedia('(prefers-color-scheme: dark)');
    this.mediaQuery.addEventListener('change', () => {
      if (this.preference === 'system') {
        this.apply();
      }
    });
  }

  getPreference(): ThemeMode {
    return this.preference;
  }

  resolve(): ResolvedTheme {
    if (this.preference === 'light') return 'light';
    if (this.preference === 'dark') return 'dark';
    return this.mediaQuery.matches ? 'dark' : 'light';
  }

  getDescription(mode: ThemeMode = this.preference): string {
    return THEME_DESCRIPTIONS[mode];
  }

  setPreference(mode: ThemeMode): ResolvedTheme {
    this.preference = mode;
    return this.apply();
  }

  onChange(cb: (pref: ThemeMode, resolved: ResolvedTheme) => void): void {
    this.onChangeCallbacks.push(cb);
  }

  private apply(): ResolvedTheme {
    const resolved = this.resolve();
    document.documentElement.dataset.theme = resolved;
    document.documentElement.dataset.themePreference = this.preference;
    for (const cb of this.onChangeCallbacks) {
      cb(this.preference, resolved);
    }
    return resolved;
  }
}
