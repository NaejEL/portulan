import { useEffect, useMemo, useState } from 'react';
import { Table, TextInput, Select } from '@mantine/core';
import { IconSearch, IconArrowUp, IconArrowDown, IconArrowsSort } from '@tabler/icons-react';
import { useApp } from '../app/context';
import { runsOn, type EntityView } from '../app/model';
import { STATE_RANK, isCounted } from '../api/state';
import { PageHeader, StatusTag, CoverageMeter, TYPE_WORD, TYPE_PLURAL, Loading, NotProvided } from '../ui/bits';
import { TYPE_ICON, kindOf } from '../ui/icons';
import { coverageDegree } from '../api/format';

type Col = 'name' | 'type' | 'role' | 'address' | 'host' | 'coverage' | 'state';
const TYPES = ['all', 'equipment', 'guest', 'service', 'network', 'unknown'] as const;

function hostLabel(v: EntityView): string {
  if (!v.parent) return '~';
  return v.parent.type === 'guest' ? `${v.parent.name} on ${v.e.host_id ?? ''}` : v.parent.name;
}

function val(v: EntityView, c: Col): string | number {
  switch (c) {
    case 'name': return v.e.name.toLowerCase();
    case 'type': return kindOf(v.e);
    case 'role': return v.e.role ?? '~';
    case 'address': return (v.e.address ?? '~').split(/[./:]/).map((x) => x.padStart(3, '0')).join('.');
    case 'host': return hostLabel(v);
    case 'coverage': return coverageDegree(v.e.coverage);
    case 'state': return STATE_RANK[v.e.state];
  }
}

