import type { Envelope } from './types'

/** 业务错误：携带后端包络的 code/message/traceId。 */
export class ApiError extends Error {
  code: number
  traceId: string
  constructor(code: number, message: string, traceId: string) {
    super(message)
    this.code = code
    this.traceId = traceId
  }
}

let onUnauthorized: (() => void) | null = null
export function setUnauthorizedHandler(fn: () => void) {
  onUnauthorized = fn
}

async function parseEnvelope<T>(res: Response): Promise<Envelope<T>> {
  const text = await res.text()
  try {
    return JSON.parse(text) as Envelope<T>
  } catch {
    throw new ApiError(res.status * 100, text || res.statusText, '')
  }
}

export interface RequestOptions {
  method?: string
  body?: unknown
  /** 401 时是否尝试用 refresh token 重试一次（默认 true，仅对已登录请求）。 */
  retryOn401?: boolean
}

let refreshing: Promise<boolean> | null = null

async function tryRefresh(): Promise<boolean> {
  if (!refreshing) {
    refreshing = (async () => {
      try {
        const res = await fetch('/api/auth/refresh', {
          method: 'POST',
          credentials: 'same-origin',
        })
        return res.ok
      } catch {
        return false
      } finally {
        refreshing = null
      }
    })()
  }
  return refreshing
}

/**
 * 统一请求：自动带 Cookie（Session 登录态），401 时用 refresh 重试一次，
 * 失败抛 ApiError（带 traceId 便于排查）。
 */
export async function request<T>(path: string, opts: RequestOptions = {}): Promise<T> {
  const doFetch = () =>
    fetch(path, {
      method: opts.method ?? 'GET',
      credentials: 'same-origin',
      headers: opts.body !== undefined ? { 'content-type': 'application/json' } : undefined,
      body: opts.body !== undefined ? JSON.stringify(opts.body) : undefined,
    })

  let res = await doFetch()
  if (res.status === 401 && opts.retryOn401 !== false) {
    const refreshed = await tryRefresh()
    if (refreshed) {
      res = await doFetch()
    }
  }
  const envelope = await parseEnvelope<T>(res)
  if (!res.ok || envelope.code >= 400) {
    if (res.status === 401) onUnauthorized?.()
    throw new ApiError(envelope.code, envelope.message, envelope.traceId)
  }
  return envelope.data
}

export const api = {
  get: <T>(path: string) => request<T>(path),
  post: <T>(path: string, body?: unknown) => request<T>(path, { method: 'POST', body }),
  put: <T>(path: string, body?: unknown) => request<T>(path, { method: 'PUT', body }),
  delete: <T>(path: string) => request<T>(path, { method: 'DELETE' }),
}
