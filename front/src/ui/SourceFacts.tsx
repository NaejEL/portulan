import { IconKey, IconWorld, IconLockOpen2, IconServerCog } from '@tabler/icons-react';
import type { Source } from '../api/types';

/**
 * What a source exposes (Q17): the executor that runs on its target (ADR 0011), how it authenticates, with an
 * API credential marked weaker than an SSH key (ADR 0024), any internet access (ADR 0028), and an exchange
 * that travels in clear on the network (ADR 0011).
 */
export function SourceFacts({ s }: { s: Source }) {
  return (
    <ul className="srcfacts">
      <li data-fact="executor"><IconServerCog size={14} aria-hidden /> Executor: <b>{s.executor}</b></li>
      <li data-fact="access">
        <IconKey size={14} aria-hidden />{' '}
        {s.access_kind === 'ssh_key' && <>Access: <b>SSH key</b></>}
        {s.access_kind === 'api_credential' && <>Access: <b>API credential</b>, weaker than an SSH key</>}
        {s.access_kind === 'none' && <>Access: <b>no credential</b></>}
      </li>
      {s.internet.length > 0 && (
        <li data-fact="internet" className="lv-warn-txt"><IconWorld size={14} aria-hidden /> Reaches the internet: <b>{s.internet.join(', ')}</b></li>
      )}
      {s.in_clear && (
        <li data-fact="clear" className="lv-warn-txt"><IconLockOpen2 size={14} aria-hidden /> This exchange travels in clear on the network</li>
      )}
    </ul>
  );
}
