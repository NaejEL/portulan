import { createTheme, Button, type CSSVariablesResolver, type MantineColorsTuple } from '@mantine/core';

// Only used where Mantine needs a concrete tuple; every visible colour is overridden by the
// semantic tokens (see palettes.ts).
const steel: MantineColorsTuple = ['#eaf2f8', '#d4e4f0', '#a9c8e0', '#7eacd0', '#5a9cc8', '#3a7ca5', '#2c5f8d', '#1e4164', '#152f49', '#0c1d2e'];

// System font stacks only: no web font, no CDN, nothing fetched at run time.
export const SANS = '-apple-system, BlinkMacSystemFont, "Segoe UI", Roboto, Oxygen, Ubuntu, Cantarell, "Fira Sans", "Droid Sans", "Helvetica Neue", Arial, sans-serif';
export const MONO = '"SF Mono", Monaco, Inconsolata, "Fira Mono", "Droid Sans Mono", "Source Code Pro", Consolas, "Liberation Mono", monospace';

export const theme = createTheme({
  colors: { steel },
  primaryColor: 'steel',
  fontFamily: SANS,
  fontFamilyMonospace: MONO,
  headings: { fontFamily: SANS, fontWeight: '700' },
  defaultRadius: 'sm',
  // Square corners: nothing is rounder than 4 px (AC21).
  radius: { xs: '2px', sm: '4px', md: '4px', lg: '4px', xl: '4px' },
  fontSizes: { xs: '12px', sm: '13px', md: '14px', lg: '16px', xl: '20px' },
  cursorType: 'pointer',
  focusRing: 'auto',
  components: {
    Modal: { defaultProps: { radius: 'sm', overlayProps: { backgroundOpacity: 0.6, blur: 2 }, transitionProps: { transition: 'pop', duration: 140 } } },
    Drawer: { defaultProps: { overlayProps: { backgroundOpacity: 0.6, blur: 2 } } },
    Tooltip: { defaultProps: { withArrow: true, openDelay: 250 } },
    // filled buttons take the text colour computed for the palette's accent (black or white, by contrast)
    Button: Button.extend({ defaultProps: { radius: 'sm' },
      vars: (_t, p) => ({ root: { '--button-color': !p.variant || p.variant === 'filled' ? 'var(--on-accent)' : undefined } as Record<string, string> }) }),
    Badge: { defaultProps: { radius: 'xs' } },
  },
});

const common = {
  '--mantine-color-body': 'var(--bg)',
  '--mantine-color-text': 'var(--fg)',
  '--mantine-color-bright': 'var(--fg-strong)',
  '--mantine-color-dimmed': 'var(--muted)',
  '--mantine-color-default': 'var(--panel)',
  '--mantine-color-default-hover': 'var(--raised)',
  '--mantine-color-default-color': 'var(--fg)',
  '--mantine-color-default-border': 'var(--line-strong)',
  '--mantine-color-placeholder': 'var(--muted)',
  '--mantine-color-anchor': 'var(--accent)',
  '--mantine-color-error': 'var(--alert)',
  '--mantine-primary-color-filled': 'var(--accent)',
  '--mantine-primary-color-filled-hover': 'color-mix(in srgb, var(--accent) 85%, var(--fg-strong))',
  '--mantine-primary-color-light': 'var(--accent-soft)',
  '--mantine-primary-color-light-hover': 'color-mix(in srgb, var(--accent) 26%, transparent)',
  '--mantine-primary-color-light-color': 'var(--accent)',
  '--mantine-primary-color-contrast': 'var(--on-accent)',
  '--mantine-color-steel-filled': 'var(--accent)',
  '--mantine-color-steel-filled-hover': 'color-mix(in srgb, var(--accent) 85%, var(--fg-strong))',
  '--mantine-color-steel-light': 'var(--accent-soft)',
  '--mantine-color-steel-light-color': 'var(--accent)',
  '--mantine-color-steel-outline': 'var(--accent)',
};

export const resolver: CSSVariablesResolver = () => ({
  variables: {},
  light: {
    ...common,
    '--mantine-color-gray-0': 'var(--raised)', '--mantine-color-gray-1': 'var(--raised)',
    '--mantine-color-gray-2': 'var(--line)', '--mantine-color-gray-3': 'var(--line)',
    '--mantine-color-gray-4': 'var(--line-strong)', '--mantine-color-gray-5': 'var(--muted)',
    '--mantine-color-gray-6': 'var(--muted)', '--mantine-color-gray-7': 'var(--fg)',
    '--mantine-color-gray-8': 'var(--fg)', '--mantine-color-gray-9': 'var(--fg-strong)',
  },
  dark: {
    ...common,
    '--mantine-color-dark-0': 'var(--fg)', '--mantine-color-dark-1': 'var(--fg)',
    '--mantine-color-dark-2': 'var(--muted)', '--mantine-color-dark-3': 'var(--muted)',
    '--mantine-color-dark-4': 'var(--line-strong)', '--mantine-color-dark-5': 'var(--line)',
    '--mantine-color-dark-6': 'var(--panel)', '--mantine-color-dark-7': 'var(--bg)',
    '--mantine-color-dark-8': 'var(--bg)', '--mantine-color-dark-9': 'var(--bg)',
  },
});
