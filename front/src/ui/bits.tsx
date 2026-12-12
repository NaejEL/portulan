import type { ReactNode } from 'react';
import {
  IconAlertOctagon, IconAlertTriangle, IconInfoCircle, IconCircleCheck, IconPlugConnectedX,
  IconHelpHexagon, IconCircleDashed, IconClockPause,
} from '@tabler/icons-react';
import { Skeleton } from '@mantine/core';
import { COVERAGE_LABEL, coverageDegree } from '../api/format';
import { STATE_WORD } from '../api/state';
import type { Coverage, DisplayState, Freshness, SourceState } from '../api/types';
import { levelOf, type Level } from '../app/model';

export type { Level };

const ICON: Record<Level, typeof IconAlertOctagon> = {
  alert: IconAlertOctagon, warn: IconAlertTriangle, info: IconInfoCircle, ok: IconCircleCheck,
  frozen: IconPlugConnectedX, unknown: IconHelpHexagon, quiet: IconCircleDashed, stale: IconClockPause,
};

export function StatusIcon({ level, size = 16 }: { level: Level; size?: number }) {
  const I = ICON[level];
  return <I size={size} stroke={2} className={`lv lv-${level}`} aria-hidden />;
}

/** Every status is a colour, an icon and a word: colour is never the only signal. */
export function StatusTag({ level, children, solid }: { level: Level; children: ReactNode; solid?: boolean }) {
  return (
    <span className={`tag tag-${level} ${solid ? 'tag-solid' : ''}`}>
      <StatusIcon level={level} size={13} />
      <span>{children}</span>
    </span>
  );
}

/** The badge of one of the eight display states, with its own icon and word. */
export function StateBadge({ state, word }: { state: DisplayState; word?: string | null }) {
  return <StatusTag level={levelOf(state)}>{word ?? STATE_WORD[state]}</StatusTag>;
}

export function sourceLevel(s: SourceState): Level {
  return s === 'reporting' ? 'ok' : s === 'nothing_to_report' ? 'quiet' : s === 'unreachable' ? 'frozen' : 'warn';
}
export const SOURCE_WORD: Record<SourceState, string> = {
  reporting: 'reporting', nothing_to_report: 'nothing to report', unreachable: 'unreachable', stale: 'stale',
};

export const FRESHNESS_WORD: Record<Freshness['status'], string> = {
  series_ended: 'series ended', update_available: 'update available', newer_series: 'newer series exists',
  lag_not_computed: 'lag not computed', current: 'up to date',
};

export const LEVEL_WORD: Record<string, string> = {
  firmware_os: 'firmware/OS', package: 'package', application: 'application', container_image: 'container image',
};

/** Card: angular, a title, a one-line explanation under it, optional actions on the right. */
export function Card({ title, sub, icon, actions, children, className = '', pad = true, tone }: {
  title: ReactNode; sub?: ReactNode; icon?: ReactNode; actions?: ReactNode; children: ReactNode;
  className?: string; pad?: boolean; tone?: Level;
}) {
  return (
    <section className={`card ${tone ? `card-tone-${tone}` : ''} ${className}`}>
      <header className="card-head">
        <div className="card-titles">
          <h3 className="card-title">{icon}{title}</h3>
          {sub && <p className="card-sub">{sub}</p>}
        </div>
        {actions && <div className="card-actions">{actions}</div>}
      </header>
      <div className={pad ? 'card-body' : 'card-body-flush'}>{children}</div>
    </section>
  );
}

/** Page header: a title and one explanatory line, with the page's own selectors on the right. */
export function PageHeader({ title, sub, children }: { title: string; sub: ReactNode; children?: ReactNode }) {
  return (
    <div className="page-head">
      <div>
        <h1 className="page-title">{title}</h1>
        <p className="page-sub">{sub}</p>
      </div>
      {children && <div className="page-tools">{children}</div>}
    </div>
  );
}

export function CoverageMeter({ c, label = true }: { c?: Coverage; label?: boolean }) {
  if (!c) return <span className="np">not provided</span>;
  const n = coverageDegree(c);
  return (
    <span className="cov" title={`Coverage degree ${n} of 4: ${COVERAGE_LABEL[c]}`}>
      <span className="cov-pips" aria-hidden>{[1, 2, 3, 4].map((i) => <i key={i} className={i <= n ? 'on' : ''} />)}</span>
      {label && <span className="cov-label">{n}/4 · {COVERAGE_LABEL[c]}</span>}
      {!label && <span className="sr-only">coverage {n} of 4, {COVERAGE_LABEL[c]}</span>}
    </span>
  );
}

export function Meter({ value, warnAt = 80, alertAt = 90, frozen }: { value: number; warnAt?: number; alertAt?: number; frozen?: boolean }) {
  const lv = frozen ? 'frozen' : value >= alertAt ? 'alert' : value >= warnAt ? 'warn' : 'ok';
  return (
    <div className={`meter meter-${lv}`} role="meter" aria-valuenow={value} aria-valuemin={0} aria-valuemax={100}>
      <i style={{ width: `${Math.min(100, value)}%` }} />
    </div>
  );
}

export function KV({ rows }: { rows: [ReactNode, ReactNode][] }) {
  return (
    <dl className="kv">
      {rows.map(([k, v], i) => (<div key={i}><dt>{k}</dt><dd>{v}</dd></div>))}
    </dl>
  );
}

export function NotProvided({ what = 'not provided' }: { what?: string }) {
  return <span className="np">{what}</span>;
}

/** Skeleton block while the first data has not arrived. */
export function Loading({ lines = 3, h = 14 }: { lines?: number; h?: number }) {
  return (
    <div className="stack-8 skeleton" aria-busy="true" aria-label="Loading">
      {Array.from({ length: lines }, (_, i) => <Skeleton key={i} height={h} width={`${92 - i * 14}%`} radius={2} />)}
    </div>
  );
}

export const TYPE_PLURAL: Record<string, string> = {
  equipment: 'Equipment', guest: 'Guests', service: 'Services', network: 'Networks', unknown: 'Unknown',
};
export const TYPE_WORD: Record<string, string> = {
  equipment: 'Equipment', guest: 'Guest', service: 'Service', network: 'Network', unknown: 'Unknown',
};
