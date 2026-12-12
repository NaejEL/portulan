import { useState } from 'react';
import { Button, Popover, Text, Group, Modal, Switch, useMantineColorScheme } from '@mantine/core';
import { IconRestore, IconCheck } from '@tabler/icons-react';
import { useApp } from '../app/context';
import { PageHeader, Card, StatusTag, Loading } from '../ui/bits';
import { PALETTES } from '../app/palettes';
import { SchemeSwitch } from '../ui/ThemeControls';
import { defaultLayout, saveHome } from '../home/layout';
import { hardwareHosts } from './Home';
import { MustRunSwitch, RunTag } from '../modals/DetailModal';
import { store, useNow } from '../api/store';
import type { ModuleInfo } from '../api/types';

/** ADR 0020: every service, with a "must run" switch. A stopped service that must run is an alert, otherwise information. */
function MustRunCard() {
  const { ix, open, loading } = useApp();
  const svcs = ix.views.filter((v) => v.e.type === 'service')
    .sort((a, b) => (a.e.host_id ?? '').localeCompare(b.e.host_id ?? '') || a.e.name.localeCompare(b.e.name));
  const n = svcs.filter((v) => v.svc?.must_run).length;
  const where = (v: (typeof svcs)[number]) => (v.parent?.type === 'guest' ? `${v.parent.name} on ${ix.byId.get(v.e.host_id ?? '')?.name ?? v.e.host_id}` : v.parent?.name ?? '');
  return (
    <Card className="span-all" title="Services that must run" sub={`If a service you switch on here stops, it is an alert; otherwise a stop is information only. ${n} of ${svcs.length} switched on. Saved to your account.`}>
      {loading ? <Loading lines={4} /> : !svcs.length ? <p className="muted small">No service is known yet.</p> : (
        <table className="mr-table">
          <thead><tr><th scope="col">Must run</th><th scope="col">Service</th><th scope="col" className="mr-col-host">Runs on</th><th scope="col">State</th></tr></thead>
          <tbody>
            {svcs.map((v) => (
              <tr key={v.e.id} data-service={v.e.id}>
                <td><MustRunSwitch id={v.e.id} label={v.e.name} on={!!v.svc?.must_run} withHint={false} /></td>
                <td><button type="button" className="link-btn" onClick={() => open({ kind: 'entity', id: v.e.id })}>{v.e.name}</button>
                  <span className="mr-host mono small muted">{where(v)}</span></td>
                <td className="mono small mr-col-host">{where(v)}</td>
                <td><RunTag v={v} /></td>
              </tr>
            ))}
          </tbody>
        </table>
      )}
    </Card>
  );
}

/** ADR 0037: a method beyond GET is accepted only after an explicit opt-in here. */
function ModulesCard() {
  const { data, loading } = useApp();
  const [ask, setAsk] = useState<{ m: ModuleInfo; method: string } | null>(null);
  const [busy, setBusy] = useState(false);
  const [err, setErr] = useState<string | null>(null);
  const write = async (m: ModuleInfo, methods: string[]) => {
    setBusy(true); setErr(null);
    try { await store.setMethods(m.name, methods); } catch (e) { setErr(e instanceof Error ? e.message : 'The choice could not be saved.'); } finally { setBusy(false); }
  };
  return (
    <Card className="span-all" title="Modules" sub="The request methods each module declares. GET is always accepted. Anything else stays off until you turn it on here.">
      {loading ? <Loading lines={4} /> : !data.modules.length ? <p className="muted small">No module is loaded.</p> : (
        <ul className="mod-list">
          {data.modules.map((m) => (
            <li key={m.name} className="mod" data-module={m.name}>
              <div className="mod-head">
                <b className="mono">{m.name}</b>
                <span className="muted small">{m.kind} module</span>
                <StatusTag level={m.status === 'loaded' ? 'ok' : 'alert'}>{m.status}</StatusTag>
              </div>
              <div className="mod-methods">
                <Switch checked disabled label="GET" aria-label={`${m.name}: GET, always accepted`} description="always accepted" />
                {m.opt_in_methods.map((meth) => {
                  const on = m.opted_in_methods.includes(meth);
                  return (
                    <Switch key={meth} checked={on} disabled={busy} label={meth} aria-label={`${m.name}: accept ${meth}`}
                      description={on ? 'accepted, by you' : 'off'}
                      onChange={(e) => {
                        if (e.currentTarget.checked) setAsk({ m, method: meth });
                        else void write(m, m.opted_in_methods.filter((x) => x !== meth));
                      }} />
                  );
                })}
              </div>
              {!m.opt_in_methods.length && <p className="muted small">This module uses GET only.</p>}
            </li>
          ))}
        </ul>
      )}
      {err && <p className="lv-alert-txt small" role="alert">{err}</p>}
      <Modal opened={!!ask} onClose={() => setAsk(null)} centered title="Accept a request method?" classNames={{ content: 'mcontent', header: 'mheader', body: 'mbody' }}>
        {ask && <>
          <p>Module <b className="mono">{ask.m.name}</b> will be allowed to use <b className="mono">{ask.method}</b>, a method that can change things on the target.</p>
          <p className="muted small">Without your agreement only GET is accepted. You can turn it off again at any time.</p>
          <Group justify="flex-end" mt="md" gap="xs">
            <Button variant="default" onClick={() => setAsk(null)}>Cancel</Button>
            <Button onClick={() => { const a = ask; setAsk(null); void write(a.m, [...a.m.opted_in_methods, a.method].sort()); }}>Accept {ask.method} for {ask.m.name}</Button>
          </Group>
        </>}
      </Modal>
    </Card>
  );
}

