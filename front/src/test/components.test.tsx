import { afterEach, expect, test, vi } from 'vitest';
import { cleanup, fireEvent, render } from '@testing-library/react';
import type { ReactNode } from 'react';
import { MantineProvider } from '@mantine/core';
import { AdminBox } from '../modals/AdminBox';
import { StateBadge } from '../ui/bits';
import { runLevel, type EntityView } from '../app/model';
import { STATE_WORD } from '../api/state';
// @ts-expect-error the mock is plain JavaScript
import { runDisplayState } from '../../mock/world.mjs';
import { DISPLAY_STATES, type AdminAddress, type RunState } from '../api/types';

afterEach(cleanup);

const wrap = (n: ReactNode) => <MantineProvider>{n}</MantineProvider>;

const admin = (p: Partial<AdminAddress>): AdminAddress => ({ discovered: null, declared: null, effective: null, origin: null, ...p });

test('status_badge_has_icon_and_word', () => {
  for (const state of DISPLAY_STATES) {
    const { container, unmount } = render(wrap(<StateBadge state={state} />));
    const badge = container.querySelector('.tag');
    expect(badge, state).not.toBeNull();
    expect(badge!.querySelector('svg'), `${state} has an icon`).not.toBeNull();
    expect(badge!.textContent?.trim(), `${state} has a visible word`).toBe(STATE_WORD[state]);
    unmount();
  }
});

test('admin_link_schemes', () => {
  // A discovered address that is not http or https is shown as text, never as a link.
  for (const bad of ['javascript:alert(1)', 'data:text/html,x']) {
    const { container, unmount } = render(wrap(
      <AdminBox admin={admin({ discovered: bad, effective: bad, origin: 'discovered' })} name="svc" onSet={() => undefined} onClear={() => undefined} />));
    expect(container.textContent).toContain(bad);
    expect(container.querySelector('a'), bad).toBeNull();
    unmount();
  }

  // An https address is an anchor that opens a new tab without leaking the opener.
  const good = 'https://admin.example/ui';
  const shown = render(wrap(<AdminBox admin={admin({ discovered: good, effective: good, origin: 'discovered' })} name="svc" onSet={() => undefined} onClear={() => undefined} />));
  const a = shown.container.querySelector('a');
  expect(a).not.toBeNull();
  expect(a!.getAttribute('href')).toBe(good);
  expect(a!.getAttribute('target')).toBe('_blank');
  expect(a!.getAttribute('rel')).toBe('noopener noreferrer');
  shown.unmount();

  // The declare field refuses other schemes with a visible message and sends no write.
  const onSet = vi.fn();
  const form = render(wrap(<AdminBox admin={admin({})} name="svc" onSet={onSet} onClear={() => undefined} />));
  fireEvent.click(form.getByText('Declare address'));
  const input = form.getByLabelText(/Admin page address/);
  for (const bad of ['ftp://files.example/x', 'javascript:alert(1)']) {
    fireEvent.change(input, { target: { value: bad } });
    expect(form.getByText('Only an http:// or https:// address is accepted.')).toBeTruthy();
    fireEvent.submit(input.closest('form')!);
  }
  expect(onSet).not.toHaveBeenCalled();
  fireEvent.change(input, { target: { value: 'http://admin.example:8080/' } });
  fireEvent.submit(input.closest('form')!);
  expect(onSet).toHaveBeenCalledTimes(1);
  expect(onSet).toHaveBeenCalledWith('http://admin.example:8080/');
});

// The mock stands in for the core and computes the display state of a run state (ADR 0020); the front shows what it is given.
const svc = (run_state: RunState, must_run: boolean, level: EntityView['level'] = 'ok') =>
  ({ level, svc: { run_state, must_run, run_display_state: runDisplayState(run_state, must_run), endpoint: null, admin: admin({}) } }) as unknown as EntityView;

test('must_run_severity', () => {
  // The computation, on the side that stands in for the core.
  expect(runDisplayState('stopped', true)).toBe('alert');
  expect(runDisplayState('stopped', false)).toBe('information');
  expect(runDisplayState('restarting', true)).toBe('alert');
  expect(runDisplayState('running', true)).toBe('fine');
  expect(runDisplayState('running', false)).toBe('fine');
  // The front shows the state it is supplied with.
  expect(runLevel(svc('stopped', true))).toBe('alert');
  expect(runLevel(svc('stopped', false))).toBe('info');
  expect(runLevel(svc('restarting', true))).toBe('alert');
  expect(runLevel(svc('running', true))).toBe('ok');
  expect(runLevel(svc('running', false))).toBe('ok');
  // It does not derive anything from must_run: a supplied state wins over the flag.
  const given = { level: 'ok', svc: { run_state: 'stopped', must_run: true, run_display_state: 'information' } } as unknown as EntityView;
  expect(runLevel(given)).toBe('info');
  // A service on an unreachable host keeps its last known state, frozen.
  expect(runLevel(svc('stopped', true, 'frozen'))).toBe('frozen');
});
