import { useState, type FormEvent, type ReactNode } from 'react';
import { Button, TextInput } from '@mantine/core';
import { IconAlertTriangle, IconLockOpen2 } from '@tabler/icons-react';
import { ApiError, store } from '../api/store';
import { PaletteMenu, SchemeSwitch } from '../ui/ThemeControls';
import { Mark } from '../ui/Mark';

function message(e: unknown): string {
  if (e instanceof ApiError) {
    switch (e.code) {
      case 'auth.invalid_credentials': return 'The username or the password is wrong.';
      case 'setup.invalid_token': return 'The setup token is wrong.';
      case 'username.invalid': return 'The username is not valid: letters, digits, dot, dash and underscore, 64 characters at most.';
      case 'password.too_short': return 'The password is too short: use at least 15 characters.';
      case 'password.too_long': return 'The password is too long: use at most 256 characters.';
      case 'request.malformed': return 'The request was not understood. Check the fields and try again.';
      case 'setup.already_done': return 'Setup was already done. Sign in instead.';
      default:
        if (e.status === 429) return `Too many attempts. Try again in ${e.retryAfter ?? 'a few'} seconds.`;
        return `The server refused the request (${e.code}).`;
    }
  }
  return 'The server did not answer.';
}

function Frame({ title, sub, transport, palette, setPalette, children }: {
  title: string; sub: string; transport: 'secure' | 'insecure'; palette: string; setPalette: (p: string) => void; children: ReactNode;
}) {
  return (
    <main className="auth" id="main">
      <div className="auth-tools"><PaletteMenu palette={palette} setPalette={setPalette} compact /><SchemeSwitch /></div>
      <section className="card auth-card" aria-labelledby="auth-title">
        <div className="auth-brand"><Mark /><span>Portulan</span></div>
        <h1 id="auth-title" className="page-title">{title}</h1>
        <p className="page-sub">{sub}</p>
        {transport === 'insecure' && (
          <p className="auth-warn" role="note"><IconLockOpen2 size={16} aria-hidden /> This connection is not encrypted: your password travels in clear on the network.</p>
        )}
        {children}
      </section>
    </main>
  );
}

export function SignInPage({ transport, palette, setPalette, startError }: { transport: 'secure' | 'insecure'; palette: string; setPalette: (p: string) => void; startError: string | null }) {
  const [username, setUsername] = useState('');
  const [password, setPassword] = useState('');
  const [busy, setBusy] = useState(false);
  const [err, setErr] = useState<string | null>(null);
  const submit = async (e: FormEvent) => {
    e.preventDefault();
    setBusy(true); setErr(null);
    try { await store.signIn(username, password); setPassword(''); } catch (x) { setErr(message(x)); setPassword(''); } finally { setBusy(false); }
  };
  return (
    <Frame title="Sign in" sub="Use the account of this Portulan server." transport={transport} palette={palette} setPalette={setPalette}>
      <form className="auth-form" onSubmit={(e) => void submit(e)} autoComplete="off">
        <TextInput label="Username" name="username" value={username} onChange={(e) => setUsername(e.currentTarget.value)} required autoComplete="username" />
        <TextInput label="Password" name="password" type="password" value={password} onChange={(e) => setPassword(e.currentTarget.value)} required autoComplete="current-password" />
        {(err ?? startError) && <p className="auth-err" role="alert"><IconAlertTriangle size={15} aria-hidden /> {err ?? startError}</p>}
        <Button type="submit" loading={busy}>Sign in</Button>
      </form>
    </Frame>
  );
}

export function FirstRunPage({ transport, palette, setPalette }: { transport: 'secure' | 'insecure'; palette: string; setPalette: (p: string) => void }) {
  const [token, setToken] = useState('');
  const [username, setUsername] = useState('');
  const [password, setPassword] = useState('');
  const [busy, setBusy] = useState(false);
  const [err, setErr] = useState<string | null>(null);
  const submit = async (e: FormEvent) => {
    e.preventDefault();
    setBusy(true); setErr(null);
    try { await store.setup(token, username, password); setPassword(''); setToken(''); } catch (x) { setErr(message(x)); setPassword(''); } finally { setBusy(false); }
  };
  return (
    <Frame title="First run" sub="Create the first account. The setup token is printed in the server's log." transport={transport} palette={palette} setPalette={setPalette}>
      <form className="auth-form" onSubmit={(e) => void submit(e)} autoComplete="off">
        <TextInput label="Setup token" name="setup_token" type="password" value={token} onChange={(e) => setToken(e.currentTarget.value)} required autoComplete="off" />
        <TextInput label="Username" name="username" value={username} onChange={(e) => setUsername(e.currentTarget.value)} required autoComplete="username" />
        <TextInput label="Password" name="password" type="password" value={password} onChange={(e) => setPassword(e.currentTarget.value)} required autoComplete="new-password" />
        {err && <p className="auth-err" role="alert"><IconAlertTriangle size={15} aria-hidden /> {err}</p>}
        <Button type="submit" loading={busy}>Create the account</Button>
      </form>
    </Frame>
  );
}
