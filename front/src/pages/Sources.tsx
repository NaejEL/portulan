import { useApp } from '../app/context';
import { PageHeader, StatusTag, StatusIcon, sourceLevel, SOURCE_WORD, Loading } from '../ui/bits';
import { SourceFacts } from '../ui/SourceFacts';
import { ago } from '../api/format';
import { useNow } from '../api/store';
import type { SourceState } from '../api/types';

const STATES: { s: SourceState; title: string; sub: string }[] = [
  { s: 'unreachable', title: 'Unreachable', sub: 'No answer. Their last values are shown frozen, with their age.' },
  { s: 'stale', title: 'Stale', sub: 'Answered, but not recently enough to trust. Still counted as answering.' },
  { s: 'reporting', title: 'Reporting', sub: 'Answering and sending values.' },
  { s: 'nothing_to_report', title: 'Nothing to report', sub: 'Answering, with nothing to say. Not the same as unreachable.' },
];

export function SourcesPage() {
  const { data, loading, open } = useApp();
  const now = useNow();
  return (
    <>
      <PageHeader title="Sources" sub="The modules Portulan reads from, and whether each one answers. A source that does not answer is never shown as having nothing to report." />
      <div className="kpi-row">
        {STATES.map(({ s, title }) => {
          const n = data.sources.filter((x) => x.state === s).length;
          const lv = sourceLevel(s);
          return (
            <div key={s} className="kpi" data-source-state={s}><span className="lbl"><StatusIcon level={lv} size={14} /> {title}</span>
              <b className={n && (s === 'unreachable' || s === 'stale') ? `lv-${lv}-txt` : ''}>{loading ? '–' : n}</b></div>
          );
        })}
      </div>
      {loading ? <section className="card"><div className="card-body"><Loading lines={8} /></div></section> : (
        <div className="stack-16">
          {!data.sources.length && <section className="card"><div className="card-body"><p className="muted">No source is configured yet.</p></div></section>}
          {STATES.map(({ s, title, sub }) => {
            const list = data.sources.filter((x) => x.state === s);
            if (!list.length) return null;
            return (
              <section key={s} className={`card ${s === 'unreachable' ? 'card-tone-frozen' : s === 'stale' ? 'card-tone-stale' : ''}`} data-source-group={s}>
                <header className="card-head"><div className="card-titles"><h3 className="card-title"><StatusIcon level={sourceLevel(s)} size={16} />{title} <span className="muted">· {list.length}</span></h3><p className="card-sub">{sub}</p></div></header>
                <ul className="src-list">
                  {list.map((x) => (
                    <li key={x.id}>
                      <button type="button" className="src-row" onClick={() => open({ kind: 'source', id: x.id })}>
                        <span className="src-main"><b>{x.module}</b><span className="muted small">{x.detail}</span></span>
                        <span className="mono src-target">{x.target}</span>
                        <span className={`mono small ${s === 'unreachable' ? 'lv-frozen-txt' : 'muted'}`}>{s === 'unreachable' ? 'last read ' : ''}{ago(x.last_contact, now)}</span>
                        <StatusTag level={sourceLevel(x.state)}>{SOURCE_WORD[x.state]}</StatusTag>
                      </button>
                      <SourceFacts s={x} />
                    </li>
                  ))}
                </ul>
              </section>
            );
          })}
        </div>
      )}
    </>
  );
}
