import { readFileSync } from 'node:fs';
let text = '';
try { text = readFileSync(new URL('web/owner.js', import.meta.url), 'utf8') } catch { }
// All filled in, or all empty while the owner chooses to hide them. Never half done.
if (!/name: '[^']+', taxId: '[^']+', address: '[^']+'/.test(text) && !/name: '', taxId: '', address: ''/.test(text)) {
  console.error("Missing web/owner.js. It is not in the repository. It needs: const OWNER = { name: 'Name', taxId: 'Tax ID', address: 'Address' };");
  process.exit(1);
}
