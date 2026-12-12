import type { Problem } from './types';

/** An error answer of the API: RFC 9457 problem details with a `code` member. */
export class ApiError extends Error {
  status: number;
  code: string;
  /** Seconds from a Retry-After header, when there is one. */
  retryAfter: number | null;
  constructor(status: number, code: string, message: string, retryAfter: number | null) {
    super(message);
    this.status = status;
    this.code = code;
    this.retryAfter = retryAfter;
  }
}

let onUnauthorized: (() => void) | null = null;
/** Called when any request is answered 401 `auth.required`: the front clears its data and shows the sign-in page. */
export function setUnauthorizedHandler(f: (() => void) | null) { onUnauthorized = f; }

export type Method = 'GET' | 'POST' | 'PUT' | 'DELETE';

export async function api<T>(method: Method, path: string, body?: unknown): Promise<T> {
  const headers: Record<string, string> = { Accept: 'application/json, application/problem+json' };
  if (body !== undefined) headers['Content-Type'] = 'application/json';
  const res = await fetch(path, {
    method, headers, credentials: 'same-origin',
    body: body === undefined ? undefined : JSON.stringify(body),
  });
  if (res.status === 204) return undefined as T;
  let json: unknown = null;
  try { json = await res.json(); } catch { json = null; }
  if (!res.ok) {
    const p = (json ?? {}) as Partial<Problem>;
    const code = typeof p.code === 'string' ? p.code : 'unknown';
    const ra = Number(res.headers.get('Retry-After'));
    if (res.status === 401 && code === 'auth.required') onUnauthorized?.();
    throw new ApiError(res.status, code, p.title ?? `HTTP ${res.status}`, Number.isFinite(ra) && ra > 0 ? ra : null);
  }
  return json as T;
}
