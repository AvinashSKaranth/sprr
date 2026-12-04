// Regenerates the typed frontend client from the backend's OpenAPI spec:
// 1. the `openapi_snapshot` test rewrites frontend/openapi.json from the live router,
// 2. openapi-typescript turns it into frontend/src/lib/api/schema.d.ts.
import { execSync } from 'node:child_process';

const run = (cmd, env = {}) => execSync(cmd, { stdio: 'inherit', env: { ...process.env, ...env } });
run('cargo test --manifest-path backend/Cargo.toml --test integration_tests openapi_snapshot', { UPDATE_OPENAPI: '1' });
run('npx --prefix frontend openapi-typescript frontend/openapi.json -o frontend/src/lib/api/schema.d.ts');
