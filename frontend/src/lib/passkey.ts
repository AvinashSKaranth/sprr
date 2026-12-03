import { api } from './api';

export function isPasskeySupported(): boolean {
  return typeof window !== 'undefined' && typeof window.PublicKeyCredential !== 'undefined' && !!navigator.credentials;
}

function toBytes(b64url: string): Uint8Array<ArrayBuffer> {
  const pad = '='.repeat((4 - (b64url.length % 4)) % 4);
  const b64 = (b64url + pad).replace(/-/g, '+').replace(/_/g, '/');
  const bin = atob(b64);
  const buf = new ArrayBuffer(bin.length);
  const out = new Uint8Array(buf);
  for (let i = 0; i < bin.length; i++) out[i] = bin.charCodeAt(i);
  return out;
}

function toB64Url(buf: ArrayBuffer): string {
  const bytes = new Uint8Array(buf);
  let bin = '';
  for (let i = 0; i < bytes.length; i++) bin += String.fromCharCode(bytes[i]);
  return btoa(bin).replace(/\+/g, '-').replace(/\//g, '_').replace(/=+$/, '');
}

async function withTimeout<T>(fn: (signal: AbortSignal) => Promise<T>, ms = 45000): Promise<T> {
  const ac = new AbortController();
  const timer = setTimeout(() => ac.abort(), ms);
  try {
    return await fn(ac.signal);
  } catch (err: any) {
    if (err?.name === 'AbortError') {
      throw new Error('Passkey prompt timed out. Check if a Chrome or Windows Hello dialog was dismissed or hidden.');
    }
    if (err?.name === 'NotAllowedError') {
      throw new Error('Passkey request was cancelled or not allowed by the browser.');
    }
    throw err;
  } finally {
    clearTimeout(timer);
  }
}

export async function registerPasskey(name?: string) {
  if (!isPasskeySupported()) throw new Error('Passkeys are not supported in this browser.');
  const start = await api.passkeyRegisterStart();
  const pk = start.publicKey as any;
  const publicKey: PublicKeyCredentialCreationOptions = {
    ...pk,
    challenge: toBytes(pk.challenge),
    user: { ...pk.user, id: toBytes(pk.user.id) },
    excludeCredentials: (pk.excludeCredentials ?? []).map((c: any) => ({ ...c, id: toBytes(c.id) })),
  };
  const cred = (await withTimeout((signal) =>
    navigator.credentials.create({ publicKey, signal }),
  )) as PublicKeyCredential | null;
  if (!cred) throw new Error('Passkey creation was cancelled.');
  const resp = cred.response as AuthenticatorAttestationResponse;
  return api.passkeyRegisterFinish({
    challenge_token: start.challenge_token,
    name: name?.trim() || undefined,
    credential: {
      id: cred.id,
      response: {
        clientDataJSON: toB64Url(resp.clientDataJSON),
        attestationObject: toB64Url(resp.attestationObject),
      },
    },
  });
}

export async function verifyPasskeyMfa(mfa_token: string) {
  if (!isPasskeySupported()) throw new Error('Passkeys are not supported in this browser.');
  const start = await api.mfaPasskeyStart(mfa_token);
  const pk = start.publicKey as any;
  const publicKey: PublicKeyCredentialRequestOptions = {
    ...pk,
    challenge: toBytes(pk.challenge),
    allowCredentials: (pk.allowCredentials ?? []).map((c: any) => ({ ...c, id: toBytes(c.id) })),
  };
  const cred = (await withTimeout((signal) =>
    navigator.credentials.get({ publicKey, signal }),
  )) as PublicKeyCredential | null;
  if (!cred) throw new Error('Passkey verification was cancelled.');
  const resp = cred.response as AuthenticatorAssertionResponse;
  return api.mfaPasskeyFinish({
    mfa_token,
    challenge_token: start.challenge_token,
    credential: {
      id: cred.id,
      response: {
        clientDataJSON: toB64Url(resp.clientDataJSON),
        authenticatorData: toB64Url(resp.authenticatorData),
        signature: toB64Url(resp.signature),
      },
    },
  });
}
