import { useState } from 'react';
import { Button, TextInput } from '@mantine/core';
import { IconExternalLink, IconPencil } from '@tabler/icons-react';
import { isHttpUrl } from '../api/format';
import type { AdminAddress } from '../api/types';

/** The address as plain text. The link is made only for an http or https address, below (AC12). */
function Addr({ url }: { url: string }) {
  return <span className="mono admin-url">{url}</span>;
}

/**
 * The way to a service's own web interface. Opens in a new tab; never embedded (ADR 0002).
 * ADR 0020: the address is discovered by a module when it can, and the user can declare or correct it; declared wins.
 */
export function AdminBox({ admin, name, onSet, onClear }: {
  admin: AdminAddress; name: string; onSet: (url: string) => void | Promise<void>; onClear: () => void | Promise<void>;
}) {
  const [editing, setEditing] = useState(false);
  const [draft, setDraft] = useState('');
  const [err, setErr] = useState<string | null>(null);
  // A refused or failed write keeps the form open and says why, instead of failing silently.
  const run = (p: void | Promise<void>) => {
    setErr(null);
    Promise.resolve(p).then(() => setEditing(false), (e: unknown) => setErr(e instanceof Error ? e.message : 'The address could not be saved.'));
  };
  const url = admin.effective;
  const origin = admin.origin === 'declared' ? 'declared by you' : admin.origin === 'discovered' ? 'discovered by a module' : undefined;
  const ok = isHttpUrl(draft.trim());
  const linkable = !!url && isHttpUrl(url);
  return (
    <div className={`admin-box ${url ? '' : 'admin-none'}`}>
      <div className="admin-row">
        <div className="admin-text">
          <span className="lbl">Admin page{origin ? ` · ${origin}` : ''}</span>
          {url ? <Addr url={url} /> : <span><b>No admin page known.</b> <span className="muted small">No module found one. You can declare its address.</span></span>}
          {admin.declared && admin.discovered && admin.discovered !== admin.declared && (
            <span className="muted small">Your address replaces the discovered one, <span className="mono">{admin.discovered}</span>.</span>
          )}
          {url && !linkable && <span className="muted small">This address is not an http or https address, so it is shown as text and not linked.</span>}
        </div>
        <div className="admin-actions">
          {!editing && <Button variant="default" size="sm" leftSection={<IconPencil size={14} />} onClick={() => { setDraft(admin.declared ?? 'https://'); setErr(null); setEditing(true); }}>
            {admin.declared ? 'Edit address' : 'Declare address'}</Button>}
          {linkable && !editing && (
            <Button component="a" href={url} target="_blank" rel="noopener noreferrer" rightSection={<IconExternalLink size={15} />}
              aria-label={`Open the admin page of ${name} in a new tab: ${url}`}>Open admin page</Button>
          )}
        </div>
      </div>
      {editing && (
        <form className="admin-form" onSubmit={(e) => { e.preventDefault(); if (!ok) return; run(onSet(draft.trim())); }}>
          <TextInput label="Admin page address" description="Declared wins over what a module discovers." value={draft}
            onChange={(e) => setDraft(e.currentTarget.value)} error={draft.trim() && !ok ? 'Only an http:// or https:// address is accepted.' : undefined}
            className="grow" data-autofocus autoFocus />
          <div className="admin-form-btns">
            <Button type="submit" size="sm" disabled={!ok}>Save</Button>
            <Button variant="default" size="sm" onClick={() => setEditing(false)}>Cancel</Button>
            {admin.declared && <Button variant="subtle" size="sm" onClick={() => run(onClear())}>{admin.discovered ? 'Back to discovered' : 'Remove'}</Button>}
          </div>
          {err && <p className="lv-alert-txt small" role="alert">{err}</p>}
        </form>
      )}
    </div>
  );
}
