import { bindings, defineConfig, exports } from "cf/config";

// ChoirBird P2P relay (COND-20). Forwards encrypted iroh packets only;
// stores nothing (copyright rule in docs/plans/cond-20-p2p-sharing.md).
export default defineConfig({
  worker: {
    name: "choirbird-relay",
    entrypoint: "src/index.ts",
    compatibilityDate: "2025-09-01",
    workersDev: true,
    env: {
      HUB: bindings.durableObject({ worker: "choirbird-relay", exportName: "Hub" }),
      // The clearinghouse database: only registered ChoirBird devices may relay.
      DB: bindings.d1({ name: "choirbird-clearinghouse", id: "2a608421-06f6-4109-96ff-53476e824cdb" }),
    },
    // The live Hub class, SQLite-backed (was wrangler migration tag v1).
    exports: { Hub: exports.durableObject({ storage: "sqlite" }) },
  },
});