export function SettingsPage() {
  const { palette, setPalette, data } = useApp();
  const { colorScheme } = useMantineColorScheme();
  const now = useNow();
  const [confirm, setConfirm] = useState(false);
  const [done, setDone] = useState<number | null>(null);
  const [err, setErr] = useState<string | null>(null);
  const reset = async () => {
    setConfirm(false);
    try { await saveHome(defaultLayout(hardwareHosts(data.entities))); setDone(now); setErr(null); } catch (e) { setErr(e instanceof Error ? e.message : 'The layout could not be reset.'); }
  };
  return (
    <>
      <PageHeader title="Settings" sub="Appearance, the Home layout, services that must run, and what modules may do." />
      <div className="settings-grid">
        <Card title="Palette" sub="Six palettes, each with a light and a dark variant. Nord is the default on first launch. Stored in this browser.">
          <div className="pal-grid" role="radiogroup" aria-label="Palette">
            {PALETTES.map((p) => (
              <button key={p.id} type="button" role="radio" aria-checked={palette === p.id} className={`pal ${palette === p.id ? 'on' : ''}`} onClick={() => setPalette(p.id)}>
                <span className="pal-prev" aria-hidden>
                  {(['light', 'dark'] as const).map((m) => (
                    <span key={m} className="pal-half" style={{ background: p[m].bg, color: p[m].fg, borderColor: p[m].line }}>
                      <span className="pal-card" style={{ background: p[m].panel, borderColor: p[m].line }}>
                        <i style={{ background: p[m].accent }} /><em style={{ background: p[m].muted }} />
                      </span>
                    </span>
                  ))}
                </span>
                <span className="pal-name">{p.name}{palette === p.id && <IconCheck size={14} aria-hidden />}</span>
              </button>
            ))}
          </div>
        </Card>
        <Card title="Colour scheme" sub="Follows the operating system until you choose. The same switch sits in the top bar.">
          <div className="row-12"><SchemeSwitch /><span className="muted small">Now: {colorScheme === 'auto' ? 'following the system' : colorScheme}</span></div>
        </Card>
        <Card title="Home layout" sub="Put back the default sections and tiles of Home.">
          <Popover opened={confirm} onChange={setConfirm} position="bottom-start" withArrow shadow="md">
            <Popover.Target>
              <Button variant="default" leftSection={<IconRestore size={16} />} onClick={() => setConfirm((o) => !o)}>Reset the Home layout</Button>
            </Popover.Target>
            <Popover.Dropdown>
              <Text size="sm" mb="xs">Your tiles, sizes and sections on Home will be replaced by the defaults.</Text>
              <Group gap="xs" justify="flex-end">
                <Button size="xs" variant="default" onClick={() => setConfirm(false)}>Cancel</Button>
                <Button size="xs" className="btn-danger" onClick={() => void reset()}>Reset</Button>
              </Group>
            </Popover.Dropdown>
          </Popover>
          {done !== null && <div className="mt-8"><StatusTag level="ok">layout reset</StatusTag></div>}
          {err && <p className="lv-alert-txt small" role="alert">{err}</p>}
        </Card>
        <MustRunCard />
        <ModulesCard />
      </div>
    </>
  );
}
