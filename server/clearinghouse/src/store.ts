// Where set bundles are kept: R2 when the account has it, otherwise Workers
// KV (no R2 needed; values up to 25 MiB). Chosen by which binding exists.

export interface BundleStore {
  /** Largest bundle this store can hold, in bytes. */
  limit: number;
  get(key: string): Promise<BodyInit | null>;
  put(key: string, bytes: ArrayBuffer, meta: Record<string, string>): Promise<void>;
  delete(key: string): Promise<void>;
}

export const KV_LIMIT = 25 * 1024 * 1024;

export function bundleStore(env: { BUNDLES?: R2Bucket; BUNDLES_KV?: KVNamespace }): BundleStore | null {
  const r2 = env.BUNDLES;
  if (r2)
    return {
      limit: 5 * 1024 * 1024 * 1024,
      async get(key) {
        const o = await r2.get(key);
        return o ? o.body : null;
      },
      async put(key, bytes, meta) {
        await r2.put(key, bytes, { httpMetadata: { contentType: "application/zip" }, customMetadata: meta });
      },
      async delete(key) {
        await r2.delete(key);
      },
    };
  const kv = env.BUNDLES_KV;
  if (kv)
    return {
      limit: KV_LIMIT,
      async get(key) {
        return kv.get(key, "arrayBuffer");
      },
      async put(key, bytes, meta) {
        await kv.put(key, bytes, { metadata: meta });
      },
      async delete(key) {
        await kv.delete(key);
      },
    };
  return null;
}
