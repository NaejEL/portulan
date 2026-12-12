import { useEffect, useMemo, useRef, useState } from 'react';
import { Button, Modal, Select, Popover, Text, Group, UnstyledButton, TextInput } from '@mantine/core';
import { IconEdit, IconPlus, IconCheck, IconRestore, IconChevronDown, IconTrash, IconLayoutGridAdd } from '@tabler/icons-react';
import { useApp } from '../app/context';
import { PageHeader, Loading } from '../ui/bits';
import { NeedsAttention } from '../home/Attention';
import { SectionGrid } from '../home/Grid';
import type { Entity } from '../api/types';
import { CATALOGUE_TILES } from '../home/defs';
import { addTile, defaultLayout, loadHome, removeTile, saveHome, type Saved, type Section } from '../home/layout';

/** Equipment that get a hardware tile by default: the ones a module reads, in the order the core lists them. */
export function hardwareHosts(entities: Entity[]): string[] {
  return entities.filter((e) => e.type === 'equipment' && !e.opaque && e.coverage !== 'declared').map((e) => e.id);
}

function AddTileModal({ opened, onClose, sections, onAdd }: {
  opened: boolean; onClose: () => void; sections: Section[]; onAdd: (sec: string, t: (typeof CATALOGUE_TILES)[number], param?: string) => void;
}) {
  const { data } = useApp();
  const equipment = data.entities.filter((e) => e.type === 'equipment' && !e.opaque);
  const [sec, setSec] = useState(sections[0]?.id ?? '');
  const [host, setHost] = useState(equipment[0]?.id ?? '');
  useEffect(() => { if (!sections.some((s) => s.id === sec)) setSec(sections[0]?.id ?? ''); }, [sections, sec]);
  // Home can mount before the data arrives: pick the first equipment once the list is known.
  const firstEq = equipment[0]?.id ?? '';
  useEffect(() => { if (!equipment.some((e) => e.id === host)) setHost(firstEq); }, [equipment, host, firstEq]);
  const groups = ['Observe', 'Know'] as const;
  return (
    <Modal opened={opened} onClose={onClose} size={720} centered title={<div className="mtitle"><span className="kicker">Home · edit</span><span className="mtitle-main">Add a tile</span></div>}
      classNames={{ content: 'mcontent', header: 'mheader', body: 'mbody' }}>
      <Group grow mb="md" align="end">
        <Select label="Into section" data={sections.map((s) => ({ value: s.id, label: s.title }))} value={sec} onChange={(v) => v && setSec(v)} allowDeselect={false} />
        <Select label="Equipment (for hardware health)" data={equipment.map((h) => ({ value: h.id, label: h.name }))} value={host} onChange={(v) => v && setHost(v)} allowDeselect={false} />
      </Group>
      {groups.map((g) => (
        <div key={g} className="catalogue">
          <h4 className="msub">{g}</h4>
          <div className="cat-grid">
            {CATALOGUE_TILES.filter((t) => t.group === g).map((t) => (
              <UnstyledButton key={t.key} className="cat-item" disabled={!sec || (t.needsEquipment && !host)}
                onClick={() => { onAdd(sec, t, t.needsEquipment ? host : t.param); onClose(); }}>
                <b>{t.title}</b>
                <span className="muted small">{t.sub}</span>
              </UnstyledButton>
            ))}
          </div>
        </div>
      ))}
    </Modal>
  );
}