export function InventoryPage({ focus, hostParam, typeParam }: { focus: string | null; hostParam: string | null; typeParam: string | null }) {
  const { ix, open, loading, isPhone } = useApp();
  const [q, setQ] = useState('');
  const [type, setType] = useState<string>(typeParam && (TYPES as readonly string[]).includes(typeParam) ? typeParam : 'all');
  const [state, setState] = useState<string>('any');
  const [host, setHost] = useState<string>(hostParam ?? 'any');
  const [sort, setSort] = useState<{ c: Col; dir: 1 | -1 }>({ c: 'state', dir: 1 });

  useEffect(() => { setHost(hostParam ?? 'any'); }, [hostParam]);
  useEffect(() => { if (typeParam && (TYPES as readonly string[]).includes(typeParam)) setType(typeParam); }, [typeParam]);

  useEffect(() => {
    if (!focus) return;
    const el = document.getElementById(`row-${focus}`);
    el?.scrollIntoView({ block: 'center' });
    el?.focus({ preventScroll: true });
  }, [focus, loading]);

  const ents = ix.views;
  const rows = useMemo(() => {
    const needle = q.toLowerCase();
    return ents
      .filter((v) => type === 'all' || kindOf(v.e) === type)
      .filter((v) => state === 'any' || (state === 'attention' ? isCounted(v.e.state) : state === 'frozen' ? v.e.state === 'unreachable' : state === 'unknown' ? v.e.opaque || v.e.state === 'unknown' : !isCounted(v.e.state) && v.e.state !== 'unknown'))
      .filter((v) => host === 'any' || v.e.id === host || (v.e.host_id === host))
      .filter((v) => !needle || [v.e.name, v.e.role, v.e.address, v.parent?.name, v.e.mac].some((x) => x?.toLowerCase().includes(needle)))
      .sort((a, b) => { const x = val(a, sort.c), y = val(b, sort.c); return (x < y ? -1 : x > y ? 1 : a.e.name.localeCompare(b.e.name)) * sort.dir; });
  }, [ents, q, type, state, host, sort]);

  const Th = ({ c, children, w }: { c: Col; children: string; w?: number }) => {
    const on = sort.c === c;
    const I = on ? (sort.dir === 1 ? IconArrowUp : IconArrowDown) : IconArrowsSort;
    return (
      <Table.Th style={w ? { width: w } : undefined} aria-sort={on ? (sort.dir === 1 ? 'ascending' : 'descending') : 'none'}>
        <button type="button" className={`th-btn ${on ? 'on' : ''}`} onClick={() => setSort({ c, dir: on ? (sort.dir === 1 ? -1 : 1) : 1 })}>
          {children}<I size={13} aria-hidden />
        </button>
      </Table.Th>
    );
  };

  const runsLabel = (id: string) => {
    const groups = runsOn(ix, id);
    const g = groups.filter((x) => x.guest).length;
    const sv = groups.reduce((a, x) => a + x.services.length, 0);
    return [g && `${g} guest${g > 1 ? 's' : ''}`, sv && `${sv} service${sv > 1 ? 's' : ''}`].filter(Boolean).join(' · ');
  };
  const count = (t: string) => (t === 'all' ? ents.length : ents.filter((v) => kindOf(v.e) === t).length);
  const equipment = ents.filter((v) => v.e.type === 'equipment' && !v.e.opaque);

  return (
    <>
      <PageHeader title="Inventory" sub="Every equipment, guest, service and network Portulan knows of, with how well it knows each one.">
        <TextInput leftSection={<IconSearch size={15} />} placeholder="Name, role, address…" aria-label="Search the inventory" value={q} onChange={(e) => setQ(e.currentTarget.value)} w={isPhone ? '100%' : 220} />
        <Select aria-label="Filter by host" value={host} onChange={(v) => setHost(v ?? 'any')} allowDeselect={false} w={isPhone ? '100%' : 210}
          data={[{ value: 'any', label: 'Any host' }, ...equipment.map((v) => ({ value: v.e.id, label: `Runs on ${v.e.name}` }))]} />
        <Select aria-label="Filter by state" value={state} onChange={(v) => setState(v ?? 'any')} allowDeselect={false} w={isPhone ? '100%' : 200}
          data={[{ value: 'any', label: 'Any state' }, { value: 'attention', label: 'Needs attention' }, { value: 'frozen', label: 'Source unreachable' }, { value: 'unknown', label: 'Unknown (opaque)' }, { value: 'ok', label: 'All good' }]} />
      </PageHeader>

      <div className="tabs-row" role="tablist" aria-label="Entity type">
        {TYPES.map((t) => (
          <button key={t} type="button" role="tab" aria-selected={type === t} className={`tab ${type === t ? 'on' : ''}`} onClick={() => setType(t)}>
            {t === 'all' ? 'All' : TYPE_PLURAL[t]}<span className="tab-n">{loading ? '–' : count(t)}</span>
          </button>
        ))}
      </div>

      <section className="card">
        {loading ? <div className="card-body"><Loading lines={8} /></div> : isPhone ? (
          <ul className="inv-cards">
            {rows.map((v) => { const I = TYPE_ICON[kindOf(v.e)]; return (
              <li key={v.e.id}>
                <button type="button" id={`row-${v.e.id}`} className={`inv-card ${focus === v.e.id ? 'is-focus' : ''}`} onClick={() => open({ kind: 'entity', id: v.e.id })}>
                  <span className="inv-card-top"><I size={16} aria-hidden /><b className="mono">{v.e.name}</b><span className="muted small">{TYPE_WORD[kindOf(v.e)]}{v.e.role ? ` · ${v.e.role}` : ''}</span></span>
                  <span className="inv-card-meta"><StatusTag level={v.level}>{v.word}</StatusTag>{v.e.address && <span className="mono small muted">{v.e.address}</span>}</span>
                </button>
              </li>); })}
          </ul>
        ) : (
          <Table className="tbl" highlightOnHover verticalSpacing={9} horizontalSpacing="md" stickyHeader stickyHeaderOffset={56}>
            <Table.Thead>
              <Table.Tr>
                <Th c="name">Name</Th><Th c="type" w={130}>Type</Th><Th c="role">Role</Th><Th c="address">Address</Th>
                <Th c="host">Runs on</Th><Th c="coverage" w={240}>Coverage</Th><Th c="state" w={210}>State</Th>
              </Table.Tr>
            </Table.Thead>
            <Table.Tbody>
              {rows.map((v) => { const k = kindOf(v.e); const I = TYPE_ICON[k]; return (
                <Table.Tr key={v.e.id} id={`row-${v.e.id}`} tabIndex={-1} className={`click-row ${focus === v.e.id ? 'is-focus' : ''}`} onClick={() => open({ kind: 'entity', id: v.e.id })}>
                  <Table.Td><button type="button" className="cell-btn" onClick={(ev) => { ev.stopPropagation(); open({ kind: 'entity', id: v.e.id }); }}>
                    <I size={16} stroke={1.7} aria-hidden /><span className={k === 'service' || k === 'network' ? '' : 'mono'}>{v.e.name}</span></button></Table.Td>
                  <Table.Td>{TYPE_WORD[k]}</Table.Td>
                  <Table.Td>{v.e.role ?? <span className="muted">none</span>}</Table.Td>
                  <Table.Td>{v.e.address ? <span className="mono">{v.e.address}</span> : <NotProvided />}</Table.Td>
                  <Table.Td>{v.parent ? <span className="mono">{v.parent.type === 'guest' ? <>{v.parent.name} <span className="muted">on {ix.byId.get(v.e.host_id ?? '')?.name ?? v.e.host_id}</span></> : v.parent.name}</span>
                    : v.e.type === 'equipment' && runsLabel(v.e.id) ? <button type="button" className="link-btn small" onClick={(ev) => { ev.stopPropagation(); setHost(v.e.id); }}>{runsLabel(v.e.id)} →</button> : <span className="muted">none</span>}</Table.Td>
                  <Table.Td><CoverageMeter c={v.e.coverage} /></Table.Td>
                  <Table.Td><StatusTag level={v.level}>{v.word}</StatusTag></Table.Td>
                </Table.Tr>); })}
            </Table.Tbody>
          </Table>
        )}
        {!loading && !rows.length && <p className="muted center pad">Nothing matches these filters. {ents.length} entities in total.</p>}
      </section>
      <p className="muted small foot-note">{loading ? '' : `${rows.length} of ${ents.length} shown. `}Coverage degree: 1 declared, 2 seen from outside, 3 module in read, 4 module with roles.</p>
    </>
  );
}
