import type { DisplayState } from './types';

/**
 * Worst-state order decided in ADR 0020 (AC15). The API supplies each state (the core is the single
 * authority, Q6); the front ranks states only to sort and filter.
 * unreachable > alert > warning = stale > unknown > information > nothing to report > fine.
 */
export const STATE_RANK: Record<DisplayState, number> = {
  unreachable: 0,
  alert: 1,
  warning: 2,
  stale: 2,
  unknown: 3,
  information: 4,
  nothing_to_report: 5,
  fine: 6,
};

/** The states that count in "needs attention" (ADR 0020): unreachable and stale count, information does not. */
export const COUNTED_STATES: readonly DisplayState[] = ['unreachable', 'alert', 'warning', 'stale'];
export const isCounted = (s: DisplayState) => COUNTED_STATES.includes(s);

export const compareStates = (a: DisplayState, b: DisplayState) => STATE_RANK[a] - STATE_RANK[b];

/** The word shown with every state: status is an icon plus a word, never colour alone. */
export const STATE_WORD: Record<DisplayState, string> = {
  unreachable: 'unreachable',
  alert: 'alert',
  warning: 'warning',
  stale: 'data stale',
  unknown: 'unknown',
  information: 'information',
  nothing_to_report: 'nothing to report',
  fine: 'all good',
};