export function HomePage() {
  const { data, loading } = useApp();
  const [saved, setSaved] = useState<Saved | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [editing, setEditing] = useState(false);
  const [adding, setAdding] = useState(false);
  const [confirmReset, setConfirmReset] = useState(false);
  const [newSection, setNewSection] = useState('');
  const last = useRef('');
  const hosts = useMemo(() => hardwareHosts(data.entities), [data.entities]);

  // The layout is the user's, stored in the core. A user with none gets the default of ADR 0020.
  useEffect(() => {
    if (loading || saved) return;
    let live = true;
    loadHome()
      .then((s) => { if (live) { const v = s ?? defaultLayout(hosts); last.current = JSON.stringify(v); setSaved(v); } })
      .catch((e: unknown) => { if (live) { setError(e instanceof Error ? e.message : 'The layout could not be read.'); const v = defaultLayout(hosts); last.current = JSON.stringify(v); setSaved(v); } });
    return () => { live = false; };
  }, [loading, saved, hosts]);

  const persist = (next: Saved) => {
    const json = JSON.stringify(next);
    if (json === last.current) return;
    last.current = json;
    saveHome(next).then(() => setError(null)).catch((e: unknown) => setError(e instanceof Error ? `The layout could not be saved: ${e.message}` : 'The layout could not be saved.'));
  };
  const update = (f: (cur: Saved) => Saved) => setSaved((cur) => {
    if (!cur) return cur;
    const next = f(cur);
    persist(next);
    return next;
  });
  const setSection = (s: Section) => update((cur) => ({ ...cur, sections: cur.sections.map((x) => (x.id === s.id ? s : x)) }));
  const tiles = saved?.sections.reduce((a, s) => a + s.items.length, 0) ?? 0;

  return (
    <>
      <PageHeader title="Home" sub={editing ? 'Edit mode: drag a tile by its grip, resize from its corner, or use the arrow keys on the grip. Changes are saved to your account.' : 'What needs you now, then the tiles you chose. Select anything for its details.'}>
        {!editing && <Button variant="default" leftSection={<IconEdit size={16} />} onClick={() => setEditing(true)} disabled={!saved}>Edit layout</Button>}
        {editing && <>
          <Button variant="default" leftSection={<IconPlus size={16} />} onClick={() => setAdding(true)}>Add tile</Button>
          <Popover opened={confirmReset} onChange={setConfirmReset} position="bottom-end" withArrow shadow="md">
            <Popover.Target>
              <Button variant="default" leftSection={<IconRestore size={16} />} onClick={() => setConfirmReset((o) => !o)}>Reset</Button>
            </Popover.Target>
            <Popover.Dropdown>
              <Text size="sm" mb="xs">Put back the default tiles and sections?</Text>
              <Group gap="xs" justify="flex-end">
                <Button size="xs" variant="default" onClick={() => setConfirmReset(false)}>Cancel</Button>
                <Button size="xs" className="btn-danger" onClick={() => { update(() => defaultLayout(hosts)); setConfirmReset(false); }}>Reset layout</Button>
              </Group>
            </Popover.Dropdown>
          </Popover>
          <Button leftSection={<IconCheck size={16} />} onClick={() => setEditing(false)}>Done</Button>
        </>}
      </PageHeader>

      <NeedsAttention compact={editing} />

      {error && <p className="muted small" role="status">{error}</p>}

      {!saved && <section className="card"><div className="card-body"><Loading lines={6} /></div></section>}

      {saved?.sections.map((sec) => (
        <section key={sec.id} className={`gsec ${editing ? 'gsec-editing' : ''}`} aria-labelledby={`sec-${sec.id}`}>
          <div className="gsec-head">
            <UnstyledButton className="gsec-toggle" aria-expanded={!sec.collapsed} onClick={() => setSection({ ...sec, collapsed: !sec.collapsed })}>
              <IconChevronDown size={16} className={sec.collapsed ? 'rot-90' : ''} aria-hidden />
              <h2 id={`sec-${sec.id}`}>{sec.title}</h2>
              <span className="muted small">{sec.items.length} tile{sec.items.length === 1 ? '' : 's'}{sec.collapsed ? ' · collapsed' : ''}</span>
            </UnstyledButton>
            <span className="gsec-rule" aria-hidden />
            {editing && (
              <Button size="compact-sm" variant="subtle" color="gray" leftSection={<IconTrash size={14} />}
                aria-label={`Remove section ${sec.title}${sec.items.length ? ' and its tiles' : ''}`}
                onClick={() => update((cur) => ({ ...cur, sections: cur.sections.filter((x) => x.id !== sec.id) }))}>Remove section</Button>
            )}
          </div>
          {!sec.collapsed && (sec.items.length
            ? <SectionGrid sec={sec} editing={editing} onChange={setSection} onRemoveTile={(i) => setSection(removeTile(sec, i))} />
            : <div className="gsec-empty"><p className="muted">This section has no tile yet.</p><Button size="xs" variant="default" leftSection={<IconPlus size={14} />} onClick={() => { setEditing(true); setAdding(true); }}>Add a tile</Button></div>)}
        </section>
      ))}

      {editing && saved && (
        <form className="add-section" onSubmit={(e) => {
          e.preventDefault(); const t = newSection.trim(); if (!t) return;
          update((cur) => ({ ...cur, sections: [...cur.sections, { id: `s-${Date.now().toString(36)}`, title: t, collapsed: false, items: [], layouts: { lg: [], md: [] } }] }));
          setNewSection('');
        }}>
          <IconLayoutGridAdd size={18} aria-hidden />
          <TextInput aria-label="New section name" placeholder="New section name" value={newSection} onChange={(e) => setNewSection(e.currentTarget.value)} />
          <Button type="submit" variant="default" disabled={!newSection.trim()}>Add section</Button>
        </form>
      )}

      {saved && !tiles && !editing && <p className="muted center small">No tiles. Use Edit layout to add some, or Settings to reset the layout.</p>}

      <AddTileModal opened={adding} onClose={() => setAdding(false)} sections={saved?.sections ?? []}
        onAdd={(sid, t, p) => update((cur) => ({
          ...cur,
          sections: cur.sections.map((s) => (s.id === sid ? addTile(s, t.type, p) : s)),
        }))} />
    </>
  );
}
