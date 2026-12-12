import { Tooltip, Menu, useMantineColorScheme } from '@mantine/core';
import { IconSun, IconMoon, IconDeviceDesktop, IconPalette, IconCheck } from '@tabler/icons-react';
import { PALETTES } from '../app/palettes';

/** Light, dark, or follow the system (ADR 0033). */
export function SchemeSwitch() {
  const { colorScheme, setColorScheme } = useMantineColorScheme();
  const opts = [
    { v: 'auto', label: 'Follow the system', icon: IconDeviceDesktop },
    { v: 'light', label: 'Light', icon: IconSun },
    { v: 'dark', label: 'Dark', icon: IconMoon },
  ] as const;
  return (
    <div className="seg" role="radiogroup" aria-label="Colour scheme">
      {opts.map(({ v, label, icon: I }) => (
        <Tooltip key={v} label={label}>
          <button type="button" role="radio" aria-checked={colorScheme === v} aria-label={label}
            className={colorScheme === v ? 'on' : ''} onClick={() => setColorScheme(v)}>
            <I size={16} stroke={1.8} />
          </button>
        </Tooltip>
      ))}
    </div>
  );
}

export function PaletteMenu({ palette, setPalette, compact }: { palette: string; setPalette: (p: string) => void; compact?: boolean }) {
  const cur = PALETTES.find((p) => p.id === palette) ?? PALETTES[0];
  return (
    <Menu position="bottom-end" width={240} shadow="md" withinPortal>
      <Menu.Target>
        <button type="button" className="hdr-btn" aria-label={`Palette: ${cur.name}. Change palette`}>
          <IconPalette size={16} stroke={1.8} />
          {!compact && <span>{cur.name}</span>}
          {!compact && <span className="sw-row" aria-hidden>
            {(['bg', 'panel', 'accent'] as const).map((k) => <i key={k} style={{ background: `var(--${k})` }} />)}
          </span>}
        </button>
      </Menu.Target>
      <Menu.Dropdown>
        <Menu.Label>Palette</Menu.Label>
        {PALETTES.map((p) => (
          <Menu.Item key={p.id} onClick={() => setPalette(p.id)} aria-current={p.id === palette ? 'true' : undefined}
            leftSection={<span className="sw-pair" aria-hidden>
              <i style={{ background: p.light.bg, borderColor: p.light.line }}><b style={{ background: p.light.accent }} /></i>
              <i style={{ background: p.dark.bg, borderColor: p.dark.line }}><b style={{ background: p.dark.accent }} /></i>
            </span>}
            rightSection={p.id === palette ? <IconCheck size={14} aria-label="current" /> : null}>
            {p.name}
          </Menu.Item>
        ))}
      </Menu.Dropdown>
    </Menu>
  );
}
